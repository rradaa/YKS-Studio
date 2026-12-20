use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResponse {
    pub available: bool,
    pub current_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgressEvent {
    downloaded: usize,
    total: Option<u64>,
    percent: Option<u8>,
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> UpdateCheckResponse {
    let current_version = app.package_info().version.to_string();

    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            return UpdateCheckResponse {
                available: false,
                current_version,
                version: None,
                body: None,
                date: None,
                error: Some(format!("Güncelleyici başlatılamadı: {e}")),
            };
        }
    };

    match updater.check().await {
        Ok(Some(update)) => UpdateCheckResponse {
            available: true,
            current_version,
            version: Some(update.version.clone()),
            body: update.body.clone(),
            date: update.date.map(|d| d.to_string()),
            error: None,
        },
        Ok(None) => UpdateCheckResponse {
            available: false,
            current_version,
            version: None,
            body: None,
            date: None,
            error: None,
        },
        Err(e) => UpdateCheckResponse {
            available: false,
            current_version,
            version: None,
            body: None,
            date: None,
            error: Some(e.to_string()),
        },
    }
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Güncelleyici başlatılamadı: {e}"))?;

    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Güncelleme kontrol edilemedi: {e}"))?
    else {
        return Ok(());
    };

    let mut downloaded: usize = 0;
    let emit_app = app.clone();

    update
        .download_and_install(
            move |chunk_length, content_length| {
                downloaded = downloaded.saturating_add(chunk_length);
                let percent = content_length.and_then(|total| {
                    (downloaded as u64)
                        .saturating_mul(100)
                        .checked_div(total)
                        .map(|p| p.min(100) as u8)
                });
                let _ = emit_app.emit(
                    "update-progress",
                    DownloadProgressEvent {
                        downloaded,
                        total: content_length,
                        percent,
                    },
                );
            },
            || {},
        )
        .await
        .map_err(|e| format!("Güncelleme yüklenemedi: {e}"))?;

    app.restart();
}
