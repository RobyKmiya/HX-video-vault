//! 网页链接下载器。
//!
//! 设计取舍：
//! - HTTP 层用系统 curl（Windows 自带 8.x），不重复造 HTTP/断点续传/TLS；
//! - 页面解析用保守的正则，只提取视频/压缩包/图片直链，不执行页面脚本；
//! - 下载在后台线程跑，进度写回 download_tasks，前端轮询；
//! - 联网恢复时把中断任务重新排队（requeue_interrupted），实现「停止后联网自动续跑」。
//! - 站点未知时返回候选列表让用户确认，不假装支持所有站。

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use std::sync::atomic::Ordering;

use regex::Regex;
use tauri::{AppHandle, Emitter, Manager};

use crate::models::{DownloadTask, MediaCandidate, ResolveReport};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) VideoVault/0.2";

fn find_curl() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VIDEO_VAULT_CURL") {
        let p = PathBuf::from(p);
        if p.is_file() { return Some(p); }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in ["curl.exe", "curl"] {
                let p = dir.join(name);
                if p.is_file() { return Some(p); }
            }
        }
    }
    None
}

fn site_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split('/').next().unwrap_or(rest).to_ascii_lowercase();
    host.trim_start_matches("www.").to_string()
}

/// URL 本身是不是直链媒体（.mp4/.webm/.m3u8…）：是就别当网页抓，直接下。
pub fn is_direct_media(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or("").to_ascii_lowercase();
    const EXTS: &[&str] = &[
        "mp4", "webm", "mkv", "m4v", "mov", "avi", "flv", "ts", "m3u8",
        "mpg", "mpeg", "m2ts", "3gp", "wmv", "ogv", "f4v", "mts", "m2v", "asf",
    ];
    EXTS.iter().any(|e| path.ends_with(&format!(".{e}")))
}

/// 从 URL/文件名推断画质标签：2160p / 1440p / 1080p / 720p / 480p，认不出就空串。
pub fn quality_of(url: &str) -> String {
    // 只看路径里的文件名：CDN 的 ?token= 里可能恰好含 "4k"/"720" 之类的字符，
    // 拿整条 URL 判断会把 480p 误标成 2160p（实测 token `14kBIeitk8TBQ` 就踩过）。
    let l = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if l.contains("2160") || l.contains("4k") {
        "2160p".into()
    } else if l.contains("1440") {
        "1440p".into()
    } else if l.contains("1080") {
        "1080p".into()
    } else if l.contains("720") {
        "720p".into()
    } else if l.contains("480") {
        "480p".into()
    } else {
        String::new()
    }
}

/// 抓页面 HTML。只用于解析直链，绝不上传本地库内容。
fn fetch_html(url: &str) -> Result<String, String> {
    fetch_html_with(url, None)
}

