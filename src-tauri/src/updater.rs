use serde::Serialize;
use std::fs;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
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
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<String>,
}

/// Güncelleme kurulmadan önce mevcut veri dosyasının ve çalışan exe'nin güvenli yedeğini alır.
fn backup_before_update(app: &AppHandle, target_version: &str) {
    let Ok(data_dir) = app.path().app_data_dir() else {
        return;
    };
    let backup_root = data_dir.join("update-backup");
    if fs::create_dir_all(&backup_root).is_err() {
        return;
    }

    // 1. Kullanıcı deneme verisini yedekle
    let data_file = data_dir.join("data.json");
    if data_file.exists() {
        let safe_ver: String = target_version
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
            .collect();
        let _ = fs::copy(&data_file, backup_root.join(format!("data-before-v{safe_ver}.json")));
        let _ = fs::copy(&data_file, backup_root.join("data-latest-backup.json"));
    }

    // 2. Çalışan mevcut yürütülebilir dosyanın yedeğini al (son önceki sürüm)
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(exe_name) = current_exe.file_name() {
            let exe_backup_dir = backup_root.join("previous-exe");
            let _ = fs::remove_dir_all(&exe_backup_dir);
            if fs::create_dir_all(&exe_backup_dir).is_ok() {
                let _ = fs::copy(&current_exe, exe_backup_dir.join(exe_name));
            }
        }
    }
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
    let cleanup_app = app.clone();
    let updater = app
        .updater_builder()
        .on_before_exit(move || {
            cleanup_app.cleanup_before_exit();
        })
        .build()
        .map_err(|e| format!("Güncelleyici başlatılamadı: {e}"))?;

    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Güncelleme kontrol edilemedi: {e}"))?
    else {
        return Ok(());
    };

    // Kurulumdan önce veri ve mevcut ikili yedeğini bloklamadan al
    let backup_app = app.clone();
    let backup_ver = update.version.clone();
    let _ = tokio::task::spawn_blocking(move || {
        backup_before_update(&backup_app, &backup_ver);
    })
    .await;

    let mut downloaded: usize = 0;
    let mut last_percent: Option<u8> = None;
    let mut last_emit = Instant::now() - Duration::from_millis(200);
    let emit_app = app.clone();
    let finish_app = app.clone();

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
                let should_emit = percent != last_percent
                    || last_emit.elapsed() >= Duration::from_millis(100)
                    || content_length.is_some_and(|total| downloaded as u64 >= total);
                if should_emit {
                    last_percent = percent;
                    last_emit = Instant::now();
                    let _ = emit_app.emit(
                        "update-progress",
                        DownloadProgressEvent {
                            downloaded,
                            total: content_length,
                            percent,
                            stage: Some("downloading".to_string()),
                        },
                    );
                }
            },
            move || {
                let _ = finish_app.emit(
                    "update-progress",
                    DownloadProgressEvent {
                        downloaded: 0,
                        total: None,
                        percent: Some(100),
                        stage: Some("installing".to_string()),
                    },
                );
            },
        )
        .await
        .map_err(|e| format!("Güncelleme yüklenemedi: {e}"))?;

    app.restart();
}
