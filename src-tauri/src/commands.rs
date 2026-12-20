use crate::dpapi;
use crate::gemini::{self, AiResponse, AnalyzePayload, ChatPayload, ImagePayload, ImageResponse, ModelInfo};
use crate::storage::{self, StudioData};
use base64::Engine;
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatusResponse {
    pub configured: bool,
    pub gemini_configured: bool,
    pub provider: String,
}

#[derive(Debug, Serialize)]
pub struct KeyActionResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyTestResponse {
    pub ok: bool,
    pub model_count: usize,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsListResponse {
    pub models: Vec<ModelInfo>,
    pub live: bool,
}

#[derive(Debug, Serialize)]
pub struct BackupExportResponse {
    pub ok: bool,
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BackupImportResponse {
    pub ok: bool,
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<StudioData>,
}

fn app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Uygulama veri dizini alınamadı: {e}"))
}

#[tauri::command]
pub fn ai_status(app: AppHandle) -> AiStatusResponse {
    let configured = app_data_dir(&app)
        .ok()
        .and_then(|dir| dpapi::read_stored_key(&dir))
        .is_some();

    AiStatusResponse {
        configured,
        gemini_configured: configured,
        provider: "gemini".to_string(),
    }
}

#[tauri::command]
pub fn ai_save_key(app: AppHandle, key: String) -> KeyActionResponse {
    let dir = match app_data_dir(&app) {
        Ok(d) => d,
        Err(msg) => {
            return KeyActionResponse {
                ok: false,
                provider: None,
                message: Some(msg),
            };
        }
    };

    match dpapi::write_stored_key(&dir, &key) {
        Ok(()) => KeyActionResponse {
            ok: true,
            provider: Some("gemini".to_string()),
            message: None,
        },
        Err(msg) => KeyActionResponse {
            ok: false,
            provider: None,
            message: Some(msg),
        },
    }
}

#[tauri::command]
pub fn ai_delete_key(app: AppHandle) -> KeyActionResponse {
    if let Ok(dir) = app_data_dir(&app) {
        let _ = dpapi::delete_stored_key(&dir);
    }
    KeyActionResponse {
        ok: true,
        provider: None,
        message: None,
    }
}

#[tauri::command]
pub async fn ai_test_key(app: AppHandle, key: Option<String>) -> KeyTestResponse {
    let candidate = key
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .or_else(|| app_data_dir(&app).ok().and_then(|d| dpapi::read_stored_key(&d)));

    let Some(api_key) = candidate else {
        return KeyTestResponse {
            ok: false,
            model_count: 0,
            message: "Test edilecek API anahtarı bulunamadı.".to_string(),
        };
    };

    match gemini::test_api_key(&api_key).await {
        Ok(count) => KeyTestResponse {
            ok: true,
            model_count: count,
            message: format!("Bağlantı başarılı! {count} aktif Gemini sohbet modeline erişildi."),
        },
        Err(err) => KeyTestResponse {
            ok: false,
            model_count: 0,
            message: err,
        },
    }
}

#[tauri::command]
pub async fn ai_list_models(app: AppHandle) -> ModelsListResponse {
    let key = app_data_dir(&app)
        .ok()
        .and_then(|dir| dpapi::read_stored_key(&dir));

    if let Some(api_key) = key {
        if let Ok(models) = gemini::list_active_models(&api_key).await {
            return ModelsListResponse { models, live: true };
        }
    }

    ModelsListResponse {
        models: gemini::default_models(),
        live: false,
    }
}

#[tauri::command]
pub async fn ai_analyze(app: AppHandle, payload: AnalyzePayload) -> Result<AiResponse, String> {
    let dir = app_data_dir(&app)?;
    let api_key = dpapi::read_stored_key(&dir)
        .ok_or_else(|| "Önce Google Gemini API anahtarını ayarla.".to_string())?;
    gemini::request_analysis(&api_key, payload).await
}

#[tauri::command]
pub async fn ai_chat(app: AppHandle, payload: ChatPayload) -> Result<AiResponse, String> {
    let dir = app_data_dir(&app)?;
    let api_key = dpapi::read_stored_key(&dir)
        .ok_or_else(|| "Önce Google Gemini API anahtarını ayarla.".to_string())?;
    gemini::request_chat(&api_key, payload).await
}

#[tauri::command]
pub async fn ai_generate_image(
    app: AppHandle,
    payload: ImagePayload,
) -> Result<ImageResponse, String> {
    let api_key = app_data_dir(&app)
        .ok()
        .and_then(|dir| dpapi::read_stored_key(&dir));
    gemini::generate_image(api_key.as_deref(), payload).await
}

#[tauri::command]
pub async fn save_image_file(
    app: AppHandle,
    data_url: String,
    default_name: Option<String>,
) -> Result<BackupExportResponse, String> {
    let (header, b64) = data_url
        .split_once(',')
        .ok_or_else(|| "Geçersiz görsel verisi.".to_string())?;
    let ext = if header.contains("jpeg") || header.contains("jpg") {
        "jpg"
    } else if header.contains("webp") {
        "webp"
    } else {
        "png"
    };

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "Görsel base64 çözümlenemedi.".to_string())?;

