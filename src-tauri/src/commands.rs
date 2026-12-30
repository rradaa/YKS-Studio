use crate::dpapi;
use crate::gemini::{
    self, AiResponse, AnalyzePayload, ChatPayload, EnhancePromptPayload, EnhancePromptResponse,
    ImageCooldownResponse, ImagePayload, ImageResponse, ModelInfo, TranslateResponse,
};
use crate::state::{AppState, OverlayState};
use crate::storage::{
    self, AppSettings, ChatHistoryStore, ChatSession, GalleryItem, GalleryItemMeta, StudioData,
    StudioDataLoad,
};
use base64::Engine;
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_dialog::DialogExt;

const ICON_CLASSIC: &[u8] = include_bytes!("../icons/variants/classic.png");
const ICON_EMERALD: &[u8] = include_bytes!("../icons/variants/emerald.png");
const ICON_AMBER: &[u8] = include_bytes!("../icons/variants/amber.png");
const ICON_CRIMSON: &[u8] = include_bytes!("../icons/variants/crimson.png");
const ICON_MONO_LIGHT: &[u8] = include_bytes!("../icons/variants/mono-light.png");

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
    let _topmost_guard = DialogTopmostGuard::enter(&app);

    app.dialog()
        .file()
        .set_title("Görseli Kaydet")
        .set_file_name(&filename)
        .add_filter("Görsel", &[ext, "png", "jpg", "webp"])
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let chosen = rx.await.map_err(|_| "Dosya penceresi kapatıldı.".to_string())?;
    drop(_topmost_guard);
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
    let _topmost_guard = DialogTopmostGuard::enter(&app);
    app.dialog()
        .file()
        .set_title("YKS Studio Yedeğini Kaydet")
        .set_file_name(&default_name)
        .add_filter("JSON Yedek", &["json"])
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let chosen = rx.await.map_err(|_| "Dosya penceresi kapatıldı.".to_string())?;
    drop(_topmost_guard);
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
    let _topmost_guard = DialogTopmostGuard::enter(&app);
    app.dialog()
        .file()
        .set_title("YKS Studio Yedeği Yükle")
        .add_filter("JSON Yedek", &["json"])
        .pick_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let chosen = rx.await.map_err(|_| "Dosya penceresi kapatıldı.".to_string())?;
    drop(_topmost_guard);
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

pub fn icon_bytes_for_variant(variant: &str) -> Result<&'static [u8], String> {
    match variant.trim() {
        "classic" => Ok(ICON_CLASSIC),
        "emerald" => Ok(ICON_EMERALD),
        "amber" => Ok(ICON_AMBER),
        "crimson" => Ok(ICON_CRIMSON),
        "mono-light" => Ok(ICON_MONO_LIGHT),
        other => Err(format!("Bilinmeyen uygulama simgesi varyantı: {other}")),
    }
}

pub fn apply_app_icon(app: &AppHandle, state: &AppState, variant: &str) -> Result<(), String> {
    let bytes = icon_bytes_for_variant(variant)?;
    let image = tauri::image::Image::from_bytes(bytes)
        .map_err(|e| format!("Simge görseli çözümlenemedi: {e}"))?;

    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.set_icon(image.clone());
    }
    if let Some(launcher_win) = app.get_webview_window("floating-launcher") {
        let _ = launcher_win.set_icon(image.clone());
    }
    if let Some(overlay_win) = app.get_webview_window("draw-overlay") {
        let _ = overlay_win.set_icon(image.clone());
    }
    if let Some(tray) = state.get_tray_icon() {
        let _ = tray.set_icon(Some(image));
    }
    Ok(())
}

#[tauri::command]
pub fn set_app_icon(
    app: AppHandle,
    state: State<'_, AppState>,
    variant: String,
) -> Result<(), String> {
    apply_app_icon(&app, &state, &variant)
}

#[tauri::command]
pub async fn settings_load(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.settings_lock().read().await;
    tokio::task::spawn_blocking(move || storage::settings_load(&dir))
        .await
        .map_err(|e| format!("Ayarlar okuma görevi başarısız: {e}"))
}