/// 带 Referer 的版本：hanime 一类站点对下载页/媒体文件都要校验来路。
fn fetch_html_with(url: &str, referer: Option<&str>) -> Result<String, String> {
    let curl = find_curl().ok_or("未找到 curl，无法访问链接")?;
    let mut cmd = crate::proc::quiet(curl);
    cmd.args(["-sSL", "--max-time", "25", "-A", UA]);
    // 双击启动时进程环境里没有 http_proxy，必须显式带上系统代理，否则直连必超时
    crate::netproxy::apply(&mut cmd);
    if let Some(r) = referer {
        cmd.args(["-e", r]);
    }
    let out = cmd
        .arg(url)
        .output()
        .map_err(|e| format!("请求失败: {e}"))?;
    if !out.status.success() {
        return Err(format!("请求失败（HTTP 或网络错误）: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut html = String::from_utf8_lossy(&out.stdout).to_string();
    if html.len() > 4_000_000 {
        html.truncate(4_000_000);
    }
    Ok(html)
}

/// 页面海报（og:image）：解析卡片和队列缩略图用，取不到就空串。
fn og_image(html: &str) -> String {
    Regex::new(r#"(?is)<meta[^>]+property=["']og:image["'][^>]+content=["']([^"']+)["']"#)
        .ok()
        .and_then(|re| re.captures(html))
        .map(|c| html_unescape(&c[1]).trim().to_string())
        .unwrap_or_default()
}

fn absolutize(base: &str, raw: &str) -> String {
    let raw = raw.trim().replace("&amp;", "&").replace("\\/", "/");
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return raw;
    }
    if raw.starts_with("//") {
        return format!("https:{}", raw);
    }
    let scheme = base.split("://").next().unwrap_or("https");
    let rest = base.split("://").nth(1).unwrap_or("");
    let host = rest.split('/').next().unwrap_or("");
    if raw.starts_with('/') {
        return format!("{scheme}://{host}{raw}");
    }
    let dir = rest.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    format!("{scheme}://{host}{dir}/{raw}")
}

/// 从 HTML 提取媒体直链。保守策略：只认常见后缀与 og:video/meta。
pub fn extract_candidates(html: &str, base: &str) -> Vec<MediaCandidate> {
    let mut out: Vec<MediaCandidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let re = Regex::new(r#"(?i)(?:href|src|content|url)\s*[:=]\s*["']([^"']+?\.(?:mp4|webm|mkv|mov|m4v|ts|m3u8|zip|cbz|rar|7z|jpg|jpeg|png|webp)(?:\?[^"']*)?)["']"#);
    let Ok(re) = re else { return out; };
    for cap in re.captures_iter(html) {
        let url = absolutize(base, &cap[1]);
        if seen.contains(&url) { continue; }
        seen.insert(url.clone());
        let lower = url.to_ascii_lowercase();
        let ext = lower.split('?').next().unwrap_or("").rsplit('.').next().unwrap_or("");
        let kind = match ext {
            "zip" | "cbz" | "rar" | "7z" => "archive",
            "jpg" | "jpeg" | "png" | "webp" => "image",
            _ => "video",
        };
        let name = url.rsplit('/').next().unwrap_or("media").split('?').next().unwrap_or("media").to_string();
        out.push(MediaCandidate { quality: quality_of(&url), url, name, kind: kind.into() });
    }
    // 一个页面里图片太多通常是缩略图，只保留少量样本交给用户判断
    let images = out.iter().filter(|c| c.kind == "image").count();
    if images > 12 {
        let mut kept = 0;
        out.retain(|c| {
            if c.kind == "image" { kept += 1; kept <= 12 } else { true }
        });
    }
    out
}

pub fn resolve(url: &str) -> Result<ResolveReport, String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("只支持 http/https 链接".into());
    }
    // 直链媒体（.mp4/.webm/.m3u8…）：本身就是视频，别再当网页抓 HTML
    if is_direct_media(url) {
        let name = url
            .rsplit('/')
            .next()
            .unwrap_or("video.mp4")
            .split('?')
            .next()
            .unwrap_or("video.mp4")
            .to_string();
        return Ok(ResolveReport {
            site: site_of(url),
            title: name.clone(),
            candidates: vec![MediaCandidate {
                quality: quality_of(url),
                url: url.to_string(),
                name,
                kind: "video".into(),
            }],
            note: "直链媒体，直接下载".into(),
            author: String::new(),
            tags: Vec::new(),
            poster: String::new(),
        });
    }
    if site_of(url).ends_with("hanime1.me") {
        return resolve_hanime(url);
    }
    if site_of(url).ends_with("rule34video.com") {
        return resolve_rule34(url);
    }
    let html = fetch_html(url)?;
    let candidates = extract_candidates(&html, url);
    let title_re = Regex::new(r"(?is)<title[^>]*>(.*?)</title>").ok();
    let title = title_re
        .and_then(|r| r.captures(&html))
        .map(|c| c[1].trim().replace(['\n', '\r', '\t'], " "))
        .unwrap_or_default();
    let note = if candidates.is_empty() {
        "页面里没发现直链。可能是需要登录/脚本渲染的站点——可装 yt-dlp 后走外部解析器，或手动贴媒体直链。".into()
    } else {
        format!("发现 {} 个媒体候选，勾选后开始下载", candidates.len())
    };
    Ok(ResolveReport {
        site: site_of(url),
        title,
        candidates,
        note,
        author: String::new(),
        tags: Vec::new(),
        poster: og_image(&html),
    })
}

/// 只抓页面元数据（标题/作者/标签），不下下载页——给浏览器脚本填表用。
/// 非 hanime 站点只回标题，避免假装支持所有站。
pub fn page_meta(url: &str) -> Result<(String, String, Vec<String>), String> {
    if site_of(url).ends_with("rule34video.com") {
        let html = fetch_html_with(url, Some("https://rule34video.com/"))?;
        let (title, author, tags, _) = parse_rule34(&html);
        return Ok((title, author, tags));
    }
    if !site_of(url).ends_with("hanime1.me") {
        let html = fetch_html(url)?;
        let re = Regex::new(r"(?is)<title[^>]*>(.*?)</title>").map_err(|e| e.to_string())?;
        let title = re
            .captures(&html)
            .map(|c| c[1].trim().to_string())
            .unwrap_or_default();
        return Ok((title, String::new(), Vec::new()));
    }
    let (title, author, tags) = hanime_meta(url)?;
    Ok((title, author, tags))
}

/// hanime1.me：作品页 → 下载页取各画质 mp4，顺带把标题/作者/标签带出来。
///
/// 站点结构（2026-11 实测）：`/watch?v=<id>` 是播放页，`/download?v=<id>` 是画质列表，
/// 里面是直链 mp4（CDN 校验 Referer）；作者/标签都是 `/search?query=...&type=uploader|genre` 链接。
fn hanime_id(url: &str) -> Option<String> {
    let re = Regex::new(r"[?&]v=(\d+)").ok()?;
    re.captures(url).map(|c| c[1].to_string())
}

/// 作品页 → (标题, 作者, 标签)。标签靠 `type=genre` 链接，作者靠 `type=uploader`。
fn hanime_meta(url: &str) -> Result<(String, String, Vec<String>), String> {
    let id = hanime_id(url).ok_or("链接里没有 v= 作品号")?;
    let watch = format!("https://hanime1.me/watch?v={id}");
    let html = fetch_html_with(&watch, Some("https://hanime1.me/"))?;
    Ok(parse_hanime_watch(&html))
}

/// 作品页 → (标题, 作者, 标签)。
/// 2026-11-28 按管理员从浏览器抓的真实 DOM 重写：
///   标题     og:title，尾巴「 - Hanime1.me」
///   作者     <a href=".../search?query=XXX">，链接文本不带 #（带 # 的是话题标签）
///   分类     <a href=".../search?genre=XXX">
///   视频标签 <a href=".../search?tags[]=XXX">（文本常带「 (1)」计数尾巴）
///   话题     query= 且文本 # 开头（# 原神 / # 胡桃）
/// 解码常见 HTML 实体（页面里 `&nbsp;原神` 这类会混进标签/作者）。
fn html_unescape(s: &str) -> String {
    s.replace("&nbsp;", " ").replace("&#160;", " ")
        .replace("&amp;", "&").replace("&quot;", "\"")
        .replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">")
}

fn parse_hanime_watch(html: &str) -> (String, String, Vec<String>) {
    let og = Regex::new(r#"(?is)<meta[^>]+property=["']og:title["'][^>]+content=["']([^"']+)["']"#).ok();
    let title_tag = Regex::new(r"(?is)<title[^>]*>(.*?)</title>").ok();
    let mut title = og
        .and_then(|r| r.captures(html))
        .map(|c| c[1].to_string())
        .or_else(|| title_tag.and_then(|r| r.captures(html)).map(|c| c[1].to_string()))
        .unwrap_or_default();
    title = html_unescape(&title)
        .trim()
        .trim_end_matches("- Hanime1.me")
        .trim()
        .to_string();

    let mut author = String::new();
    let mut tags: Vec<String> = Vec::new();
    // 站点权威标签：meta keywords（原神, 胡桃, 4K…），干净且不含导航分类。
    // 这份比 search? 链接可靠，优先用它。
    if let Ok(re) = Regex::new(r#"(?is)<meta[^>]+name=["']keywords["'][^>]+content=["']([^"']*)["']"#) {
        if let Some(c) = re.captures(html) {
            for raw in c[1].split([',', '，', '、']) {
                push_hanime_tag(&mut tags, &html_unescape(raw));
            }
        }
    }
    // 抓所有 search? 链接（href + 链接文本），按参数分流
    if let Ok(re) = Regex::new(r#"(?is)<a[^>]+href="([^"]*search\?[^"]*)"[^>]*>(.*?)</a>"#) {
        let strip = Regex::new(r"<[^>]+>").ok();
        for c in re.captures_iter(html) {
            let href = html_unescape(&c[1]);
            let mut text = c[2].to_string();
            if let Some(r) = &strip {
                text = r.replace_all(&text, "").to_string();
            }
            let text = html_unescape(&text).split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                continue;
            }
            // genre= 是站点栏目（裏番/泡麵番/3DCG…），不是作品标签；meta keywords 已覆盖
            // 真正的分类，这里不再抓，避免一堆导航噪音灌进标签。
            if href.contains("tags%5B%5D=") || href.contains("tags[]=") {
                let key = if href.contains("tags%5B%5D=") { "tags%5B%5D=" } else { "tags[]=" };
                if let Some(t) = href.split(key).nth(1) {
                    push_hanime_tag(&mut tags, &html_unescape(&percent_decode_str(t.split('&').next().unwrap_or(""))));
                }
            } else if let Some(q) = href.split("query=").nth(1) {
                if text.starts_with('#') {
                    push_hanime_tag(&mut tags, &text);
                } else if author.is_empty() && text.chars().count() < 40 && !text.contains(' ') {
                    author = html_unescape(&percent_decode_str(q.split('&').next().unwrap_or("")));
                }
            }
        }
    }
    (title, author, tags)
}

/// 标签清洗：去 # 前缀、去「 (1)」计数尾巴、去重
fn push_hanime_tag(tags: &mut Vec<String>, raw: &str) {
    let mut t = raw.trim().to_string();
    if let Some(s) = t.strip_prefix('#') {
        t = s.trim().to_string();
    }
    if let Ok(r) = Regex::new(r"\s*\(\d+\)\s*$") {
        t = r.replace_all(&t, "").to_string();
    }
    if !t.is_empty() && t.chars().count() <= 30 && !tags.contains(&t) {
        tags.push(t);
    }
}

/// rule34video.com（KVS 内核）页面解析：
/// 标题/作者/标签/各画质直链都在 `<script> var flashvars = {...}` 里，
/// 画质键为 `video_url`(+`video_alt_url` / `2` / `3` / `4`)，配套 `*_text` 是 360p/480p/720p/1080p/2160p。
/// 返回 (标题, 作者, 标签, [(画质, 直链)])。
fn parse_rule34(html: &str) -> (String, String, Vec<String>, Vec<(String, String)>) {
    let pick = |key: &str| -> String {
        let pat = format!(r#"(?s){key}\s*:\s*'([^']*)'"#);
        Regex::new(&pat)
            .ok()
            .and_then(|re| re.captures(html))
            .map(|c| html_unescape(&c[1]).trim().to_string())
            .unwrap_or_default()
    };

    let mut title = pick("video_title");
    if title.is_empty() {
        if let Ok(re) = Regex::new(r"(?is)<title[^>]*>(.*?)</title>") {
            if let Some(c) = re.captures(html) {
                title = html_unescape(&c[1])
                    .trim()
                    .trim_end_matches("- Rule34Video.com")
                    .trim()
                    .to_string();
            }
        }
    }
    let author = pick("video_models");
    let mut tags: Vec<String> = Vec::new();
    for raw in pick("video_tags").split(',') {
        let t = raw.trim();
        if !t.is_empty() && !tags.iter().any(|x| x == t) {
            tags.push(t.to_string());
        }
    }

    let pairs = [
        ("video_url", "video_url_text"),
        ("video_alt_url", "video_alt_url_text"),
        ("video_alt_url2", "video_alt_url2_text"),
        ("video_alt_url3", "video_alt_url3_text"),
        ("video_alt_url4", "video_alt_url4_text"),
    ];
    let mut media: Vec<(String, String)> = Vec::new();
    for (ukey, tkey) in pairs {
        let u = pick(ukey);
        if u.is_empty() || !u.starts_with("http") {
            continue;
        }
        let q = normalize_quality(&pick(tkey), &u);
        if !media.iter().any(|(_, x)| x == &u) {
            media.push((q, u));
        }
    }
    (title, author, tags, media)
}

/// rule34video：作品页 → 各画质直链（KVS flashvars）。下载要带站点 Referer。
fn resolve_rule34(url: &str) -> Result<ResolveReport, String> {
    let html = fetch_html_with(url, Some("https://rule34video.com/"))?;
    let (title, author, tags, media) = parse_rule34(&html);
    let title = if title.trim().is_empty() {
        "rule34video".to_string()
    } else {
        title
    };
    let file_base: String = title
        .chars()
        .map(|c| if "<>:/\\|?*\"".contains(c) { '_' } else { c })
        .collect::<String>()
        .trim()
        .to_string();
    let mut candidates: Vec<MediaCandidate> = media
        .into_iter()
        .map(|(quality, url)| MediaCandidate {
            quality,
            url,
            name: format!("{file_base}.mp4"),
            kind: "video".into(),
        })
        .collect();
    // 高画质优先（flashvars 通常已是 360p→2160p，这里再兜一次）
    let rank = |c: &MediaCandidate| quality_rank(&c.quality);
    candidates.sort_by_key(|c| std::cmp::Reverse(rank(c)));

    let mut note = "rule34video".to_string();
    if candidates.is_empty() {
        note.push_str(" · 没抓到视频直链（可能需要登录/站点校验）——可先「记入影匣」，或在浏览器里点下载后把文件拖进影匣");
    } else {
        let best = candidates.first().map(|c| c.quality.as_str()).unwrap_or("");
        note.push_str(&format!(" · 找到 {} 个画质", candidates.len()));
        if !best.is_empty() {
            note.push_str(&format!(" · 最高 {best}（已默认勾选）"));
        }
    }
    if !author.is_empty() {
        note.push_str(&format!(" · 作者：{author}"));
    }
    if !tags.is_empty() {
        note.push_str(&format!(" · 标签：{}", tags.join("、")));
    }
    Ok(ResolveReport {
        site: "rule34video.com".into(),
        title,
        candidates,
        note,
        author,
        tags,
        poster: og_image(&html),
    })
}

/// 画质标签归一化：站点给的文本五花八门（`4k`/`2160p`/`1080P`/空），
/// 统一成 2160p/1440p/1080p/720p/480p/360p，排序和前端徽标才对得上。
fn normalize_quality(raw: &str, url: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    if t.contains("2160") || t.contains("4k") {
        "2160p".into()
    } else if t.contains("1440") {
        "1440p".into()
    } else if t.contains("1080") {
        "1080p".into()
    } else if t.contains("720") {
        "720p".into()
    } else if t.contains("480") {
        "480p".into()
    } else if t.contains("360") {
        "360p".into()
    } else {
        quality_of(url)
    }
}

/// 画质档位（数字越大越好），供排序与「最高画质」判断
fn quality_rank(q: &str) -> u8 {
    match q {
        "2160p" => 6,
        "1440p" => 5,
        "1080p" => 4,
        "720p" => 3,
        "480p" => 2,
        "360p" => 1,
        _ => 0,
    }
}

fn resolve_hanime(url: &str) -> Result<ResolveReport, String> {
    let id = hanime_id(url).ok_or("链接里没有 v= 作品号")?;
    let watch_url = format!("https://hanime1.me/watch?v={id}");
    let dl_url = format!("https://hanime1.me/download?v={id}");
    let (title, author, tags) = hanime_meta(url).unwrap_or_else(|_| (String::new(), String::new(), Vec::new()));

    // 视频直链（2026-11-28 按真实页面重写）：挂在 JW Player 配置里，
    // 域名 vdownload.hembed.com，形如 /{id}-{画质}p.mp4?secure=令牌,过期戳。
    // 兼容 JSON 转义（\/）与普通写法；优先作品页，下载页兜底。
    let link_re = Regex::new(r#"https?:\\?/\\?/[^"'\s<>]+?\.mp4(?:\?[^"'\s<>]*)?"#).map_err(|e| e.to_string())?;
    let mut urls: Vec<String> = Vec::new();
    let watch_html = fetch_html_with(&watch_url, Some("https://hanime1.me/")).unwrap_or_default();
    for c in link_re.captures_iter(&watch_html) {
        let u = c[0].replace("\\/", "/").replace("&amp;", "&");
        if !urls.contains(&u) {
            urls.push(u);
        }
    }
    // 作品页有时只挂到中低画质（实测 110652 只有 720/480），下载页往往有更全的画质列表：
    // 作品页没看到 2160p 就再抓一次下载页取并集，避免「最高画质」是假最高。
    let has_top = urls.iter().any(|u| quality_of(u) == "2160p");
    if !has_top {
        if let Ok(dl_html) = fetch_html_with(&dl_url, Some(&watch_url)) {
            for c in link_re.captures_iter(&dl_html) {
                let u = c[0].replace("\\/", "/").replace("&amp;", "&");
                if !urls.contains(&u) {
                    urls.push(u);
                }
            }
        }
    }
    // 画质排序：2160/4K > 1440 > 1080 > 720 > 480（与 quality_of 同一口径，避免令牌误判）
    let rank = |u: &String| -> u8 {
        // 档位越大越好，排序时反向
        u8::MAX - quality_rank(&quality_of(u))
    };
    urls.sort_by_key(rank);
    // 同一画质可能有多个 CDN 镜像（vdownload-7 / vdownload-8…）：按画质去重，
    // 只留排序后第一条，免得面板里出现两条一模一样的 720p。
    let mut seen_quality: Vec<String> = Vec::new();
    urls.retain(|u| {
        let q = quality_of(u);
        if q.is_empty() {
            return true;
        }
        if seen_quality.contains(&q) {
            return false;
        }
        seen_quality.push(q);
        true
    });

    let file_base: String = title
        .chars()
        .map(|c| if "<>:/\\|?*\"".contains(c) { '_' } else { c })
        .collect::<String>()
        .trim()
        .to_string();
    let file_base = if file_base.is_empty() { format!("hanime-{id}") } else { file_base };
    let candidates: Vec<MediaCandidate> = urls
        .into_iter()
        .map(|url| MediaCandidate {
            quality: quality_of(&url),
            url,
            name: format!("{file_base}.mp4"),
            kind: "video".into(),
        })
        .collect();

    let mut note = format!("hanime1 · 作品 {id}");
    if candidates.is_empty() {
        note.push_str(" · 服务器没抓到视频直链（多半被 hCaptcha 挡了）——请用浏览器油猴脚本的「下载视频」按钮，它能从已加载的页面里拿到直链");
    } else {
        let best = candidates
            .iter()
            .map(|c| c.quality.as_str())
            .find(|q| !q.is_empty())
            .unwrap_or("");
        if best.is_empty() {
            note.push_str(&format!(" · 找到 {} 个候选（未标注画质，默认勾选第一个）", candidates.len()));
        } else {
            note.push_str(&format!(
                " · 找到 {} 个画质 · 最高 {best}（已默认勾选）",
                candidates.len()
            ));
        }
    }
    // 作者/标签走结构化字段传给下载链路写 web_hooks；note 也保留一份供面板直接查看
    if !author.is_empty() {
        note.push_str(&format!(" · 作者：{author}"));
    }
    if !tags.is_empty() {
        note.push_str(&format!(" · 标签：{}", tags.join("、")));
    }
    Ok(ResolveReport {
        site: "hanime1.me".into(),
        title,
        candidates,
        note,
        author,
        tags,
        poster: og_image(&watch_html),
    })
}

fn percent_decode_str(s: &str) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// 用 HEAD 拿一次总大小（拿不到就 0：进度只显示已下字节）。
fn content_length(url: &str, referer: Option<&str>) -> Option<i64> {
    let curl = find_curl()?;
    let mut cmd = crate::proc::quiet(curl);
    cmd.args(["-sIL", "--max-time", "15", "-A", UA]);
    crate::netproxy::apply(&mut cmd);
    if let Some(r) = referer {
        cmd.args(["-e", r]);
    }
    let out = cmd.arg(url).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    let mut len = None;
    for line in text.lines() {
        if let Some(v) = line.trim().strip_prefix("content-length:") {
            if let Ok(n) = v.trim().parse::<i64>() {
                len = Some(n);
            }
        }
    }
    len
}

/// 用 curl 下载单个 URL，带断点续传（-C -）与进度回报。
/// 进度靠轮询分片文件大小：curl 的 `--write-out` 只在结束时给一行，下载 1GB+ 时
/// 面板会一直停在 0% 看起来像卡死。
/// 单任务下载入口：大文件（≥40MB 且能拿到总长）走多连接分段，小文件/未知长度走单流。
/// 分段是把一个大文件切成 N 个 Range 并发拉，绕开「每连接限速」——
/// 实测 rule34video 走代理单连接 ≈1.1MB/s，两段能到 ≈2.2MB/s（限速按连接算）。
pub fn download_one(
    app: &AppHandle,
    task_id: i64,
    url: &str,
    target: &Path,
    referer: Option<&str>,
) -> Result<(i64, i64), String> {
    let curl = find_curl().ok_or("未找到 curl")?;
    let _ = curl;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let partial = target.with_extension(format!(
        "{}.part",
        target.extension().and_then(|s| s.to_str()).unwrap_or("bin")
    ));
    let total = content_length(url, referer).unwrap_or(0);
    let result = if total >= 40 * 1024 * 1024 {
        multi_segment(app, task_id, url, &partial, referer, total)
    } else {
        single_stream(app, task_id, url, target, &partial, referer, total)
    };
    // 两条路径统一在这里把 .part 转正：以前只有 single_stream 内部做了，
    // multi_segment（≥40MB，绝大多数下载）拼完 .part 直接返回 → DB 登记不存在的
    // xxx.mp4，文件留在 xxx.mp4.part（1.4.6 修，实测 42 条中招）。
    if result.is_ok() && partial.is_file() && !target.exists() {
        rename_or_copy(&partial, target)?;
    }
    result
}

/// 单流下载（小文件/未知长度）：带断点续传与停滞重试。
fn single_stream(
    app: &AppHandle,
    task_id: i64,
    url: &str,
    target: &Path,
    partial: &Path,
    referer: Option<&str>,
    total: i64,
) -> Result<(i64, i64), String> {
    let curl = find_curl().ok_or("未找到 curl")?;
    let mut last_err = String::new();
    for attempt in 0..4 {
        let mut args: Vec<String> = vec![
            "-sSL".into(),
            "--fail".into(),
            "--retry".into(),
            "3".into(),
            "--retry-delay".into(),
            "2".into(),
            "--connect-timeout".into(),
            "15".into(),
            "--speed-limit".into(),
            "1024".into(),
            "--speed-time".into(),
            "60".into(),
            "-A".into(),
            UA.into(),
            "-C".into(),
            "-".into(),
        ];
        if let Some(r) = referer {
            args.push("-e".into());
            args.push(r.to_string());
        }
        let start_at = if partial.is_file() {
            fs::metadata(partial).map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        if start_at > 0 {
            args.push("--continue-at".into());
            args.push(format!("{start_at}"));
        }
        args.push("-o".into());
        args.push(partial.to_string_lossy().to_string());
        args.push("--write-out".into());
        args.push("%{size_download} %{content_type}".into());
        args.push(url.into());

        let mut cmd = crate::proc::quiet(curl.clone());
        cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::netproxy::apply(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("启动 curl 失败: {e}"))?;

        let mut last_bytes = -1i64;
        let mut stall_ticks = 0u32;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {}
                Err(_) => break,
            }
            std::thread::sleep(Duration::from_millis(600));
            let cur = fs::metadata(partial).map(|m| m.len() as i64).unwrap_or(0);
            if cur != last_bytes {
                stall_ticks = 0;
                last_bytes = cur;
                let progress = if total > 0 {
                    (cur as f64 / total as f64).clamp(0.0, 0.999)
                } else {
                    0.0
                };
                report_progress(app, task_id, cur, total, progress, 0);
            } else {
                stall_ticks += 1;
                if stall_ticks >= 75 {
                    let _ = child.kill();
                    let _ = child.wait();
                    last_err = "下载停滞 45 秒".into();
                    break;
                }
            }
        }
        let mut stdout = String::new();
        if let Some(mut out) = child.stdout.take() {
            let _ = out.read_to_string(&mut stdout);
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            last_err = "网络中断（分片保留，联网后可续传）".into();
            if attempt < 3 {
                continue;
            }
            let _ = app.emit(
                "download-progress",
                serde_json::json!({"id": task_id, "state": "paused", "error": last_err}),
            );
            return Err(last_err);
        }
        rename_or_copy(partial, target)?;
        let done = fs::metadata(target).map(|m| m.len() as i64).unwrap_or(0);
        return Ok((done, done.max(total)));
    }
    let _ = app.emit(
        "download-progress",
        serde_json::json!({"id": task_id, "state": "paused", "error": last_err}),
    );
    Err(if last_err.is_empty() { "下载失败".into() } else { last_err })
}

/// rename 失败时退回复制 + 删源：Windows 上目标被占用/跨卷都会让 rename 翻车，
/// 之前翻车后任务照样标记完成，成品却留在 `.part` 里没人管。
fn rename_or_copy(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to).map_err(|e| format!("保存文件失败: {e}"))?;
    let _ = fs::remove_file(from);
    Ok(())
}

/// 进度落库 + 推事件（工人/分段共用）。
/// 进度节流：每任务最少间隔 1.5s 才落库+发事件（多并行时几十条 curl 一起轮询，
/// 600ms×N 工人的事件洪流会把面板刷到点不动——管理员 2026-11-29 改 6 并行「卡死」）。
fn report_progress(
    app: &AppHandle,
    task_id: i64,
    bytes_done: i64,
    bytes_total: i64,
    progress: f64,
    speed: i64,
) {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Instant;
    // task_id -> 上次发射时刻。**按任务精确计时**——不能用数组取模（不同任务撞槽位
    // 会互相顶掉发射，正在下载的那条总量/速率就全空了，1.4.3 修）。
    static LAST: std::sync::OnceLock<Mutex<HashMap<i64, Instant>>> = std::sync::OnceLock::new();
    let map = LAST.get_or_init(|| Mutex::new(HashMap::new()));
    let now = Instant::now();
    {
        let mut m = match map.lock() {
            Ok(m) => m,
            Err(_) => return,
        };
        if now.duration_since(*m.get(&task_id).unwrap_or(&now)).as_millis() < 1500
            && bytes_done < bytes_total
        {
            return; // 间隔没到且任务未完成：中间进度直接丢掉
        }
        m.insert(task_id, now);
        // 防膨胀：只留最近在跑的（表不会大，顺手清一下过期项）
        if m.len() > 256 {
            m.retain(|_, t| now.duration_since(*t).as_secs() < 3600);
        }
    }
    if let Ok(guard) = app.state::<crate::AppState>().inner_lock() {
        if let Some(lib) = guard.library.as_ref() {
            let _ = crate::db::update_download(
                &lib.conn, task_id, "running", progress, "", bytes_done, bytes_total, None,
            );
        }
    }
    let _ = app.emit(
        "download-progress",
        serde_json::json!({
            "id": task_id, "state": "running", "progress": progress,
            "bytesDone": bytes_done, "bytesTotal": bytes_total, "speed": speed,
        }),
    );
}

/// 多连接分段下载：把 [0,total) 均切成 4 段并发拉（Range 请求），
/// 每段独立断点续传（`*.seg{i}`），全部到齐后按序拼接。
/// 代理按连接限速时，这是把单任务速度翻倍/翻四倍的关键。
fn multi_segment(
    app: &AppHandle,
    task_id: i64,
    url: &str,
    partial: &Path,
    referer: Option<&str>,
    total: i64,
) -> Result<(i64, i64), String> {
    let curl = find_curl().ok_or("未找到 curl")?;
    let segs = 4usize;
    let seg_len = total / segs as i64;
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let mut s = 0i64;
    for i in 0..segs {
        let e = if i + 1 == segs { total } else { s + seg_len };
        spans.push((s, e));
        s = e;
    }
    let seg_path = |i: usize| -> PathBuf {
        PathBuf::from(format!("{}.seg{i}", partial.to_string_lossy()))
    };

    let mut last_err = String::new();
    'attempt: for attempt in 0..4 {
        // 起各段的 curl（已有进度的段从断点续）
        let mut children: Vec<(std::process::Child, PathBuf, usize)> = Vec::new();
        for (i, (start0, end)) in spans.iter().enumerate() {
            let sp = seg_path(i);
            let expected = end - start0;
            let mut have = if sp.is_file() {
                fs::metadata(&sp).map(|m| m.len() as i64).unwrap_or(0)
            } else {
                0
            };
            if have > expected {
                // 上一轮遗留的超长/损坏段：重置
                let _ = fs::remove_file(&sp);
                have = 0;
            }
            let from = start0 + have;
            if from >= *end {
                continue; // 这段已经下满
            }
            let mut cmd = crate::proc::quiet(curl.clone());
            cmd.args([
                "-sSL", "--fail", "--retry", "3", "--retry-delay", "2",
                "--connect-timeout", "15", "--speed-limit", "1024", "--speed-time", "60",
                "-A", UA, "-r", &format!("{from}-{}", end - 1),
            ]);
            if let Some(r) = referer {
                cmd.args(["-e", r]);
            }
            cmd.arg("-o").arg(&sp).arg(url);
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
            crate::netproxy::apply(&mut cmd);
            match cmd.spawn() {
                Ok(c) => children.push((c, sp, i)),
                Err(e) => {
                    for (c, _, _) in &mut children {
                        let _ = c.kill();
                    }
                    return Err(format!("启动分段 curl 失败: {e}"));
                }
            }
        }

        if children.is_empty() {
            // 所有段都已就位（上次中断在这里）：直接走拼接
        } else {
            let mut stall_ticks = 0u32;
            let mut last_bytes = -1i64;
            loop {
                // 注意：filter 的闭包拿到的是 &Item，双重引用会让 c 变成不可变借用
                let mut running = 0usize;
                for (c, _, _) in children.iter_mut() {
                    if c.try_wait().map(|st| st.is_none()).unwrap_or(false) {
                        running += 1;
                    }
                }
                std::thread::sleep(Duration::from_millis(600));
                let cur: i64 = spans
                    .iter()
                    .enumerate()
                    .map(|(i, (start0, end))| {
                        let sp = seg_path(i);
                        let raw = if sp.is_file() {
                            fs::metadata(&sp).map(|m| m.len() as i64).unwrap_or(0)
                        } else {
                            0
                        };
                        raw.min(end - start0)
                    })
                    .sum();
                if cur != last_bytes {
                    stall_ticks = 0;
                    let dt = 0.6f64;
                    let speed = ((cur - last_bytes.max(0)) as f64 / dt) as i64;
                    last_bytes = cur;
                    let progress = (cur as f64 / total as f64).clamp(0.0, 0.999);
                    report_progress(app, task_id, cur, total, progress, speed);
                } else {
                    stall_ticks += 1;
                    if stall_ticks >= 75 && running > 0 {
                        // 45 秒整包没有任何增长：把还活着的段都杀掉，重试一轮
                        for (c, _, _) in &mut children {
                            let _ = c.kill();
                        }
                        last_err = "下载停滞 45 秒".into();
                        break;
                    }
                }
                if running == 0 {
                    break;
                }
            }
            // 回收子进程
            let mut any_fail = false;
            for (c, _, _) in &mut children {
                let mut stdout = String::new();
                if let Some(mut out) = c.stdout.take() {
                    let _ = out.read_to_string(&mut stdout);
                }
                match c.wait() {
                    Ok(st) => {
                        if !st.success() {
                            any_fail = true;
                        }
                    }
                    Err(_) => any_fail = true,
                }
            }
            if any_fail {
                last_err = "网络中断（分段保留，重试续传）".into();
                if attempt < 3 {
                    continue 'attempt;
                }
                let _ = app.emit(
                    "download-progress",
                    serde_json::json!({"id": task_id, "state": "paused", "error": last_err}),
                );
                return Err(last_err);
            }
            if last_err == "下载停滞 45 秒" && attempt < 3 {
                continue 'attempt;
            }
        }

        // 校验每段长度：不匹配的段（缺失/超长/被写坏）**直接删掉**，
        // 下一轮 attempt 会从该段现有长度重新续传——原样重试必然再败（1.4.4 修）。
        {
            let mut bad = 0usize;
            for (i, (start0, end)) in spans.iter().enumerate() {
                let sp = seg_path(i);
                let have = if sp.is_file() {
                    fs::metadata(&sp).map(|m| m.len() as i64).unwrap_or(0)
                } else {
                    0
                };
                if have != end - start0 {
                    let _ = fs::remove_file(&sp);
                    bad += 1;
                }
            }
            if bad > 0 {
                last_err = format!("分段长度校验失败（已清 {bad} 段重新续传）");
                if attempt < 3 {
                    continue 'attempt;
                }
                let _ = app.emit(
                    "download-progress",
                    serde_json::json!({"id": task_id, "state": "paused", "error": last_err}),
                );
                return Err(last_err);
            }
        }

        // 按序拼接成 .part
        {
            let mut out = fs::File::create(partial).map_err(|e| format!("写临时文件失败: {e}"))?;
            for i in 0..segs {
                let mut f = fs::File::open(seg_path(i)).map_err(|e| format!("读分段失败: {e}"))?;
                std::io::copy(&mut f, &mut out).map_err(|e| format!("拼接失败: {e}"))?;
            }
            out.sync_all().ok();
        }
        for i in 0..segs {
            let _ = fs::remove_file(seg_path(i));
        }
        let done = fs::metadata(partial).map(|m| m.len() as i64).unwrap_or(0);
        return Ok((done, done.max(total)));
    }
    let _ = app.emit(
        "download-progress",
        serde_json::json!({"id": task_id, "state": "paused", "error": last_err}),
    );
    Err(if last_err.is_empty() { "下载失败".into() } else { last_err })
}

