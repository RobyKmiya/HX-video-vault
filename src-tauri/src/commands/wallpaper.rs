//! `wallpaper` 命令组：壁纸锁的读取/保存/密码/校验与缓存路径。
use super::prelude::*;
use crate::wallpaper::{
    cached_paths, ensure_rescue_script, ensure_walls_cached, flag_path, hash_password,
    lock_disabled_by_flag, WallpaperLock,
};

#[tauri::command]
pub(crate) fn get_wallpaper_lock(app: AppHandle, state: State<'_, AppState>) -> Result<WallpaperLock, String> {
    let mut lock = state.lock()?.settings.wallpaper_lock.clone().unwrap_or_default();
    if lock_disabled_by_flag(&app) {
        lock.enabled = false;
    }
    // 哈希与盐不下发前端；只告诉它「有没有密码」（先算再清，顺序不能反）。
    lock.has_password = !lock.password_hash.is_empty();
    lock.password_hash.clear();
    lock.salt.clear();
    Ok(lock)
}

#[tauri::command]
pub(crate) fn save_wallpaper_lock(app: AppHandle, state: State<'_, AppState>, config: WallpaperLock) -> Result<WallpaperLock, String> {
    let existing = state
        .lock()?
        .settings
        .wallpaper_lock
        .clone()
        .unwrap_or_default();
    let next = WallpaperLock {
        enabled: config.enabled,
        // 密码只走 set_wallpaper_password，这里原样保留。
        has_password: !existing.password_hash.is_empty(),
        password_hash: existing.password_hash,
        salt: existing.salt,
        walls: config.walls,
        interval_secs: config.interval_secs,
    };
    if next.enabled {
        // 开启锁 = 删掉救急标记：用户明确要锁，就不再绕过。
        if let Some(flag) = flag_path(&app) {
            let _ = fs::remove_file(flag);
        }
        ensure_rescue_script(&app);
    }
    {
        let mut ctx = state.lock()?;
        ctx.settings.wallpaper_lock = Some(next.clone());
        write_settings(&app, &ctx.settings)?;
    }
    // 保存即缓存：把壁纸复制到本地，锁屏/启动不再依赖外接硬盘唤醒。
    ensure_walls_cached(&app, &next.walls);
    let mut out = next;
    out.password_hash.clear();
    out.salt.clear();
    Ok(out)
}

#[tauri::command]
pub(crate) fn set_wallpaper_password(state: State<'_, AppState>, app: AppHandle, password: String) -> Result<WallpaperLock, String> {
    let mut ctx = state.lock()?;
    let mut lock = ctx.settings.wallpaper_lock.clone().unwrap_or_default();
    if password.is_empty() {
        lock.password_hash.clear();
        lock.salt.clear();
    } else {
        let salt = format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        lock.password_hash = hash_password(&password, &salt);
        lock.salt = salt;
    }
    lock.has_password = !lock.password_hash.is_empty();
    ctx.settings.wallpaper_lock = Some(lock.clone());
    write_settings(&app, &ctx.settings)?;
    let mut out = lock;
    out.password_hash.clear();
    out.salt.clear();
    Ok(out)
}

#[tauri::command]
pub(crate) fn verify_wallpaper_password(state: State<'_, AppState>, password: String) -> Result<bool, String> {
    let lock = state.lock()?.settings.wallpaper_lock.clone().unwrap_or_default();
    // 没有密码时，任何输入（包括空）都算通过——「默认无密码」。
    if lock.password_hash.is_empty() {
        return Ok(true);
    }
    Ok(hash_password(&password, &lock.salt) == lock.password_hash)
}

/// 每张壁纸的缓存完整路径（前端 convertFileSrc 转 asset://；没有缓存的项是 null）。
#[tauri::command]
pub(crate) fn wallpaper_cache_urls(app: AppHandle, walls: Vec<crate::wallpaper::WallpaperSource>) -> Result<Vec<Option<String>>, String> {
    Ok(cached_paths(&app, &walls))
}