#[tauri::command]
pub async fn settings_save(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.settings_lock().write().await;
    tokio::task::spawn_blocking(move || storage::settings_save(&dir, &settings))
        .await
        .map_err(|e| format!("Ayarlar kaydetme görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn chat_history_load(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChatHistoryStore, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.chat_history_lock().read().await;
    tokio::task::spawn_blocking(move || storage::chat_history_load(&dir))
        .await
        .map_err(|e| format!("Sohbet geçmişi okuma görevi başarısız: {e}"))
}

#[tauri::command]
pub async fn chat_history_save_session(
    app: AppHandle,
    state: State<'_, AppState>,
    session: ChatSession,
    set_active: Option<bool>,
) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.chat_history_lock().write().await;
    let active = set_active.unwrap_or(true);
    tokio::task::spawn_blocking(move || storage::chat_history_save_session(&dir, session, active))
        .await
        .map_err(|e| format!("Sohbet oturumu kaydetme görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn chat_history_set_active(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.chat_history_lock().write().await;
    tokio::task::spawn_blocking(move || storage::chat_history_set_active(&dir, id))
        .await
        .map_err(|e| format!("Aktif sohbet güncelleme görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn chat_history_delete_session(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.chat_history_lock().write().await;
    tokio::task::spawn_blocking(move || storage::chat_history_delete_session(&dir, &id))
        .await
        .map_err(|e| format!("Sohbet silme görevi başarısız: {e}"))?
}

#[tauri::command]
pub async fn chat_history_clear(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    let _guard = state.chat_history_lock().write().await;
    tokio::task::spawn_blocking(move || storage::chat_history_clear(&dir))
        .await
        .map_err(|e| format!("Sohbet geçmişi temizleme görevi başarısız: {e}"))?
}

struct DialogTopmostGuard {
    app: AppHandle,
    restore_overlay: bool,
    restore_launcher: bool,
}

impl DialogTopmostGuard {
    fn enter(app: &AppHandle) -> Self {
        use std::sync::atomic::Ordering;

        TOP_MOST_PAUSED.store(true, Ordering::Release);

        let overlay_state = app.state::<AppState>().get_overlay_state();
        let overlay_visible = overlay_state.open
            || app
                .get_webview_window("draw-overlay")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
        let launcher_visible = LAUNCHER_EXPECTED_VISIBLE.load(Ordering::Acquire)
            || app
                .get_webview_window("floating-launcher")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);

        if overlay_visible {
            if let Some(overlay) = app.get_webview_window("draw-overlay") {
                let _ = overlay.set_always_on_top(false);
            }
        }
        if launcher_visible {
            if let Some(launcher) = app.get_webview_window("floating-launcher") {
                let _ = launcher.set_always_on_top(false);
            }
        }

        Self {
            app: app.clone(),
            restore_overlay: overlay_visible,
            restore_launcher: launcher_visible,
        }
    }
}

impl Drop for DialogTopmostGuard {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;

        TOP_MOST_PAUSED.store(false, Ordering::Release);
        let state = self.app.state::<AppState>();
        let overlay_state = state.get_overlay_state();

        if self.restore_overlay && overlay_state.open {
            if let Some(overlay) = self.app.get_webview_window("draw-overlay") {
                let _ = show_topmost_no_activate_with_focusable(
                    &overlay,
                    None,
                    overlay_state.focusable,
                );
            }
        }
        if self.restore_launcher && LAUNCHER_EXPECTED_VISIBLE.load(Ordering::Acquire) {
            if let Some(launcher) = self.app.get_webview_window("floating-launcher") {
                let _ = show_topmost_no_activate(&launcher, None);
            }
        }
    }
}

#[cfg(windows)]
const MINIMIZE_GUARD_SUBCLASS_ID: usize = 0x594B_5331;

#[cfg(windows)]
static HOOK_APP_HANDLE: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
#[cfg(windows)]
static WIN_EVENT_HOOKS_INSTALLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
unsafe extern "system" fn minimize_guard_subclass_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _id_subclass: usize,
    _ref_data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SC_MINIMIZE, WM_EXITSIZEMOVE, WM_SYSCOMMAND};

    if msg == WM_SYSCOMMAND && (wparam & 0xFFF0) == (SC_MINIMIZE as usize) {
        return 0;
    }
    if msg == WM_EXITSIZEMOVE {
        if let Some(app) = HOOK_APP_HANDLE.get() {
            let is_launcher = app
                .get_webview_window("floating-launcher")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0 as windows_sys::Win32::Foundation::HWND)
                == Some(hwnd);
            if is_launcher && !LAUNCHER_SNAPPING.load(std::sync::atomic::Ordering::Acquire) {
                let app_clone = app.clone();
                tauri::async_runtime::spawn(async move {
                    launcher_snap_nearest_edge_animated(app_clone);
                });
            }
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn install_minimize_guard_hwnd(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;

    unsafe {
        let _ = SetWindowSubclass(
            hwnd,
            Some(minimize_guard_subclass_proc),
            MINIMIZE_GUARD_SUBCLASS_ID,
            0,
        );
    }
}

#[cfg(windows)]
fn apply_window_styles_hwnd(hwnd: windows_sys::Win32::Foundation::HWND, no_activate: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_APPWINDOW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    };

    unsafe {
        let mut changed = false;

        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut next_ex = (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
        if no_activate {
            next_ex |= WS_EX_NOACTIVATE as isize;
        } else {
            next_ex &= !(WS_EX_NOACTIVATE as isize);
        }
        if next_ex != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
            changed = true;
        }

        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let next_style = style & !((WS_MINIMIZEBOX | WS_MAXIMIZEBOX) as isize);
        if next_style != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
            changed = true;
        }

        if changed {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
    install_minimize_guard_hwnd(hwnd);
}

#[cfg(windows)]
fn restore_hwnd_topmost(
    hwnd: windows_sys::Win32::Foundation::HWND,
    rect: Option<(i32, i32, i32, i32)>,
    no_activate: bool,
) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOWNOACTIVATE,
    };

    apply_window_styles_hwnd(hwnd, no_activate);

    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        if IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let (x, y, w, h, flags) = match rect {
            Some((x, y, w, h)) => (x, y, w.max(1), h.max(1), SWP_NOACTIVATE | SWP_SHOWWINDOW),
            None => (
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ),
        };
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags) != 0
    }
}

#[cfg(windows)]
fn apply_non_activating_ex_style(win: &WebviewWindow, no_activate: bool) {
    let app = win.app_handle().clone();
    let label = win.label().to_string();
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(w) = app.get_webview_window(&label) {
            if let Ok(hwnd_raw) = w.hwnd() {
                apply_window_styles_hwnd(hwnd_raw.0 as windows_sys::Win32::Foundation::HWND, no_activate);
            }
        }
    });
}

#[cfg(not(windows))]
fn apply_non_activating_ex_style(_win: &WebviewWindow, _no_activate: bool) {}

