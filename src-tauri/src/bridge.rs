//! 本地 HTTP 桥：只监听 127.0.0.1，给浏览器油猴脚本提交「网页收藏」用。
//!
//! 为什么不用 Tauri 的 IPC：浏览器沙箱里的脚本够不着 IPC，只能走 HTTP。
//! 只依赖 std（手写最小 HTTP），不引额外 crate，避免给安装包增肥。
//!
//! 端点：
//!   GET  /ping                 → 桥是否活着
//!   GET  /check?url=...        → 这个出处是否已在库里（防重复）
//!   POST /hook  {url,title,author,site,tags,note}
//!                              → 记下元数据，等文件入库后自动挂上
//!   GET  /stats                → 库概览，脚本面板上显示
//!   GET  /window?action=hide|show|toggle
//!                              → 显隐主窗（静默启动/自动化，不给屏幕留痕）

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use tauri::{AppHandle, Manager};

use crate::AppState;

pub const PORT: u16 = 17890;

/// 下载队列要用 AppHandle 发进度事件，启动时存一份。
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

pub fn spawn(app: AppHandle, state: AppState) {
    let _ = APP.set(app);
    std::thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", PORT)) else {
            // 端口被占就算了：影匣本体不受影响，脚本会提示连不上
            return;
        };
        for stream in listener.incoming().flatten() {
            let st = state.clone();
            std::thread::spawn(move || {
                let _ = handle(stream, &st);
            });
        }
    });
}

