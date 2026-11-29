//! 壁纸锁（画匣同款，管理员 2026-11-29）：启动先看到自己的壁纸，输密码（默认无密码
//! 点一下即进）才进库。定位是防君子不防小人，不做防破解。
//!
//! 它取代「--silent 静默守护」的隐私职责：窗口可以正常开着，别人看到的只是壁纸；
//! 没有后台守护实例，也就没有静默/唤窗带来的标志失同步一类冲突（1.2.20 的教训）。
//!
//! 救急：安装目录放 `关闭壁纸锁.cmd`，只创建 `wallpaper-lock-off.flag` 标记文件；
//! 启动读配置时看到标记就把锁视为关闭。不碰 JSON、不调 PowerShell，最不容易坏。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// 壁纸来源。影匣只支持 `file`（本地图片绝对路径）；kind 留着是为了与画匣配置格式同构。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperSource {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub reference: String,
    /// 显示区域（object-position 百分比，0-100）。锁屏壁纸不响应拖动，
    /// 显示区域在设置页里拖裁剪框来定（画匣 2026-11-27 同款约定）。
    #[serde(default)]
    pub crop: Option<WallpaperCrop>,
}

/// 壁纸显示区域：x/y 都是 0-100 的百分比（50/50 = 居中）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperCrop {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

/// 壁纸锁配置。存进 settings.json（安装目录的救急 cmd 才救得了急）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperLock {
    #[serde(default)]
    pub enabled: bool,
    /// FNV-1a 64 + 盐。空串 = 无密码，点一下即进（默认无密码）。
    #[serde(default)]
    pub password_hash: String,
    #[serde(default)]
    pub salt: String,
    #[serde(default)]
    pub walls: Vec<WallpaperSource>,
    /// 轮换间隔秒；0 或只有一张时不轮换。
    #[serde(default)]
    pub interval_secs: u64,
    /// 是否已设密码（只给前端做界面分支用，哈希与盐不下发）。
    #[serde(default)]
    pub has_password: bool,
}

/// FNV-1a 64：够「防君子」，不引第三方依赖。
pub(crate) fn hash_password(password: &str, salt: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in salt.as_bytes().iter().chain(password.as_bytes()) {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// 救急标记：exe 同目录的 `wallpaper-lock-off.flag`。
pub(crate) fn flag_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join("wallpaper-lock-off.flag"))
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|dir| dir.join("wallpaper-lock-off.flag")))
        })
}

/// 锁开着时读到这个标记 = 视为关闭（救急通道）。
pub(crate) fn lock_disabled_by_flag(app: &AppHandle) -> bool {
    flag_path(app).map(|p| p.exists()).unwrap_or(false)
}

/// 写救急脚本（只在不存在时写）。纯 cmd，不依赖 PowerShell。
pub(crate) fn ensure_rescue_script(app: &AppHandle) {
    let Some(dir) = flag_path(app).and_then(|p| p.parent().map(|d| d.to_path_buf())) else {
        return;
    };
    let script = dir.join("关闭壁纸锁.cmd");
    if script.exists() {
        return;
    }
    let body = "@echo off\r\n\
> \"%~dp0wallpaper-lock-off.flag\" echo disabled\r\n\
echo 已关闭壁纸锁，下次启动影匣会直接进入。\r\n\
echo 想重新开启：打开影匣 - 设置 - 壁纸锁，关掉再开一次即可。\r\n\
pause\r\n";
    let _ = fs::write(&script, body.as_bytes());
}

/// 壁纸本地缓存目录（AppData/wallpaper-cache）。壁纸源文件可能在外接硬盘上，
/// 唤醒时锁屏/启动屏跟着卡（画匣 2026-11-27 实测）：保存配置时复制一份到本地。
pub(crate) fn cache_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("wallpaper-cache"))
}

/// 缓存文件名：kind + 引用串的 FNV-1a 64 + 原扩展名（取不到/可疑就 .jpg）。
fn cache_name(kind: &str, reference: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!("{kind}:{reference}").as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let ext = PathBuf::from(reference)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "jpg".to_string());
    format!("wp-{kind}-{hash:016x}.{ext}")
}

/// 把每张壁纸复制进本地缓存（后台线程，不阻塞保存）。已存在就跳过。
pub(crate) fn ensure_walls_cached(app: &AppHandle, walls: &[WallpaperSource]) {
    let Some(dir) = cache_dir(app) else { return };
    let mut jobs: Vec<(PathBuf, PathBuf)> = Vec::new();
    for wall in walls {
        if wall.kind != "file" || wall.reference.is_empty() {
            continue;
        }
        let from = PathBuf::from(&wall.reference);
        if !from.is_file() {
            continue;
        }
        let to = dir.join(cache_name(&wall.kind, &wall.reference));
        if !to.exists() {
            jobs.push((from, to));
        }
    }
    if jobs.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        for (from, to) in jobs {
            if fs::copy(&from, &to).is_err() {
                eprintln!("[wallpaper] 缓存壁纸失败：{}", from.display());
            }
        }
    });
}

/// 每张壁纸的缓存**完整路径**（没缓存过返回 None，前端退回 asset:// 原地址）。
pub(crate) fn cached_paths(app: &AppHandle, walls: &[WallpaperSource]) -> Vec<Option<String>> {
    let Some(dir) = cache_dir(app) else {
        return walls.iter().map(|_| None).collect();
    };
    walls
        .iter()
        .map(|wall| {
            if wall.kind != "file" || wall.reference.is_empty() {
                return None;
            }
            let path = dir.join(cache_name(&wall.kind, &wall.reference));
            path.exists().then(|| path.to_string_lossy().into_owned())
        })
        .collect()
}