#[cfg(windows)]
fn show_topmost_no_activate_with_focusable(
    win: &WebviewWindow,
    rect: Option<(i32, i32, i32, i32)>,
    focusable: bool,
) -> Result<(), String> {
    let app = win.app_handle().clone();
    let label = win.label().to_string();
    // Run tao flag updates, Win32 style fixes, and single SetWindowPos on the
    // main UI thread so styles are enforced BEFORE show() (no focus steal) and
    // AFTER tao's flag calls (no WS_EX_TOOLWINDOW / WS_EX_TOPMOST race).
    app.clone()
        .run_on_main_thread(move || {
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.set_always_on_top(true);
                if let Ok(hwnd_raw) = w.hwnd() {
                    let hwnd = hwnd_raw.0 as windows_sys::Win32::Foundation::HWND;
                    apply_window_styles_hwnd(hwnd, !focusable);
                }
                // Ensure WebView2 updates ICoreWebView2Controller::put_IsVisible(TRUE).
                if !w.is_visible().unwrap_or(false) {
                    let _ = w.show();
                }
                if let Ok(hwnd_raw) = w.hwnd() {
                    let hwnd = hwnd_raw.0 as windows_sys::Win32::Foundation::HWND;
                    let _ = restore_hwnd_topmost(hwnd, rect, !focusable);
                }
            }
        })
        .map_err(|e| format!("Ana iş parçacığında pencere güncellenemedi: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn show_topmost_no_activate(
    win: &WebviewWindow,
    rect: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    show_topmost_no_activate_with_focusable(win, rect, false)
}

#[cfg(not(windows))]
fn show_topmost_no_activate_with_focusable(
    win: &WebviewWindow,
    rect: Option<(i32, i32, i32, i32)>,
    _focusable: bool,
) -> Result<(), String> {
    if let Some((x, y, w, h)) = rect {
        let _ = win.set_position(PhysicalPosition::new(x, y));
        let _ = win.set_size(PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
    }
    let _ = win.set_always_on_top(true);
    win.show()
        .map_err(|e| format!("Pencere gösterilemedi: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn show_topmost_no_activate(
    win: &WebviewWindow,
    rect: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    show_topmost_no_activate_with_focusable(win, rect, false)
}

#[cfg(windows)]
fn restore_expected_windows_ui_thread(app: &AppHandle) {
    use std::sync::atomic::Ordering;

    if TOP_MOST_PAUSED.load(Ordering::Acquire) {
        return;
    }

    let overlay_state = app.state::<AppState>().get_overlay_state();
    // Restore draw-overlay first, then floating-launcher so launcher always
    // remains strictly above draw-overlay.
    if overlay_state.open {
        if let Some(overlay) = app.get_webview_window("draw-overlay") {
            if let Ok(hwnd_raw) = overlay.hwnd() {
                let hwnd = hwnd_raw.0 as windows_sys::Win32::Foundation::HWND;
                let _ = restore_hwnd_topmost(hwnd, None, !overlay_state.focusable);
            }
        }
    }

    if LAUNCHER_EXPECTED_VISIBLE.load(Ordering::Acquire) {
        if let Some(launcher) = app.get_webview_window("floating-launcher") {
            if let Ok(hwnd_raw) = launcher.hwnd() {
                let hwnd = hwnd_raw.0 as windows_sys::Win32::Foundation::HWND;
                let _ = restore_hwnd_topmost(hwnd, None, true);
            }
        }
    }
}

#[cfg(windows)]
fn schedule_desktop_restore_burst(app: AppHandle) {
    // Defer via run_on_main_thread so we never call ShowWindow/SetWindowPos
    // re-entrantly inside the WINEVENT_OUTOFCONTEXT callback.
    let app_now = app.clone();
    let _ = app.run_on_main_thread(move || {
        restore_expected_windows_ui_thread(&app_now);
    });
    tauri::async_runtime::spawn(async move {
        for delay_ms in [60u64, 180u64] {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            let app_clone = app.clone();
            let _ = app.run_on_main_thread(move || {
                restore_expected_windows_ui_thread(&app_clone);
            });
        }
    });
}

#[cfg(windows)]
unsafe extern "system" fn win_event_proc(
    _hook: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    hwnd: windows_sys::Win32::Foundation::HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART,
    };

    if hwnd.is_null() || TOP_MOST_PAUSED.load(Ordering::Acquire) {
        return;
    }
    let Some(app) = HOOK_APP_HANDLE.get() else {
        return;
    };

    if event == EVENT_SYSTEM_FOREGROUND {
        let mut buf = [0u16; 64];
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&buf[..len as usize]);
            if class_name == "Progman" || class_name == "WorkerW" {
                schedule_desktop_restore_burst(app.clone());
            }
        }
    } else if event == EVENT_SYSTEM_MINIMIZESTART {
        let launcher_hwnd = app
            .get_webview_window("floating-launcher")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as windows_sys::Win32::Foundation::HWND);
        let overlay_hwnd = app
            .get_webview_window("draw-overlay")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as windows_sys::Win32::Foundation::HWND);

        let is_launcher = launcher_hwnd == Some(hwnd)
            && LAUNCHER_EXPECTED_VISIBLE.load(Ordering::Acquire);
        let is_overlay = overlay_hwnd == Some(hwnd)
            && app.state::<AppState>().get_overlay_state().open;

        if is_launcher || is_overlay {
            schedule_desktop_restore_burst(app.clone());
        }
    }
}

#[cfg(windows)]
pub fn install_win_d_guards(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::Accessibility::SetWinEventHook;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART, WINEVENT_OUTOFCONTEXT,
    };

    let _ = HOOK_APP_HANDLE.set(app.clone());
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(launcher) = app_clone.get_webview_window("floating-launcher") {
            if let Ok(hwnd_raw) = launcher.hwnd() {
                apply_window_styles_hwnd(
                    hwnd_raw.0 as windows_sys::Win32::Foundation::HWND,
                    true,
                );
            }
        }
        if let Some(overlay) = app_clone.get_webview_window("draw-overlay") {
            if let Ok(hwnd_raw) = overlay.hwnd() {
                let focusable = app_clone.state::<AppState>().get_overlay_state().focusable;
                apply_window_styles_hwnd(
                    hwnd_raw.0 as windows_sys::Win32::Foundation::HWND,
                    !focusable,
                );
            }
        }
        if WIN_EVENT_HOOKS_INSTALLED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            unsafe {
                let _ = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    std::ptr::null_mut(),
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                let _ = SetWinEventHook(
                    EVENT_SYSTEM_MINIMIZESTART,
                    EVENT_SYSTEM_MINIMIZESTART,
                    std::ptr::null_mut(),
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
            }
        }
    });
}

#[cfg(not(windows))]
pub fn install_win_d_guards(_app: &AppHandle) {}

