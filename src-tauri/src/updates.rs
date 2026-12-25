use crate::{
    organize::{message, Outcome},
    service::Service,
};
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

async fn latest(app: &AppHandle) -> Outcome<Option<Update>> {
    app.updater_builder()
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(message)?
        .check()
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn check_version(app: AppHandle) -> Outcome<Option<serde_json::Value>> {
    let update = latest(&app).await?;
    Ok(update.map(|u| serde_json::json!({"version": u.version, "notes": u.body})))
}

#[tauri::command]
pub async fn install_version(app: AppHandle, version: String) -> Outcome<()> {
    let update = latest(&app)
        .await?
        .filter(|u| u.version == version)
        .ok_or("版本已变化，请重新检查更新。")?;
    let prefix = format!("https://github.com/yixing233/FileDirect/releases/download/v{version}/");
    if !update.download_url.as_str().starts_with(&prefix) {
        return Err("安装包来源与版本不匹配。".into());
    }
    let mut received = 0;
    let mut previous = 0;
    let bytes = update
        .download(
            |n, total| {
                received += n as u64;
                if let Some(size) = total.filter(|n| *n > 0) {
                    let percent = (received * 100 / size).min(100);
                    if percent > previous {
                        previous = percent;
                        let _ = app.emit("update-progress", percent);
                    }
                }
            },
            || (),
        )
        .await
        .map_err(message)?;
    // Finish any active batch and history write before the installer exits this process.
    let state = app.state::<Mutex<Service>>();
    let _idle = state
        .lock()
        .map_err(|_| "文件服务不可用，请重启后再更新。")?;
    update.install(bytes).map_err(message)
}