fn handle(mut stream: TcpStream, state: &AppState) -> std::io::Result<()> {
    let (method, path, body) = match read_request(&mut stream) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };

    let (status, payload) = match (method.as_str(), path.split('?').next().unwrap_or("")) {
        ("OPTIONS", _) => (204, String::new()),
        ("GET", "/ping") => (
            200,
            format!(
                r#"{{"ok":true,"app":"影匣","version":"{}","port":{}}}"#,
                env!("CARGO_PKG_VERSION"),
                PORT
            ),
        ),
        ("GET", "/check") => {
            let url = query_param(&path, "url").unwrap_or_default();
            match crate::with_library(state, |lib| crate::db::find_by_url(&lib.conn, &url)) {
                Ok(Some(v)) => (
                    200,
                    format!(
                        r#"{{"ok":true,"found":true,"video":{{"id":{},"file_name":{},"folder_no":{},"slot_no":{}}}}}"#,
                        v.id,
                        json_str(&v.file_name),
                        v.folder_no,
                        v.slot_no
                    ),
                ),
                Ok(None) => (200, r#"{"ok":true,"found":false}"#.into()),
                Err(e) => (500, format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e))),
            }
        }
        // 页面元数据（标题/作者/标签）：服务端抓，绕开浏览器 DOM 差异
        ("GET", "/meta") => {
            let url = query_param(&path, "url").unwrap_or_default();
            match crate::downloader::page_meta(&url) {
                Ok((title, author, tags)) => (
                    200,
                    format!(
                        r#"{{"ok":true,"title":{},"author":{},"tags":[{}]}}"#,
                        json_str(&title),
                        json_str(&author),
                        tags.iter().map(|t| json_str(t)).collect::<Vec<_>>().join(",")
                    ),
                ),
                Err(e) => (500, format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e))),
            }
        }
        ("GET", "/stats") => match crate::with_library(state, |lib| {
            let total: i64 = lib
                .conn
                .query_row("SELECT COUNT(*) FROM videos WHERE trashed=0", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            let root = lib.root.to_string_lossy().to_string();
            Ok((total, root))
        }) {
            Ok((total, root)) => (
                200,
                format!(
                    r#"{{"ok":true,"videos":{},"library":{}}}"#,
                    total,
                    json_str(&root)
                ),
            ),
            Err(e) => (500, format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e))),
        },
        // 让影匣去下载：脚本只给作品页，解析与入队都在后台线程做，避免脚本等超时
        ("POST", "/download") => {
            match serde_json::from_slice::<serde_json::Value>(&body) {
                Ok(v) => {
                    let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let tags = v.get("tags").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    // 出处处以作品页为准：油猴脚本「下载视频」传的是带过期令牌的 CDN 直链，
                    // 拿它当 source_url 会导致查重失效、出处过期。page_url 缺省回落到 url。
                    let page_url = v.get("page_url").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
                    let page_url = if page_url.is_empty() { url.clone() } else { page_url };
                    if url.is_empty() {
                        (400, r#"{"ok":false,"error":"url 不能为空"}"#.into())
                    } else {
                        let st = state.clone();
                        std::thread::spawn(move || {
                            match crate::downloader::resolve(&url) {
                                Ok(rep) => {
                                    if let Some(best) = rep.candidates.iter().find(|c| c.kind == "video") {
                                        let t = if title.is_empty() { rep.title.clone() } else { title };
                                        let best_url = best.url.clone();
                                        // 解析出的作者/标签 + 用户填的标签合并成 hook 字符串，
                                        // 落盘入库后 apply_pending_hooks 会一并挂上：原链接/作者/备注/标签
                                        let tags_joined = crate::downloader::merge_tag_text(&rep.tags, &tags);
                                        let author = rep.author.clone();
                                        let site = rep.site.clone();
                                        let note = rep.note.clone();
                                        let hook_url = page_url.clone();
                                        let hook_title = t.clone();
                                        let from_direct = crate::downloader::is_direct_media(&url);
                                        let queued = crate::with_library(&st, |lib| {
                                            // 同一个作品页已经在库里：不重复下载（直链每次令牌都变，只能按作品页查重）
                                            if let Some(v) = crate::db::find_by_url(&lib.conn, &hook_url)? {
                                                return Ok((v.id, false));
                                            }
                                            // 只有「作品页链接」才用解析结果登记元数据；
                                            // 直链下载的元数据由脚本先前的 /hook 提交，别让空作者/空标签把它覆盖了
                                            if !from_direct {
                                                let _ = crate::db::submit_hook(
                                                    &lib.conn, &hook_url, &hook_title, &author, &site, &tags_joined, &note,
                                                );
                                            }
                                            let id = crate::db::create_download(&lib.conn, &best_url, &t, &site, "", &tags, &hook_url)?;
                                            Ok((id, true))
                                        });
                                        if let Ok((_, should_run)) = queued {
                                            if should_run {
                                                if let (Some(app), Ok(root)) = (APP.get(), st.library_path()) {
                                                    crate::downloader::run_queue(app.clone(), root, 50);
                                                }
                                            }
                                        }
                                    } else {
                                        // 解析成功但没有视频候选：把原因写进 bridge 回执，别静默吞掉
                                        eprintln!("[bridge] 下载 {} 没有视频候选：{}", url, rep.note);
                                    }
                                }
                                Err(e) => eprintln!("[bridge] 解析 {} 失败：{e}", url),
                            }
                        });
                        (200, r#"{"ok":true,"queued":true,"note":"影匣正在后台解析并下载"}"#.into())
                    }
                }
                Err(e) => (400, format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e.to_string()))),
            }
        }
        ("POST", "/hook") => match serde_json::from_slice::<serde_json::Value>(&body) {
            Ok(v) => {
                let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let (url, title, author, site, tags, note) = (
                    s("url"),
                    s("title"),
                    s("author"),
                    s("site"),
                    s("tags"),
                    s("note"),
                );
                if url.is_empty() {
                    (400, r#"{"ok":false,"error":"url 不能为空"}"#.into())
                } else {
                    match crate::with_library(state, |lib| {
                        crate::db::submit_hook(&lib.conn, &url, &title, &author, &site, &tags, &note)
                    }) {
                        Ok((id, dup)) => {
                            // hook 一到就试着补入库：wait_tag（有文件没标签）的任务可能等的就是它
                            if let Some(app) = APP.get().cloned() {
                                if let Ok(root) = state.library_path() {
                                    std::thread::spawn(move || {
                                        crate::downloader::retry_wait_tag(app, root)
                                    });
                                }
                            }
                            (
                                200,
                                format!(
                                    r#"{{"ok":true,"id":{},"duplicate":{}}}"#,
                                    id,
                                    match dup {
                                        Some(v) => v.to_string(),
                                        None => "null".into(),
                                    }
                                ),
                            )
                        }
                        Err(e) => (500, format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e))),
                    }
                }
            }
            Err(e) => (400, format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e.to_string()))),
        },
        // 主窗显隐：自动化/静默场景用，避免屏幕上突然出现影匣（隐私）
        ("GET", "/window") | ("POST", "/window") => {
            let mut action = query_param(&path, "action").unwrap_or_default();
            if action.is_empty() {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) {
                    action = v.get("action").and_then(|x| x.as_str()).unwrap_or("").to_string();
                }
            }
            match APP.get().and_then(|app| app.get_webview_window("main")) {
                Some(window) => {
                    let ok = match action.as_str() {
                        "show" => window.show().is_ok(),
                        "toggle" => {
                            if window.is_visible().unwrap_or(false) {
                                window.hide().is_ok()
                            } else {
                                window.show().is_ok()
                            }
                        }
                        // 默认隐藏：宁可多藏一次，也不要意外露出来
                        _ => window.hide().is_ok(),
                    };
                    (
                        200,
                        format!(
                            r#"{{"ok":{},"visible":{}}}"#,
                            ok,
                            window.is_visible().unwrap_or(false)
                        ),
                    )
                }
                None => (500, r#"{"ok":false,"error":"主窗口不存在"}"#.into()),
            }
        }
        _ => (404, r#"{"ok":false,"error":"not found"}"#.into()),
    };

    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(payload.as_bytes())?;
    stream.flush()
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<(String, String, Vec<u8>)> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut content_length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            break;
        }
        if h == "\r\n" || h == "\n" {
            break;
        }
        let lower = h.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    // 防止异常请求把内存打爆
    let content_length = content_length.min(1 << 20);
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    Ok((method, path, body))
}

fn query_param(path: &str, key: &str) -> Option<String> {
    let query = path.split_once('?')?.1;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}