#[cfg(windows)]
fn window_needs_topmost_restore(
    hwnd: windows_sys::Win32::Foundation::HWND,
    ignore_hwnd: windows_sys::Win32::Foundation::HWND,
) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::Graphics::Gdi::IntersectRect;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible,
        GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    };

    unsafe {
        if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
            return true;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex_style & (WS_EX_TOPMOST as isize)) == 0
            || (ex_style & (WS_EX_TOOLWINDOW as isize)) == 0
            || (ex_style & (WS_EX_APPWINDOW as isize)) != 0
        {
            return true;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if (style & ((WS_MINIMIZEBOX | WS_MAXIMIZEBOX) as isize)) != 0 {
            return true;
        }

        let mut target_rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut target_rect) == 0 {
            return false;
        }

        let mut prev = GetWindow(hwnd, GW_HWNDPREV);
        while !prev.is_null() {
            if prev == ignore_hwnd || IsWindowVisible(prev) == 0 {
                prev = GetWindow(prev, GW_HWNDPREV);
                continue;
            }
            let mut prev_rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(prev, &mut prev_rect) == 0
                || prev_rect.right <= prev_rect.left
                || prev_rect.bottom <= prev_rect.top
            {
                prev = GetWindow(prev, GW_HWNDPREV);
                continue;
            }
            let mut cloaked: u32 = 0;
            let hr = DwmGetWindowAttribute(
                prev,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
            if hr == 0 && cloaked != 0 {
                prev = GetWindow(prev, GW_HWNDPREV);
                continue;
            }
            let mut class_buf = [0u16; 32];
            let class_len = GetClassNameW(prev, class_buf.as_mut_ptr(), class_buf.len() as i32);
            if class_len > 0 {
                let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
                if class_name == "Shell_TrayWnd" || class_name == "Shell_SecondaryTrayWnd" {
                    prev = GetWindow(prev, GW_HWNDPREV);
                    continue;
                }
            }
            let mut inter = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if IntersectRect(&mut inter, &target_rect, &prev_rect) != 0 {
                return true;
            }
            prev = GetWindow(prev, GW_HWNDPREV);
        }
        false
    }
}

#[cfg(windows)]
pub fn ensure_launcher_topmost_if_covered(app: &AppHandle) {
    use std::sync::atomic::Ordering;

    if TOP_MOST_PAUSED.load(Ordering::Acquire) {
        return;
    }
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if TOP_MOST_PAUSED.load(Ordering::Acquire) {
            return;
        }
        let overlay_state = app_clone.state::<AppState>().get_overlay_state();
        let launcher_win = app_clone.get_webview_window("floating-launcher");
        let launcher_hwnd = launcher_win
            .as_ref()
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as windows_sys::Win32::Foundation::HWND)
            .unwrap_or(std::ptr::null_mut());
        let launcher_expected = LAUNCHER_EXPECTED_VISIBLE.load(Ordering::Acquire);

        let mut force_raise_launcher = false;
        if overlay_state.open {
            if let Some(overlay) = app_clone.get_webview_window("draw-overlay") {
                if let Ok(hwnd_raw) = overlay.hwnd() {
                    let overlay_hwnd = hwnd_raw.0 as windows_sys::Win32::Foundation::HWND;
                    if window_needs_topmost_restore(overlay_hwnd, launcher_hwnd) {
                        let _ =
                            restore_hwnd_topmost(overlay_hwnd, None, !overlay_state.focusable);
                        force_raise_launcher = true;
                    }
                }
            }
        }

        if launcher_expected && !launcher_hwnd.is_null() {
            if force_raise_launcher
                || window_needs_topmost_restore(launcher_hwnd, std::ptr::null_mut())
            {
                let _ = restore_hwnd_topmost(launcher_hwnd, None, true);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn ensure_launcher_topmost_if_covered(_app: &AppHandle) {}

pub fn reassert_launcher_topmost(app: &AppHandle) {
    reassert_launcher_topmost_with_show(app, false);
}

pub fn reassert_launcher_topmost_with_show(app: &AppHandle, force_show: bool) {
    use std::sync::atomic::Ordering;

    if let Some(launcher) = app.get_webview_window("floating-launcher") {
        let should_raise = if force_show {
            LAUNCHER_EXPECTED_VISIBLE.store(true, Ordering::Release);
            let _ = app.emit("launcher:visibility-changed", true);
            true
        } else {
            LAUNCHER_EXPECTED_VISIBLE.load(Ordering::Acquire)
                || launcher.is_visible().unwrap_or(false)
        };
        if should_raise {
            let _ = show_topmost_no_activate(&launcher, None);
        }
    }
}

fn resolve_target_monitor(app: &AppHandle) -> Option<Monitor> {
    if let Ok(cursor) = app.cursor_position() {
        if let Ok(Some(mon)) = app.monitor_from_point(cursor.x, cursor.y) {
            return Some(mon);
        }
    }
    if let Some(launcher) = app.get_webview_window("floating-launcher") {
        if let Ok(Some(mon)) = launcher.current_monitor() {
            return Some(mon);
        }
    }
    if let Some(main_win) = app.get_webview_window("main") {
        if let Ok(Some(mon)) = main_win.current_monitor() {
            return Some(mon);
        }
    }
    if let Ok(Some(mon)) = app.primary_monitor() {
        return Some(mon);
    }
    app.available_monitors()
        .ok()
        .and_then(|mut list| if list.is_empty() { None } else { Some(list.remove(0)) })
}

fn clamp_window_to_monitor_work_area_on(
    win: &WebviewWindow,
    explicit_monitor: Option<&Monitor>,
    target_width_px: i32,
    target_height_px: i32,
    preferred_pos: Option<(i32, i32)>,
) -> Result<(), String> {
    let resolved;
    let monitor = match explicit_monitor {
        Some(m) => Some(m),
        None => {
            resolved = win
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| win.app_handle().primary_monitor().ok().flatten());
            resolved.as_ref()
        }
    };

    if let Some(mon) = monitor {
        let work = mon.work_area();
        let min_x = work.position.x;
        let min_y = work.position.y;
        let work_w = (work.size.width as i32).max(40);
        let work_h = (work.size.height as i32).max(40);

        let w = target_width_px.clamp(40, work_w);
        let h = target_height_px.clamp(40, work_h);

        let (cur_x, cur_y) = preferred_pos.unwrap_or_else(|| {
            win.outer_position()
                .map(|p| (p.x, p.y))
                .unwrap_or((min_x, min_y))
        });

        let max_x = min_x + (work_w - w).max(0);
        let max_y = min_y + (work_h - h).max(0);
        let clamped_x = cur_x.clamp(min_x, max_x);
        let clamped_y = cur_y.clamp(min_y, max_y);

        // Move into clamped work-area origin BEFORE resizing so expanding near an edge
        // does not temporarily cross into an adjacent different-DPI monitor (WM_DPICHANGED).
        win.set_position(PhysicalPosition::new(clamped_x, clamped_y))
            .map_err(|e| format!("Pencere konumu ayarlanamadı: {e}"))?;
        win.set_size(PhysicalSize::new(w as u32, h as u32))
            .map_err(|e| format!("Pencere boyutu ayarlanamadı: {e}"))?;
    } else {
        win.set_size(PhysicalSize::new(
            target_width_px.max(40) as u32,
            target_height_px.max(40) as u32,
        ))
        .map_err(|e| format!("Pencere boyutu ayarlanamadı: {e}"))?;
    }

    Ok(())
}

fn clamp_window_to_monitor_work_area(
    win: &WebviewWindow,
    target_width_px: i32,
    target_height_px: i32,
    preferred_pos: Option<(i32, i32)>,
) -> Result<(), String> {
    clamp_window_to_monitor_work_area_on(
        win,
        None,
        target_width_px,
        target_height_px,
        preferred_pos,
    )
}

pub fn position_launcher_initial(app: &AppHandle, settings: &AppSettings) {
    let Some(launcher) = app.get_webview_window("floating-launcher") else {
        return;
    };

    let monitor = app
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| launcher.current_monitor().ok().flatten());

    if let Some(mon) = monitor {
        let scale = mon.scale_factor().max(1.0);
        let work = mon.work_area();
        let size = launcher
            .outer_size()
            .unwrap_or_else(|_| PhysicalSize::new((64.0 * scale).round() as u32, (64.0 * scale).round() as u32));
        let w = (size.width as i32).max(48);
        let h = (size.height as i32).max(48);

        let preferred = match (settings.launcher_x, settings.launcher_y) {
            (Some(x), Some(y)) => Some((x.round() as i32, y.round() as i32)),
            _ => {
                // Start snapped flush against the right edge of the work area
                let default_x = work.position.x + (work.size.width as i32) - w;
                let default_y = work.position.y + ((work.size.height as i32 - h) / 2);
                Some((default_x, default_y))
            }
        };

        let _ = clamp_window_to_monitor_work_area(&launcher, w, h, preferred);
        if let Ok(final_pos) = launcher.outer_position() {
            if let Ok(mut guard) = COLLAPSED_POS.lock() {
                *guard = Some((final_pos.x, final_pos.y));
            }
            let center_x = final_pos.x + w / 2;
            let work_mid_x = work.position.x + (work.size.width as i32) / 2;
            let side = if center_x <= work_mid_x { "left" } else { "right" };
            let _ = app.emit("launcher:docked-side", side);
        }
    }

    LAUNCHER_EXPECTED_VISIBLE.store(settings.launcher_visible, std::sync::atomic::Ordering::Release);
    if settings.launcher_visible {
        let _ = show_topmost_no_activate(&launcher, None);
    } else {
        apply_non_activating_ex_style(&launcher, true);
        let _ = launcher.hide();
    }
}