/// 解析 URL 里的文件名，清洗成安全名。
pub fn safe_name(url: &str) -> String {
    let raw = url.rsplit('/').next().unwrap_or("download").split('?').next().unwrap_or("download");
    let decoded = percent_decode(raw);
    decoded.chars().map(|c| match c {
        '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
        _ => c,
    }).collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(h) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(h);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// 检查网络是否可达（给「联网后自动续跑」用）。直连和走代理各试一次：
/// 直连能通就不依赖代理，代理能通也说明下载链路可用。
pub fn network_ok() -> bool {
    let Some(curl) = find_curl() else { return false; };
    let probe = |cmd: &mut std::process::Command| {
        cmd.args(["-s", "--max-time", "6", "-o", "NUL", "https://www.baidu.com"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    if probe(&mut crate::proc::quiet(&curl)) {
        return true;
    }
    let mut proxied = crate::proc::quiet(&curl);
    crate::netproxy::apply(&mut proxied);
    probe(&mut proxied)
}

/// 解析出的标签 + 用户填的标签合并成 hook 的 tags 字段（去重、保序）。
pub fn merge_tag_text(parsed: &[String], extra: &str) -> String {
    let mut all: Vec<String> = Vec::new();
    for raw in parsed
        .iter()
        .map(|s| s.as_str())
        // 分隔表**没有空格**：多词 tag（"big breasts"）会被拆成碎词没法搜（1.4.0 引入、
        // 1.4.4 重新落地——之前的补丁脚本把它覆盖丢了，导致整批 hook/tag 全是碎词）
        .chain(extra.split(['，', ',', '、', ';', '；']))
    {
        let name = raw.trim();
        if !name.is_empty() && !all.iter().any(|x| x == name) {
            all.push(name.to_string());
        }
    }
    all.join(",")
}

/// 下载完成后的入库结果（前端用来提示「进了第几号夹第几条」）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct IngestOutcome {
    pub video_id: i64,
    pub file_name: String,
    pub path: String,
    pub folder_no: i64,
    pub slot_no: i64,
    pub hooks_applied: usize,
}

/// 下载任务的权威网页元数据：任务行 + web_hooks 按原链接直取（1.4.0 起）。
#[derive(Debug, Clone, Default)]
pub struct DownloadMeta {
    pub page_url: String,
    pub author: String,
    pub note: String,
    pub tags: String,
}

/// 汇总一条任务的元数据：任务行自带 tags/page_url 为准，web_hooks 按原链接补作者/备注；
/// 老任务没存作品页时按标题精确补一次（取最新一条 hook）。
fn task_meta(conn: &rusqlite::Connection, task: &crate::models::DownloadTask) -> DownloadMeta {
    let mut page_url = task.page_url.clone();
    let mut tags = task.tags.clone();
    let mut author = String::new();
    let mut note = String::new();
    if page_url.is_empty() && !task.title.trim().is_empty() {
        let row: Option<(String, String, String, String)> = conn
            .query_row(
                "SELECT url, COALESCE(author,''), COALESCE(note,''), COALESCE(tags,'') FROM web_hooks WHERE title=?1 ORDER BY id DESC LIMIT 1",
                rusqlite::params![task.title],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .ok();
        if let Some((u, a, n, tg)) = row {
            page_url = u;
            author = a;
            note = n;
            tags = merge_tag_text(&[tags], &tg);
        }
    }
    if !page_url.is_empty() {
        let hook: Option<(String, String, String)> = conn
            .query_row(
                "SELECT COALESCE(author,''), COALESCE(note,''), COALESCE(tags,'') FROM web_hooks WHERE url=?1",
                rusqlite::params![page_url],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .ok();
        if let Some((a, n, tg)) = hook {
            if !a.is_empty() { author = a; }
            if !n.is_empty() { note = n; }
            tags = merge_tag_text(&[tags], &tg);
        }
    }
    DownloadMeta { page_url, author, note, tags }
}

/// 把刚落盘的文件收进影匣：登记 → 挂网页元数据 → 按导入顺序装箱进编号夹。
///
/// 刻意复用扫描/启动整理同一套函数（upsert_video / organize_numbered），
/// 不另造位置规则：`import_seq` 是导入身份证（MAX+1，只增不复用），
/// `folder_no/slot_no` 由 organize_numbered 按 import_seq 顺序重算（每夹 200）。
pub fn ingest_downloaded(
    lib: &crate::db::LibraryContext,
    rec: &crate::db::VideoRecord,
    meta: &DownloadMeta,
) -> Result<IngestOutcome, String> {
    crate::db::upsert_video(&lib.conn, rec)?;
    let video_id: i64 = lib
        .conn
        .query_row(
            "SELECT id FROM videos WHERE path=?1 AND entry_index=?2",
            rusqlite::params![rec.path, rec.entry_index],
            |r| r.get(0),
        )
        .map_err(|e| format!("入库后找不到条目：{e}"))?;
    // 权威元数据**直接落行**：tag 原文/原链接/作者/备注都来自任务与作品页 hook 的精确
    // 匹配（按 page_url），不再走「文件名模糊匹配」——那条链路一断就是无标签条目，
    // 还会把 A 作品的作者挂到 B 作品上（1.3.x 的 Sparkle 出处挂错就是这么来的）。
    // 入库范式（管理员 2026-11-29）：**备注只留来源链接，作者并进 tag**，
    // 所有 tag 进 tag_text —— 详情页/搜索才干净可用。
    let merged_tags = {
        let mut base = merge_tag_text(&[], &meta.tags);
        if !meta.author.trim().is_empty()
            && !base.split(',').any(|t| t == meta.author.trim())
        {
            base = if base.is_empty() {
                meta.author.trim().to_string()
            } else {
                format!("{base},{}", meta.author.trim())
            };
        }
        base
    };
    let note_value = if meta.page_url.is_empty() { meta.note.clone() } else { meta.page_url.clone() };
    let site_host = meta
        .page_url
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?']).next())
        .unwrap_or("")
        .to_string();
    let _ = lib.conn.execute(
        "UPDATE videos SET tag_text=?2, source_url=?3, source_author=?4,
            note=?5, source_site=?6 WHERE id=?1",
        rusqlite::params![video_id, merged_tags, meta.page_url, meta.author, note_value, site_host],
    );
    // 挂完就把对应 hook 标成已应用，防止它以后再按标题飘到别的文件上
    if !meta.page_url.is_empty() {
        let _ = lib.conn.execute(
            "UPDATE web_hooks SET applied_video_id=?2 WHERE url=?1 AND applied_video_id=0",
            rusqlite::params![meta.page_url, video_id],
        );
    }
    // 其它来源的 hook（浏览器另外登记的）照常应用；失败不影响入库
    let hooks_applied = crate::db::apply_pending_hooks(&lib.conn).unwrap_or(0);
    // downloads/ 里的散落文件按导入顺序收进 1..N 号夹，与「扫描/启动整理」同一规则。
    // 整理失败（同名冲突等）**不要**让整个入库报错：文件已落盘、行已建，
    // 启动时的后台整理会再扫一遍把 0-0 的行收进编号夹。这里吞掉错误继续。
    if crate::db::needs_organize(&lib.root) {
        if let Err(e) = crate::db::organize_numbered(lib, crate::db::FOLDER_CAP) {
            eprintln!("[downloader] 入库后整理失败（启动整理会重试）：{e}");
        }
    }
    let (path, folder_no, slot_no, file_name): (String, i64, i64, String) = lib
        .conn
        .query_row(
            "SELECT path, folder_no, slot_no, file_name FROM videos WHERE id=?1",
            rusqlite::params![video_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|e| e.to_string())?;
    Ok(IngestOutcome { video_id, file_name, path, folder_no, slot_no, hooks_applied })
}

/// 补入库：`wait_tag` 任务在元数据到位后自动入库打标。
/// 触发点：浏览器 hook 到达（bridge）/ 手动入队 / 「续跑」/ 启动。
pub fn retry_wait_tag(app: AppHandle, _root: PathBuf) {
    std::thread::spawn(move || {
        let st = app.state::<crate::AppState>().clone();
        let Ok(guard) = st.inner_lock() else { return };
        let Some(lib) = guard.library.as_ref() else { return };
        let rows: Vec<crate::models::DownloadTask> = {
            let mut stmt = match lib.conn.prepare(
                "SELECT id, url, title, site, state, progress, target_path, tags, created_at, updated_at, error, bytes_done, bytes_total, COALESCE(page_url,'') FROM download_tasks WHERE state='wait_tag' ORDER BY id ASC",
            ) {
                Ok(stmt) => stmt,
                Err(_) => return,
            };
            let map = |r: &rusqlite::Row<'_>| -> rusqlite::Result<crate::models::DownloadTask> {
                Ok(crate::models::DownloadTask {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    site: r.get(3)?,
                    state: r.get(4)?,
                    progress: r.get(5)?,
                    target_path: r.get(6)?,
                    tags: r.get(7)?,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                    error: r.get(10)?,
                    bytes_done: r.get(11)?,
                    bytes_total: r.get(12)?,
                    cover: String::new(),
                    page_url: r.get(13)?,
                    video_id: 0,
                })
            };
            match stmt.query_map([], map) {
                Ok(rows) => rows.filter_map(Result::ok).collect(),
                Err(_) => return,
            }
        };
        for task in rows {
            let meta = task_meta(&lib.conn, &task);
            if meta.tags.trim().is_empty() {
                continue; // 元数据还没到位，留着等下一次触发
            }
            let target = PathBuf::from(&task.target_path);
            if task.target_path.is_empty() || !target.exists() {
                let _ = crate::db::update_download(
                    &lib.conn, task.id, "failed", 1.0, "补入库失败：下载文件不见了",
                    task.bytes_done, task.bytes_total, None,
                );
                continue;
            }
            let rec = crate::media::record_for_file(&target);
            match ingest_downloaded(lib, &rec, &meta) {
                Ok(out) => {
                    let _ = crate::db::update_download(
                        &lib.conn, task.id, "done", 1.0, "", task.bytes_done, task.bytes_total,
                        Some(&out.path),
                    );
                    let _ = app.emit(
                        "download-progress",
                        serde_json::json!({
                            "id": task.id, "state": "done", "ingested": true,
                            "videoId": out.video_id, "folderNo": out.folder_no,
                            "slotNo": out.slot_no, "file": out.file_name, "path": out.path,
                        }),
                    );
                }
                Err(e) => {
                    let _ = crate::db::update_download(
                        &lib.conn, task.id, "failed", 1.0, &format!("补入库失败：{e}"),
                        task.bytes_done, task.bytes_total, Some(&task.target_path),
                    );
                }
            }
        }
    });
}

/// 后台任务循环：启动时与网络恢复时调用，把 queued 任务逐个跑完。
/// 当前活着的下载工人数。`run_queue` 每次「补齐」到设置里的并行数，
/// 而不是旧版的「有人占用就整次忽略」——那会让第二个工人永远生不出来，
/// 表现就是「并行数量最多只有一个」。
static ACTIVE_WORKERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// 空闲轮询间隔与收工阈值：3 分钟没任务就退出，下次 `run_queue` 再补位。
const IDLE_SLEEP_SECS: u64 = 5;
const IDLE_ROUNDS: u32 = 36;

pub fn run_queue(app: AppHandle, root: PathBuf, _max_items: usize) {
    std::thread::spawn(move || {
        let want = configured_workers(&app);
        let already = ACTIVE_WORKERS.load(Ordering::SeqCst);
        let _ = app.emit(
            "download-progress",
            serde_json::json!({"event": "queue-start", "workers": want, "already": already}),
        );
        // 去重上线前可能堆了同一 URL 的多条任务行：只留最新一条
        if already == 0 {
            let st = app.state::<crate::AppState>().clone();
            if let Ok(guard) = st.inner_lock() {
                if let Ok(lib) = guard.library.as_ref().ok_or("库未打开") {
                    let _ = crate::db::prune_duplicate_downloads(&lib.conn);
                }
            }
        }
        // 只补差额：已有 1 个工人、设置 4 → 再起 3 个。领取本身是原子的，多起也不怕抢。
        for _ in already..want {
            ACTIVE_WORKERS.fetch_add(1, Ordering::SeqCst);
            let a = app.clone();
            let r = root.clone();
            std::thread::spawn(move || {
                worker_loop(a, r);
                ACTIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
}

/// 从设置读并行数（1~6，异常回落 2）。
fn configured_workers(app: &AppHandle) -> usize {
    let st = app.state::<crate::AppState>().clone();
    let n = st
        .inner_lock()
        .ok()
        .map(|guard| guard.settings.download_parallel)
        .unwrap_or(2);
    (n as usize).clamp(1, 6)
}

/// 单个下载工人：原子领取一条 queued 任务（`claim_next_download` 带状态条件，
/// 两个工人不会抢到同一条），下完再领，直到队列空。
fn worker_loop(app: AppHandle, root: PathBuf) {
    let mut idle = 0u32;
    loop {
        let task: Option<DownloadTask> = {
            let st = app.state::<crate::AppState>().clone();
            let Ok(guard) = st.inner_lock() else { return };
            let Some(lib) = guard.library.as_ref() else { return };
            crate::db::claim_next_download(&lib.conn).ok().flatten()
        };
        let Some(task) = task else {
            idle += 1;
            if idle > IDLE_ROUNDS {
                return;
            }
            std::thread::sleep(Duration::from_secs(IDLE_SLEEP_SECS));
            continue;
        };
        idle = 0;
        let _ = app.emit(
            "download-progress",
            serde_json::json!({"id": task.id, "state": "running"}),
        );
        if !network_ok() {
            let st = app.state::<crate::AppState>().clone();
            if let Ok(guard) = st.inner_lock() {
                if let Some(lib) = guard.library.as_ref() {
                    let _ = crate::db::update_download(
                        &lib.conn, task.id, "paused", task.progress,
                        "离线，等待联网续传", task.bytes_done, task.bytes_total, None,
                    );
                }
            }
            let _ = app.emit(
                "download-progress",
                serde_json::json!({"id": task.id, "state": "paused", "error": "离线，等待联网续传"}),
            );
            std::thread::sleep(Duration::from_secs(10));
            continue;
        }

        let out_dir = root.join("downloads");
        let target = if task.target_path.is_empty() {
            // 这些站点的直链文件名是 3160935_2160p.mp4/令牌 这种，不能用它当文件名，
            // 统一用作品标题命名（下载后按标题挂标签/出处也靠它）
            let title_named = task.site.contains("hanime1")
                || task.site.contains("hembed")
                || task.site.contains("rule34video");
            if title_named && !task.title.trim().is_empty() {
                let mut n = safe_name(&task.title);
                if !n.to_ascii_lowercase().ends_with(".mp4") {
                    n.push_str(".mp4");
                }
                out_dir.join(n)
            } else {
                out_dir.join(safe_name(&task.url))
            }
        } else {
            PathBuf::from(&task.target_path)
        };
        let referer = if task.site.contains("hanime1") || task.site.contains("hembed") {
            Some("https://hanime1.me/")
        } else if task.site.contains("rule34video") {
            Some("https://rule34video.com/")
        } else {
            None
        };

        match download_one(&app, task.id, &task.url, &target, referer) {
            Ok((done, total)) => {
                // 自愈：历史版本/竞态可能留下完整 .part 没转正——入库前补一次 rename，
                // 绝不让 DB 登记不存在的文件（1.4.6）
                if !target.exists() {
                    let legacy = target.with_file_name(format!(
                        "{}.part",
                        target.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    if legacy.is_file() {
                        let _ = rename_or_copy(&legacy, &target);
                    }
                }
                // 后端闭环：下载落盘后立刻入库并按库的导入规则归档
                let rec = crate::media::record_for_file(&target);
                let st = app.state::<crate::AppState>().clone();
                let Ok(guard) = st.inner_lock() else { return };
                if let Some(lib) = guard.library.as_ref() {
                    // 铁律（管理员 2026-11-29）：**没拿到 tag 不准入库**——防止重复下载
                    // 和无法检索。文件留在 downloads/，任务转 wait_tag；hook 到位后自动补入库。
                    let meta = task_meta(&lib.conn, &task);
                    if meta.tags.trim().is_empty() {
                        let _ = crate::db::update_download(
                            &lib.conn, task.id, "wait_tag", 1.0,
                            "未获取到标签：等浏览器登记元数据后自动入库（或点「续跑」重试）",
                            done, total, Some(&target.to_string_lossy()),
                        );
                        let _ = app.emit(
                            "download-progress",
                            serde_json::json!({"id": task.id, "state": "wait_tag"}),
                        );
                        continue;
                    }
                    match ingest_downloaded(lib, &rec, &meta) {
                        Ok(out) => {
                            let _ = crate::db::update_download(
                                &lib.conn, task.id, "done", 1.0, "", done, total, Some(&out.path),
                            );
                            let _ = app.emit(
                                "download-progress",
                                serde_json::json!({
                                    "id": task.id, "state": "done", "ingested": true,
                                    "videoId": out.video_id, "folderNo": out.folder_no,
                                    "slotNo": out.slot_no, "hooksApplied": out.hooks_applied,
                                    "file": out.file_name, "path": out.path,
                                }),
                            );
                        }
                        Err(e) => {
                            eprintln!("[downloader] 任务 {} 入库失败：{e}", task.id);
                            // 入库失败不再标 done（文件会变成没人管的孤儿），转 failed 让人看得见
                            let _ = crate::db::update_download(
                                &lib.conn, task.id, "failed", 1.0, &format!("入库失败：{e}"),
                                done, total, Some(&target.to_string_lossy()),
                            );
                            let _ = app.emit(
                                "download-progress",
                                serde_json::json!({
                                    "id": task.id, "state": "failed", "ingested": false,
                                    "error": e, "path": target.to_string_lossy(),
                                }),
                            );
                        }
                    }
                }
            }
            Err(e) => {
                let st = app.state::<crate::AppState>().clone();
                if let Ok(guard) = st.inner_lock() {
                    if let Some(lib) = guard.library.as_ref() {
                        let _ = crate::db::update_download(
                            &lib.conn, task.id, "paused", task.progress, &e,
                            task.bytes_done, task.bytes_total, None,
                        );
                    }
                }
                let _ = app.emit(
                    "download-progress",
                    serde_json::json!({"id": task.id, "state": "paused", "error": e}),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_known_direct_links() {
        let html = r#"
          <html><head><title>测试页 - Example</title></head><body>
          <video src="https://cdn.example.com/a/BIG_BUCK_BUNNY.mp4?token=1"></video>
          <a href="/videos/ep02.mkv">ep02</a>
          <meta property="og:video" content="//cdn.example.com/trailer.webm">
          <img src="cover.jpg"><img src="thumb.png">
          </body></html>"#;
        let list = extract_candidates(html, "https://example.com/post/1");
        assert!(list.iter().any(|c| c.url.contains("BIG_BUCK_BUNNY.mp4") && c.kind == "video"));
        assert!(list.iter().any(|c| c.url == "https://example.com/videos/ep02.mkv"));
        assert!(list.iter().any(|c| c.url.contains("trailer.webm")));
    }

    #[test]
    fn parse_rule34_flashvars() {
        let html = r#"<html><head><title>Eula x Hutao Full video</title></head><body>
<script>
var flashvars = {
  video_title: 'Eula x Hutao Full video',
  video_models: 'Sodeno19',
  video_tags: 'hu tao (genshin impact), eula (genshin impact), foot focus, blowjob',
  video_url: 'https://rule34video.com/get_file/47/a/3160000/3160935/3160935_360.mp4/?v-acctoken=x',
  video_url_text: '360p',
  video_alt_url: 'https://rule34video.com/get_file/47/b/3160000/3160935/3160935_480.mp4/?v-acctoken=x',
  video_alt_url_text: '480p',
  video_alt_url2: 'https://rule34video.com/get_file/47/c/3160000/3160935/3160935_720.mp4/?v-acctoken=x',
  video_alt_url2_text: '720p',
  video_alt_url3: 'https://rule34video.com/get_file/47/d/3160000/3160935/3160935_1080.mp4/?v-acctoken=x',
  video_alt_url3_text: '1080p',
  video_alt_url4: 'https://rule34video.com/get_file/47/e/3160000/3160935/3160935_2160p.mp4/?v-acctoken=x',
  video_alt_url4_text: '4k',
  postfix: '_360.mp4'
};
</script></body></html>"#;
        let (title, author, tags, media) = parse_rule34(html);
        assert_eq!(title, "Eula x Hutao Full video");
        assert_eq!(author, "Sodeno19");
        assert!(tags.iter().any(|t| t == "foot focus"), "标签没抓到：{tags:?}");
        let qs: Vec<&str> = media.iter().map(|(q, _)| q.as_str()).collect();
        assert_eq!(qs, vec!["360p", "480p", "720p", "1080p", "2160p"], "画质档位不对：{qs:?}");
        assert!(media.iter().all(|(_, u)| u.contains("v-acctoken")), "直链丢了令牌");
    }

    /// rule34video 真机自检（默认跳过）：`cargo test --lib resolve_rule34_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn resolve_rule34_real() {
        let rep = resolve("https://rule34video.com/video/3160935/eula-x-hutao-full-video/")
            .expect("解析应成功");
        println!("note = {}", rep.note);
        for c in &rep.candidates {
            println!("quality={:<7} url={}", c.quality, c.url);
        }
        assert!(rep.candidates.len() >= 4, "画质档位太少：{}", rep.candidates.len());
        assert_eq!(rep.candidates[0].quality, "2160p", "默认应是最高画质");
        assert_eq!(rep.author, "Sodeno19");
    }

    /// 真机自检（默认跳过；网络可用时跑 `cargo test --lib resolve_real_page -- --ignored --nocapture`）：
    /// 只解析页面，不下载，用来确认候选画质与「默认最高画质」文案。
    #[test]
    #[ignore]
    fn resolve_real_page() {
        let rep = resolve("https://hanime1.me/watch?v=110652").expect("解析应成功");
        println!("note = {}", rep.note);
        for c in &rep.candidates {
            println!("quality={:<7} name={} url={}", c.quality, c.name, c.url);
        }
        assert!(!rep.candidates.is_empty());
        let rank = |q: &str| match q {
            "2160p" => 5,
            "1440p" => 4,
            "1080p" => 3,
            "720p" => 2,
            "480p" => 1,
            _ => 0,
        };
        let first = rank(&rep.candidates[0].quality);
        assert!(
            rep.candidates.iter().all(|c| rank(&c.quality) <= first),
            "第一条应是最高画质：{:?}",
            rep.candidates.iter().map(|c| &c.quality).collect::<Vec<_>>()
        );
        let mut qs: Vec<&str> = rep.candidates.iter().map(|c| c.quality.as_str()).collect();
        let before = qs.len();
        qs.sort_unstable();
        qs.dedup();
        assert_eq!(qs.len(), before, "同一画质只应有一条：{:?}", rep.candidates.iter().map(|c| &c.quality).collect::<Vec<_>>());
    }

    #[test]
    fn quality_labels_from_url() {
        assert_eq!(quality_of("https://vdownload.hembed.com/409438-2160p.mp4"), "2160p");
        assert_eq!(quality_of("https://x/a-4K.mp4"), "2160p");
        assert_eq!(quality_of("https://x/%E7%89%87-1080p.mp4?secure=1"), "1080p");
        assert_eq!(quality_of("https://x/a_720p.mp4"), "720p");
        assert_eq!(quality_of("https://x/a-1440p.mp4"), "1440p");
        // 令牌里的字符不能当画质（真实踩过：token=14kBIe... 被当成 4K）
        assert_eq!(quality_of("https://x/110652-480p.mp4?token=14kBIeitk8TBQ"), "480p");
        assert_eq!(quality_of("https://x/clip.mp4"), "");
        // 页面里同名多画质：候选要带上画质，前端才分得清
        let html = r#"<video src="https://cdn.x/a-1080p.mp4"></video><a href="https://cdn.x/a-720p.mp4">720</a>"#;
        let list = extract_candidates(html, "https://x/watch/1");
        let q: Vec<&str> = list.iter().map(|c| c.quality.as_str()).collect();
        assert!(q.contains(&"1080p") && q.contains(&"720p"), "候选画质没带上：{q:?}");
    }

    #[test]
    fn safe_name_strips_tricks() {
        assert_eq!(safe_name("https://x/a/hello%20world.mp4?x=1"), "hello world.mp4");
        assert_eq!(safe_name("https://x/a/..%2Fevil.mp4"), ".._evil.mp4");
    }

    #[test]
    fn site_extraction() {
        assert_eq!(site_of("https://www.bilibili.com/video/av1"), "bilibili.com");
    }

    // 2026-11-28 按管理员从浏览器抓的真实 hanime 结构验证
    // （vdownload.hembed.com 直链 + search?genre/tags/query 三类链接）
    #[test]
    fn parse_hanime_watch_real_structure() {
        let html = r#"<!DOCTYPE html>
<html><head>
<title>[CBX-CJW] 胡桃-フータオ-HuTao【Genshin Impact】 - Hanime1.me</title>
<meta name="keywords" content="原神, 胡桃, 4K, 內射, 無碼, 同人作品" />
</head><body>
<a href="https://hanime1.me/search?genre=裏番">裏番</a>
<a href="https://hanime1.me/search?genre=MMD">MMD</a>
<a href="https://hanime1.me/search?genre=3DCG">3DCG</a>
<a href="https://hanime1.me/search?query=CBX-CJW">CBX-CJW</a>
<a href="/search?query=%E5%8E%9F%E7%A5%9E">#&nbsp;原神</a>
<a href="/search?query=%E8%83%A1%E6%A1%83">#&nbsp;胡桃</a>
<a href="/search?tags%5B%5D=4K">4K (1)</a>
<a href="/search?tags%5B%5D=%E7%84%A1%E7%A2%BC">无码 (1)</a>
<script>var s = "https:\/\/vdownload.hembed.com\/409438-1080p.mp4?secure=bqvNSmaR9TO2k4y0Twptxg==,1795885260";</script>
</body></html>"#;
        let (title, author, tags) = parse_hanime_watch(html);
        assert_eq!(title, "[CBX-CJW] 胡桃-フータオ-HuTao【Genshin Impact】");
        assert_eq!(author, "CBX-CJW");
        for expect in ["原神", "胡桃", "4K", "內射", "無碼", "同人作品"] {
            assert!(tags.iter().any(|t| t == expect), "缺标签 {expect}，实际 {tags:?}");
        }
        // 站点导航栏目不是作品标签，不能混进来
        assert!(!tags.iter().any(|t| t == "裏番" || t == "泡麵番"), "导航栏目混进标签：{tags:?}");
        // HTML 实体要解码
        assert!(!tags.iter().any(|t| t.contains("nbsp")), "&nbsp; 未解码：{tags:?}");
        // 视频直链正则（含 JSON 转义 \/ 形式），解出来应是可下载的直链
        let re = Regex::new(r#"https?:\\?/\\?/[^"'\s<>]+?\.mp4(?:\?[^"'\s<>]*)?"#).unwrap();
        let urls: Vec<String> = re.find_iter(html).map(|m| m.as_str().replace("\\/", "/")).collect();
        assert!(
            urls.iter().any(|u| u.contains("vdownload.hembed.com/409438-1080p.mp4?secure=")),
            "实际 {urls:?}"
        );
    }
}
