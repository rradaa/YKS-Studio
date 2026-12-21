use crate::dpapi;
use crate::gemini::{
    self, AiResponse, AnalyzePayload, ChatPayload, EnhancePromptPayload, EnhancePromptResponse,
    ImageCooldownResponse, ImagePayload, ImageResponse, ModelInfo, TranslateResponse,
};
use crate::state::AppState;
use crate::storage::{self, GalleryItem, GalleryItemMeta, StudioData, StudioDataLoad};
use base64::Engine;
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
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
pub fn ai_status(app: AppHandle, state: State<'_, AppState>) -> AiStatusResponse {
    let configured = app_data_dir(&app)
        .ok()
        .and_then(|dir| state.get_api_key(&dir))
        .is_some();

    AiStatusResponse {
        configured,
        gemini_configured: configured,
        provider: "gemini".to_string(),
    }
}

#[tauri::command]
pub fn ai_save_key(app: AppHandle, state: State<'_, AppState>, key: String) -> KeyActionResponse {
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
        Ok(()) => {
            state.set_api_key(Some(key.trim().to_string()));
            KeyActionResponse {
                ok: true,
                provider: Some("gemini".to_string()),
                message: None,
            }
        }
        Err(msg) => KeyActionResponse {
            ok: false,
            provider: None,
            message: Some(msg),
        },
    }
}

#[tauri::command]
pub fn ai_delete_key(app: AppHandle, state: State<'_, AppState>) -> KeyActionResponse {
    if let Ok(dir) = app_data_dir(&app) {
        let _ = dpapi::delete_stored_key(&dir);
    }
    state.set_api_key(None);
    KeyActionResponse {
        ok: true,
        provider: None,
        message: None,
    }
}

#[tauri::command]
pub async fn ai_test_key(
    app: AppHandle,
    state: State<'_, AppState>,
    key: Option<String>,
) -> Result<KeyTestResponse, String> {
    let candidate = key
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .or_else(|| app_data_dir(&app).ok().and_then(|d| state.get_api_key(&d)));

    let Some(api_key) = candidate else {
        return Ok(KeyTestResponse {
            ok: false,
            model_count: 0,
            message: "Test edilecek API anahtarı bulunamadı.".to_string(),
        });
    };

    Ok(match gemini::test_api_key(&api_key).await {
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
    })
}

#[tauri::command]
pub async fn ai_list_models(
    app: AppHandle,
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<ModelsListResponse, String> {
    if !force.unwrap_or(false) {
        if let Some(cached) = state.get_cached_models() {
            return Ok(ModelsListResponse {
                models: cached,
                live: true,
            });
        }
    }

    let key = app_data_dir(&app)
        .ok()
        .and_then(|dir| state.get_api_key(&dir));

    if let Ok((models, live)) = gemini::list_active_models(key.as_deref()).await {
        if live {
            state.set_cached_models(models.clone());
        }
        return Ok(ModelsListResponse { models, live });
    }

    Ok(ModelsListResponse {
        models: gemini::default_models(),
        live: false,
    })
}

#[tauri::command]
pub async fn ai_analyze(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: AnalyzePayload,
) -> Result<AiResponse, String> {
    let dir = app_data_dir(&app)?;
    let api_key = state
        .get_api_key(&dir)
        .ok_or_else(|| "Önce Google Gemini API anahtarını ayarla.".to_string())?;
    gemini::request_analysis(&api_key, payload).await
}

#[tauri::command]
pub async fn ai_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: ChatPayload,
) -> Result<AiResponse, String> {
    let dir = app_data_dir(&app)?;
    let api_key = state
        .get_api_key(&dir)
        .ok_or_else(|| "Önce Google Gemini API anahtarını ayarla.".to_string())?;
    gemini::request_chat(&api_key, payload).await
}

#[tauri::command]
pub async fn ai_translate_prompt(text: String) -> Result<TranslateResponse, String> {
    gemini::translate_to_english(&text).await
}

#[tauri::command]
pub fn ai_image_cooldown() -> ImageCooldownResponse {
    gemini::image_cooldown_info()
}

#[tauri::command]
pub async fn ai_enhance_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: EnhancePromptPayload,
) -> Result<EnhancePromptResponse, String> {
    let api_key = app_data_dir(&app)
        .ok()
        .and_then(|dir| state.get_api_key(&dir));
    let text = payload.prompt.unwrap_or_default();
    let translate_to_en = payload.translate_to_en.unwrap_or(false);
    gemini::enhance_prompt(api_key.as_deref(), &text, translate_to_en).await
}