    let today = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let filename = default_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("tyt-studio-gorsel-{today}.{ext}"));

    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Görseli Kaydet")
        .set_file_name(&filename)
        .add_filter("Görsel", &[ext, "png", "jpg", "webp"])
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let chosen = rx.await.map_err(|_| "Dosya penceresi kapatıldı.".to_string())?;
    let Some(file_path) = chosen else {
        return Ok(BackupExportResponse {
            ok: false,
            cancelled: true,
            path: None,
        });
    };

    let path = file_path
        .into_path()
        .map_err(|_| "Geçersiz dosya yolu seçildi.".to_string())?;
    fs::write(&path, bytes).map_err(|e| format!("Görsel kaydedilemedi: {e}"))?;

    Ok(BackupExportResponse {
        ok: true,
        cancelled: false,
        path: Some(path.to_string_lossy().to_string()),
    })
}

#[tauri::command]
pub fn storage_load(app: AppHandle) -> Result<StudioData, String> {
    let dir = app_data_dir(&app)?;
    storage::load_data(&dir)
}

#[tauri::command]
pub fn storage_save(app: AppHandle, data: StudioData) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    storage::save_data(&dir, &data)
}

#[tauri::command]
pub async fn backup_export(
    app: AppHandle,
    data: StudioData,
) -> Result<BackupExportResponse, String> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let default_name = format!("tyt-studio-yedek-{today}.json");

    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("TYT Studio Yedeğini Kaydet")
        .set_file_name(&default_name)
        .add_filter("JSON Yedek", &["json"])
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let chosen = rx.await.map_err(|_| "Dosya penceresi kapatıldı.".to_string())?;
    let Some(file_path) = chosen else {
        return Ok(BackupExportResponse {
            ok: false,
            cancelled: true,
            path: None,
        });
    };

    let path = file_path
        .into_path()
        .map_err(|_| "Geçersiz dosya yolu seçildi.".to_string())?;
    storage::export_backup_file(&path, &data)?;

    Ok(BackupExportResponse {
        ok: true,
        cancelled: false,
        path: Some(path.to_string_lossy().to_string()),
    })
}

#[tauri::command]
pub async fn backup_import(app: AppHandle) -> Result<BackupImportResponse, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("TYT Studio Yedeği Yükle")
        .add_filter("JSON Yedek", &["json"])
        .pick_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let chosen = rx.await.map_err(|_| "Dosya penceresi kapatıldı.".to_string())?;
    let Some(file_path) = chosen else {
        return Ok(BackupImportResponse {
            ok: false,
            cancelled: true,
            data: None,
        });
    };

    let path = file_path
        .into_path()
        .map_err(|_| "Geçersiz dosya yolu seçildi.".to_string())?;
    let data = storage::import_backup_file(&path)?;

    Ok(BackupImportResponse {
        ok: true,
        cancelled: false,
        data: Some(data),
    })
}