pub fn overlay_open_impl(app: &AppHandle, state: &AppState) -> Result<OverlayState, String> {
    let target_monitor = resolve_target_monitor(app);
    // Keep overlay 1 physical pixel shorter than full monitor height so Windows DWM/Shell
    // does not classify it as a competing borderless fullscreen window over YouTube/video.
    let overlay_rect = target_monitor.as_ref().map(|mon| {
        let pos = mon.position();
        let size = mon.size();
        let w = (size.width as i32).max(1);
        let h = (size.height.saturating_sub(1) as i32).max(1);
        (pos.x, pos.y, w, h)
    });

    let win = if let Some(existing) = app.get_webview_window("draw-overlay") {
        existing
    } else {
        let mut builder = WebviewWindowBuilder::new(
            app,
            "draw-overlay",
            WebviewUrl::App("draw-overlay.html".into()),
        )
        .title("YKS Studio Ekran Çizimi")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .visible(false);

        #[cfg(windows)]
        {
            builder = builder.no_redirection_bitmap(true);
        }

        if let Some(ref mon) = target_monitor {
            let scale = mon.scale_factor().max(1.0);
            let pos = mon.position();
            let size = mon.size();
            let safe_h = size.height.saturating_sub(1).max(1);
            builder = builder
                .position(pos.x as f64 / scale, pos.y as f64 / scale)
                .inner_size(size.width as f64 / scale, safe_h as f64 / scale);
        }

        builder
            .build()
            .map_err(|e| format!("Ekran çizim katmanı oluşturulamadı: {e}"))?
    };

    let _ = win.set_focusable(false);
    let _ = win.set_ignore_cursor_events(false);
    show_topmost_no_activate(&win, overlay_rect)
        .map_err(|e| format!("Ekran çizim katmanı gösterilemedi: {e}"))?;

    reassert_launcher_topmost_with_show(app, true);

    let next = state.update_overlay_state(|s| {
        s.open = true;
        s.passthrough = false;
        s.focusable = false;
    });
    let _ = app.emit("overlay:state", &next);
    Ok(next)
}

pub fn overlay_close_impl(app: &AppHandle, state: &AppState) -> Result<OverlayState, String> {
    if let Some(win) = app.get_webview_window("draw-overlay") {
        let _ = win.set_ignore_cursor_events(false);
        let _ = win.set_focusable(false);
        apply_non_activating_ex_style(&win, true);
        win.hide()
            .map_err(|e| format!("Ekran çizim katmanı gizlenemedi: {e}"))?;
    }

    let next = state.update_overlay_state(|s| {
        s.open = false;
        s.passthrough = false;
        s.focusable = false;
    });
    let _ = app.emit("overlay:state", &next);
    Ok(next)
}