#[tauri::command]
pub async fn gallery_list(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<GalleryItem>, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().read().await;
    tokio::task::spawn_blocking(move || storage::gallery_list(&dir))
        .await
        .map_err(|e| format!("Galeri okuma görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn gallery_list_meta(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<GalleryItemMeta>, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().read().await;
    let items = tokio::task::spawn_blocking(move || storage::gallery_list_meta(&dir))
        .await
        .map_err(|e| format!("Galeri okuma görevi başarısız: {e}"))??;
    state.set_gallery_meta_cache(items.clone());
    Ok(items)
}

#[tauri::command]
pub async fn gallery_read(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().read().await;
    if let Some(meta) = state.get_gallery_meta_item(&id) {
        return tokio::task::spawn_blocking(move || storage::gallery_read_item(&dir, &meta))
            .await
            .map_err(|e| format!("Galeri okuma görevi başarısız: {e}"))?;
    }
    tokio::task::spawn_blocking(move || storage::gallery_read(&dir, &id))
        .await
        .map_err(|e| format!("Galeri okuma görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn gallery_save(
    app: AppHandle,
    state: State<'_, AppState>,
    data_url: String,
    prompt: String,
    original_prompt: Option<String>,
    model: String,
) -> Result<GalleryItemMeta, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().write().await;
    let saved = tokio::task::spawn_blocking(move || {
        storage::gallery_save(&dir, &data_url, &prompt, original_prompt.as_deref(), &model)
    })
    .await
    .map_err(|e| format!("Galeri kayıt görevi başarısız: {e}"))??;
    state.clear_gallery_meta_cache();
    Ok(saved)
}

#[tauri::command]
pub async fn gallery_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().write().await;
    let removed = tokio::task::spawn_blocking(move || storage::gallery_delete(&dir, &id))
        .await
        .map_err(|e| format!("Galeri silme görevi başarısız: {e}"))??;
    state.clear_gallery_meta_cache();
    Ok(removed)
}

#[tauri::command]
pub async fn gallery_clear(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().write().await;
    let count = tokio::task::spawn_blocking(move || storage::gallery_clear(&dir))
        .await
        .map_err(|e| format!("Galeri temizleme görevi başarısız: {e}"))??;
    state.clear_gallery_meta_cache();
    Ok(count)
}

#[tauri::command]
pub async fn ai_generate_image(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: ImagePayload,
) -> Result<ImageResponse, String> {
    let api_key = app_data_dir(&app)
        .ok()
        .and_then(|dir| state.get_api_key(&dir));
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

    let b64_owned = b64.trim().to_string();
    let bytes = tokio::task::spawn_blocking(move || {
        base64::engine::general_purpose::STANDARD
            .decode(b64_owned)
            .map_err(|_| "Görsel base64 çözümlenemedi.".to_string())
    })
    .await
    .map_err(|e| format!("Görsel işleme görevi başarısız: {e}"))??;

    let today = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let filename = default_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("yks-studio-gorsel-{today}.{ext}"));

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
    let write_path = path.clone();
    tokio::task::spawn_blocking(move || {
        fs::write(&write_path, bytes).map_err(|e| format!("Görsel kaydedilemedi: {e}"))
    })
    .await
    .map_err(|e| format!("Dosya yazma görevi başarısız: {e}"))??;

    Ok(BackupExportResponse {
        ok: true,
        cancelled: false,
        path: Some(path.to_string_lossy().to_string()),
    })
}

#[tauri::command]
pub async fn storage_load(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StudioDataLoad, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().read().await;
    tokio::task::spawn_blocking(move || storage::load_data_with_meta(&dir))
        .await
        .map_err(|e| format!("Veri okuma görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn storage_save(
    app: AppHandle,
    state: State<'_, AppState>,
    data: StudioData,
) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.storage_lock().write().await;
    tokio::task::spawn_blocking(move || storage::save_data(&dir, &data))
        .await
        .map_err(|e| format!("Veri kaydetme görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn backup_export(
    app: AppHandle,
    data: StudioData,
) -> Result<BackupExportResponse, String> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let default_name = format!("yks-studio-yedek-{today}.json");

    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("YKS Studio Yedeğini Kaydet")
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
    let write_path = path.clone();
    tokio::task::spawn_blocking(move || storage::export_backup_file(&write_path, &data))
        .await
        .map_err(|e| format!("Yedek dışa aktarma görevi başarısız: {e}"))??;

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
        .set_title("YKS Studio Yedeği Yükle")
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
    let data = tokio::task::spawn_blocking(move || storage::import_backup_file(&path))
        .await
        .map_err(|e| format!("Yedek içe aktarma görevi başarısız: {e}"))??;

    Ok(BackupImportResponse {
        ok: true,
        cancelled: false,
        data: Some(data),
    })
}