pub fn overlay_toggle_impl(app: &AppHandle, state: &AppState) -> Result<bool, String> {
    let currently_open = state.get_overlay_state().open;

    if currently_open {
        overlay_close_impl(app, state)?;
        Ok(false)
    } else {
        overlay_open_impl(app, state)?;
        Ok(true)
    }
}

#[tauri::command]
pub async fn overlay_open(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    overlay_open_impl(&app, &state)?;
    Ok(())
}

#[tauri::command]
pub async fn overlay_close(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    overlay_close_impl(&app, &state)?;
    Ok(())
}

#[tauri::command]
pub async fn overlay_toggle(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    overlay_toggle_impl(&app, &state)
}

#[tauri::command]
pub async fn overlay_set_passthrough(
    app: AppHandle,
    state: State<'_, AppState>,
    passthrough: bool,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("draw-overlay") {
        win.set_ignore_cursor_events(passthrough)
            .map_err(|e| format!("Geçiş modu ayarlanamadı: {e}"))?;
        if passthrough {
            let _ = win.set_focusable(false);
        }
        // tao's set_ignore_cursor_events overwrites GWL_EXSTYLE and strips WS_EX_TOOLWINDOW.
        let keep_no_activate = passthrough || !state.get_overlay_state().focusable;
        apply_non_activating_ex_style(&win, keep_no_activate);
    }
    reassert_launcher_topmost(&app);

    let next = state.update_overlay_state(|s| {
        s.passthrough = passthrough;
        if passthrough {
            s.focusable = false;
        }
    });
    let _ = app.emit("overlay:state", &next);
    Ok(())
}

#[tauri::command]
pub async fn overlay_set_focusable(
    app: AppHandle,
    state: State<'_, AppState>,
    focusable: bool,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("draw-overlay") {
        win.set_focusable(focusable)
            .map_err(|e| format!("Odaklanma modu ayarlanamadı: {e}"))?;
        if focusable {
            let _ = win.set_focus();
        }
        // Re-apply Win32 styles strictly after tao's set_focusable/set_focus calls.
        apply_non_activating_ex_style(&win, !focusable);
    }
    reassert_launcher_topmost(&app);

    let next = state.update_overlay_state(|s| {
        s.focusable = focusable;
    });
    let _ = app.emit("overlay:state", &next);
    Ok(())
}

#[tauri::command]
pub fn overlay_get_state(state: State<'_, AppState>) -> OverlayState {
    state.get_overlay_state()
}

pub fn launcher_set_visible_impl(app: &AppHandle, visible: bool) -> Result<(), String> {
    let Some(launcher) = app.get_webview_window("floating-launcher") else {
        return Err("Yüzen başlatıcı penceresi bulunamadı.".to_string());
    };

    LAUNCHER_EXPECTED_VISIBLE.store(visible, std::sync::atomic::Ordering::Release);
    if visible {
        if let Ok(size) = launcher.outer_size() {
            let _ = clamp_window_to_monitor_work_area(
                &launcher,
                size.width as i32,
                size.height as i32,
                None,
            );
        }
        show_topmost_no_activate(&launcher, None)
            .map_err(|e| format!("Yüzen başlatıcı gösterilemedi: {e}"))?;
    } else {
        launcher
            .hide()
            .map_err(|e| format!("Yüzen başlatıcı gizlenemedi: {e}"))?;
    }
    let _ = app.emit("launcher:visibility-changed", visible);
    Ok(())
}

#[tauri::command]
pub fn launcher_set_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    launcher_set_visible_impl(&app, visible)
}

static COLLAPSED_POS: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);
static EXPANDED_POS: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);
pub static LAUNCHER_EXPECTED_VISIBLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub static LAUNCHER_SNAPPING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub static TOP_MOST_PAUSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn current_launcher_monitor(app: &AppHandle, launcher: &WebviewWindow) -> Option<Monitor> {
    launcher
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
}

#[tauri::command]
pub fn launcher_set_expanded(
    app: AppHandle,
    state: State<'_, AppState>,
    expanded: bool,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let Some(launcher) = app.get_webview_window("floating-launcher") else {
        return Err("Yüzen başlatıcı penceresi bulunamadı.".to_string());
    };

    let target_monitor = current_launcher_monitor(&app, &launcher);
    let scale = target_monitor
        .as_ref()
        .map(|m| m.scale_factor().max(1.0))
        .unwrap_or_else(|| launcher.scale_factor().unwrap_or(1.0).max(1.0));

    let safe_w = if width.is_finite() { width.clamp(40.0, 1200.0) } else { 56.0 };
    let safe_h = if height.is_finite() { height.clamp(40.0, 900.0) } else { 228.0 };
    let target_w_px = (safe_w * scale).round() as i32;
    let target_h_px = (safe_h * scale).round() as i32;

    let cur_pos = launcher.outer_position().ok().map(|p| (p.x, p.y));
    let was_expanded = state.get_overlay_state().launcher_expanded;

    // Save the outgoing mode's independent position
    if expanded && !was_expanded {
        if let Some(mut pos) = cur_pos {
            // Normalize docked position if the quick size popover was open during expand
            if let (Some(mon), Ok(sz)) = (target_monitor.as_ref(), launcher.outer_size()) {
                let popover_threshold = (64.0 * scale).round() as i32;
                if (sz.width as i32) > popover_threshold {
                    let work = mon.work_area();
                    let min_x = work.position.x;
                    let work_w = (work.size.width as i32).max(40);
                    let collapsed_w = (56.0 * scale).round() as i32;
                    let center_x = pos.0 + (sz.width as i32) / 2;
                    let work_mid_x = min_x + work_w / 2;
                    pos.0 = if center_x <= work_mid_x {
                        min_x
                    } else {
                        min_x + (work_w - collapsed_w).max(0)
                    };
                }
            }
            if let Ok(mut guard) = COLLAPSED_POS.lock() {
                *guard = Some(pos);
            }
        }
    } else if !expanded && was_expanded {
        if let Some(pos) = cur_pos {
            if let Ok(mut guard) = EXPANDED_POS.lock() {
                *guard = Some(pos);
            }
        }
    }

    // Resolve the incoming mode's independent position
    let preferred_pos = if expanded {
        let saved = EXPANDED_POS.lock().ok().and_then(|g| *g).filter(|&(px, py)| {
            target_monitor.as_ref().map_or(true, |mon| {
                let work = mon.work_area();
                px >= work.position.x
                    && px < work.position.x + work.size.width as i32
                    && py >= work.position.y
                    && py < work.position.y + work.size.height as i32
            })
        });
        saved.or_else(|| {
            target_monitor.as_ref().map(|mon| {
                let work = mon.work_area();
                let x = work.position.x + ((work.size.width as i32 - target_w_px) / 2);
                let y = work.position.y + (28.0 * scale).round() as i32;
                (x, y)
            })
        })
    } else {
        COLLAPSED_POS.lock().ok().and_then(|g| *g).or_else(|| {
            target_monitor.as_ref().map(|mon| {
                let work = mon.work_area();
                let x = work.position.x + (work.size.width as i32) - target_w_px;
                let y = work.position.y + ((work.size.height as i32 - target_h_px) / 2);
                (x, y)
            })
        })
    };

    LAUNCHER_SNAPPING.store(true, std::sync::atomic::Ordering::Release);
    let res = clamp_window_to_monitor_work_area_on(
        &launcher,
        target_monitor.as_ref(),
        target_w_px,
        target_h_px,
        preferred_pos,
    );
    apply_non_activating_ex_style(&launcher, true);
    if launcher.is_visible().unwrap_or(false) {
        let _ = show_topmost_no_activate(&launcher, None);
    }

    let next = state.update_overlay_state(|s| {
        s.launcher_expanded = expanded;
    });
    let _ = app.emit("overlay:state", &next);

    // Release snap guard slightly after programmatic move settles
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(90)).await;
        LAUNCHER_SNAPPING.store(false, std::sync::atomic::Ordering::Release);
    });
    res
}

#[tauri::command]
pub fn launcher_set_popover(
    app: AppHandle,
    docked_side: String,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let Some(launcher) = app.get_webview_window("floating-launcher") else {
        return Err("Yüzen başlatıcı penceresi bulunamadı.".to_string());
    };
    let target_monitor = current_launcher_monitor(&app, &launcher);
    let scale = target_monitor
        .as_ref()
        .map(|m| m.scale_factor().max(1.0))
        .unwrap_or_else(|| launcher.scale_factor().unwrap_or(1.0).max(1.0));

    let cur_pos = launcher.outer_position().ok().map(|p| (p.x, p.y));
    let cur_size = launcher.outer_size().ok();
    let new_w = (width.clamp(48.0, 260.0) * scale).round() as i32;
    let new_h = (height.clamp(80.0, 400.0) * scale).round() as i32;

    let preferred = match (cur_pos, cur_size) {
        (Some((x, y)), Some(sz)) => {
            if docked_side == "right" {
                let right_edge = x + sz.width as i32;
                Some((right_edge - new_w, y))
            } else {
                Some((x, y))
            }
        }
        _ => None,
    };

    LAUNCHER_SNAPPING.store(true, std::sync::atomic::Ordering::Release);
    let res = clamp_window_to_monitor_work_area_on(
        &launcher,
        target_monitor.as_ref(),
        new_w,
        new_h,
        preferred,
    );
    apply_non_activating_ex_style(&launcher, true);
    if launcher.is_visible().unwrap_or(false) {
        let _ = show_topmost_no_activate(&launcher, None);
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        LAUNCHER_SNAPPING.store(false, std::sync::atomic::Ordering::Release);
    });
    res
}

pub fn launcher_snap_nearest_edge_animated(app: AppHandle) {
    let Some(launcher) = app.get_webview_window("floating-launcher") else {
        return;
    };
    let state = app.state::<AppState>();
    let is_expanded = state.get_overlay_state().launcher_expanded;

    let Some(mon) = current_launcher_monitor(&app, &launcher) else {
        return;
    };
    let Ok(cur_pos) = launcher.outer_position() else {
        return;
    };
    let Ok(size) = launcher.outer_size() else {
        return;
    };

    let work = mon.work_area();
    let min_x = work.position.x;
    let min_y = work.position.y;
    let work_w = (work.size.width as i32).max(40);
    let work_h = (work.size.height as i32).max(40);
    let w = (size.width as i32).clamp(40, work_w);
    let h = (size.height as i32).clamp(40, work_h);
    let max_x = min_x + (work_w - w).max(0);
    let max_y = min_y + (work_h - h).max(0);

    // Expanded dock stays wherever user drops it (clamped inside screen)
    if is_expanded {
        let clamped_x = cur_pos.x.clamp(min_x, max_x);
        let clamped_y = cur_pos.y.clamp(min_y, max_y);
        if clamped_x != cur_pos.x || clamped_y != cur_pos.y {
            let _ = launcher.set_position(PhysicalPosition::new(clamped_x, clamped_y));
        }
        if let Ok(mut guard) = EXPANDED_POS.lock() {
            *guard = Some((clamped_x, clamped_y));
        }
        return;
    }

    // Collapsed rail ALWAYS animates to the nearest left or right edge
    let center_x = cur_pos.x + w / 2;
    let work_mid_x = min_x + work_w / 2;
    let target_x = if center_x <= work_mid_x { min_x } else { max_x };
    let target_y = cur_pos.y.clamp(min_y, max_y);
    let side = if center_x <= work_mid_x { "left" } else { "right" };
    let _ = app.emit("launcher:docked-side", side);

    if let Ok(mut guard) = COLLAPSED_POS.lock() {
        *guard = Some((target_x, target_y));
    }

    // Persist collapsed launcher position to settings.json
    if let Ok(dir) = app_data_dir(&app) {
        let app_clone = app.clone();
        let save_x = target_x as f64;
        let save_y = target_y as f64;
        tauri::async_runtime::spawn(async move {
            let st = app_clone.state::<AppState>();
            let _guard = st.settings_lock().write().await;
            let _ = tokio::task::spawn_blocking(move || {
                let mut s = storage::settings_load(&dir);
                s.launcher_x = Some(save_x);
                s.launcher_y = Some(save_y);
                let _ = storage::settings_save(&dir, &s);
            })
            .await;
        });
    }

    if cur_pos.x == target_x && cur_pos.y == target_y {
        return;
    }

    let start_x = cur_pos.x as f64;
    let start_y = cur_pos.y as f64;
    let dx = target_x as f64 - start_x;
    let dy = target_y as f64 - start_y;

    LAUNCHER_SNAPPING.store(true, std::sync::atomic::Ordering::Release);
    tauri::async_runtime::spawn(async move {
        let steps = 12;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            // Cubic ease-out
            let eased = 1.0 - (1.0 - t).powi(3);
            let nx = (start_x + dx * eased).round() as i32;
            let ny = (start_y + dy * eased).round() as i32;
            let _ = launcher.set_position(PhysicalPosition::new(nx, ny));
            tokio::time::sleep(std::time::Duration::from_millis(16)).await;
        }
        apply_non_activating_ex_style(&launcher, true);
        if launcher.is_visible().unwrap_or(false) {
            let _ = show_topmost_no_activate(&launcher, None);
        }
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        LAUNCHER_SNAPPING.store(false, std::sync::atomic::Ordering::Release);
    });
}

#[tauri::command]
pub fn launcher_clamp_bounds(app: AppHandle) -> Result<(), String> {
    launcher_snap_nearest_edge_animated(app);
    Ok(())
}

#[tauri::command]
pub async fn launcher_reset_position(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let Some(launcher) = app.get_webview_window("floating-launcher") else {
        return Err("Yüzen başlatıcı penceresi bulunamadı.".to_string());
    };

    let monitor = launcher
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());

    if let Ok(mut guard) = COLLAPSED_POS.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = EXPANDED_POS.lock() {
        *guard = None;
    }

    let is_expanded = state.get_overlay_state().launcher_expanded;

    if let Some(mon) = monitor {
        let scale = mon.scale_factor().max(1.0);
        let work = mon.work_area();
        let (w, h) = if is_expanded {
            let size = launcher.outer_size().unwrap_or_else(|_| {
                PhysicalSize::new(
                    (790.0 * scale).round() as u32,
                    (102.0 * scale).round() as u32,
                )
            });
            ((size.width as i32).max(48), (size.height as i32).max(48))
        } else {
            (
                (56.0 * scale).round() as i32,
                (228.0 * scale).round() as i32,
            )
        };
        let default_x = work.position.x + (work.size.width as i32) - w;
        let default_y = work.position.y + ((work.size.height as i32 - h) / 2);

        LAUNCHER_SNAPPING.store(true, std::sync::atomic::Ordering::Release);
        clamp_window_to_monitor_work_area_on(
            &launcher,
            Some(&mon),
            w,
            h,
            Some((default_x, default_y)),
        )?;
        if !is_expanded {
            if let Ok(mut guard) = COLLAPSED_POS.lock() {
                *guard = Some((default_x, default_y));
            }
        }
        let _ = app.emit("launcher:docked-side", "right");
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(90)).await;
            LAUNCHER_SNAPPING.store(false, std::sync::atomic::Ordering::Release);
        });
    }
    apply_non_activating_ex_style(&launcher, true);
    if launcher.is_visible().unwrap_or(false) {
        let _ = show_topmost_no_activate(&launcher, None);
    }

    if let Ok(dir) = app_data_dir(&app) {
        let _guard = state.settings_lock().write().await;
        let _ = tokio::task::spawn_blocking(move || {
            let mut s = storage::settings_load(&dir);
            s.launcher_x = None;
            s.launcher_y = None;
            let _ = storage::settings_save(&dir, &s);
        })
        .await;
    }

    Ok(())
}

#[tauri::command]
pub async fn pdf_gemini(
    app: AppHandle,
    state: State<'_, AppState>,
    prompt: String,
    image: Option<String>,
    mime: Option<String>,
    model: Option<String>,
) -> Result<String, String> {
    let key = state
        .get_api_key(&app_data_dir(&app)?)
        .ok_or("Önce Gemini API anahtarını ayarla.")?;
    gemini::pdf_request(&key, prompt, image, mime, model).await
}

#[tauri::command]
pub async fn pdf_export(
    app: AppHandle,
    name: String,
    data: String,
    token: Option<String>,
    text: bool,
) -> Result<Option<String>, String> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static TARGETS: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Default::default);
    let ext = if text { "txt" } else { "pdf" };
    let previous = token
        .as_ref()
        .and_then(|k| TARGETS.lock().ok()?.get(k).cloned());
    let path = if let Some(path) = previous {
        path
    } else {
        let filename = std::path::Path::new(&name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Belge");
        let Some(chosen) = app
            .dialog()
            .file()
            .add_filter(ext, &[ext])
            .set_file_name(filename)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        chosen.into_path().map_err(|_| "Geçersiz dosya yolu.")?
    };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        return Err(format!(".{ext} uzantısı gerekli."));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "Dosya okunamadı.")?;
    if !text && !bytes.starts_with(b"%PDF-") {
        return Err("Geçersiz PDF.".into());
    }
    let tmp = path.with_file_name(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let result = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, &path));
    if let Err(e) = result {
        let _ = fs::remove_file(tmp);
        return Err(e.to_string());
    }
    let id = token.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if !text {
        TARGETS
            .lock()
            .map_err(|_| "Kayıt yolu saklanamadı.")?
            .insert(id.clone(), path);
    }
    Ok(Some(id))
}
