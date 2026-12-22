use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const DATA_FILE_NAME: &str = "data.json";
const SETTINGS_FILE_NAME: &str = "settings.json";
const CHAT_HISTORY_FILE_NAME: &str = "chat_history.json";
const CHAT_HISTORY_MAX_SESSIONS: usize = 200;
const GALLERY_DIR_NAME: &str = "gallery";
const GALLERY_INDEX_NAME: &str = "index.json";
const GALLERY_MAX_ITEMS: usize = 100;

fn default_theme() -> String {
    "obsidian".to_string()
}

fn default_icon_variant() -> String {
    "classic".to_string()
}

fn default_greeting_style() -> String {
    "dinamik".to_string()
}

fn default_true() -> bool {
    true
}

fn default_message_kind() -> String {
    "text".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_icon_variant")]
    pub icon_variant: String,
    #[serde(default = "default_greeting_style")]
    pub greeting_style: String,
    #[serde(default = "default_true")]
    pub dynamic_greeting: bool,
    #[serde(default = "default_true")]
    pub launcher_visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_y: Option<f64>,
    #[serde(default = "default_true")]
    pub save_chat_history: bool,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            icon_variant: default_icon_variant(),
            greeting_style: default_greeting_style(),
            dynamic_greeting: true,
            launcher_visible: true,
            launcher_x: None,
            launcher_y: None,
            save_chat_history: true,
            extra: serde_json::Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default = "default_message_kind")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gallery_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translated_prompt: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChatSession {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChatHistoryStore {
    #[serde(default)]
    pub active_session_id: Option<String>,
    #[serde(default)]
    pub sessions: Vec<ChatSession>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryItemMeta {
    pub id: String,
    pub filename: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_prompt: Option<String>,
    pub model: String,
    pub created_at: String,
    pub mime: String,
    pub size_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryItem {
    #[serde(flatten)]
    pub meta: GalleryItemMeta,
    pub data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StudioData {
    #[serde(default)]
    pub exams: Vec<Value>,
    #[serde(default)]
    pub branches: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mistakes_meta: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StudioDataLoad {
    pub exists: bool,
    #[serde(default)]
    pub exams: Vec<Value>,
    #[serde(default)]
    pub branches: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mistakes_meta: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub app: String,
    pub version: u32,
    pub exported_at: String,
    pub exams: Vec<Value>,
    pub branches: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mistakes_meta: Option<Value>,
}

pub fn data_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(DATA_FILE_NAME)
}

#[cfg(windows)]
fn atomic_replace(tmp: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let tmp_wide: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
    let target_wide: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    let ok = unsafe {
        MoveFileExW(
            tmp_wide.as_ptr(),
            target_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        let _ = fs::remove_file(tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(not(windows))]
fn atomic_replace(tmp: &Path, target: &Path) -> std::io::Result<()> {
    fs::rename(tmp, target)
}

pub fn load_data_with_meta(app_data_dir: &Path) -> Result<StudioDataLoad, String> {
    let path = data_file_path(app_data_dir);
    if !path.exists() {
        return Ok(StudioDataLoad {
            exists: false,
            ..Default::default()
        });
    }

    let file = File::open(&path).map_err(|e| format!("Veri dosyası okunamadı: {e}"))?;
    let mut reader = BufReader::new(file);
    let mut raw = String::new();
    reader
        .read_to_string(&mut raw)
        .map_err(|e| format!("Veri dosyası okunamadı: {e}"))?;
    if raw.trim().is_empty() {
        return Ok(StudioDataLoad {
            exists: true,
            ..Default::default()
        });
    }

    let data: StudioData = serde_json::from_str(&raw)
        .map_err(|e| format!("Veri dosyası ayrıştırılamadı: {e}"))?;
    Ok(StudioDataLoad {
        exists: true,
        exams: data.exams,
        branches: data.branches,
        mistakes_meta: data.mistakes_meta,
    })
}

#[cfg(test)]
pub fn load_data(app_data_dir: &Path) -> Result<StudioData, String> {
    let loaded = load_data_with_meta(app_data_dir)?;
    Ok(StudioData {
        exams: loaded.exams,
        branches: loaded.branches,
        mistakes_meta: loaded.mistakes_meta,
    })
}

pub fn save_data(app_data_dir: &Path, data: &StudioData) -> Result<(), String> {
    fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Uygulama veri klasörü oluşturulamadı: {e}"))?;

    let target = data_file_path(app_data_dir);
    let tmp = app_data_dir.join(format!("data.{}.tmp", Uuid::new_v4()));

    let write_res = (|| -> Result<(), String> {
        let file =
            File::create(&tmp).map_err(|e| format!("Geçici veri dosyası oluşturulamadı: {e}"))?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer(&mut writer, data)
            .map_err(|e| format!("Veri JSON formatına dönüştürülemedi: {e}"))?;
        writer
            .flush()
            .map_err(|e| format!("Geçici veri dosyası yazılamadı: {e}"))?;
        let inner = writer
            .into_inner()
            .map_err(|e| format!("Geçici veri dosyası kapatılamadı: {e}"))?;
        let _ = inner.sync_all();
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }

    atomic_replace(&tmp, &target).map_err(|e| format!("Veri dosyası güncellenemedi: {e}"))?;

    Ok(())
}

pub fn export_backup_file(path: &Path, data: &StudioData) -> Result<(), String> {
    let backup = BackupFile {
        app: "YKS Studio".to_string(),
        version: 4,
        exported_at: Utc::now().to_rfc3339(),
        exams: data.exams.clone(),
        branches: data.branches.clone(),
        mistakes_meta: data.mistakes_meta.clone(),
    };

    let file = File::create(path).map_err(|e| format!("Yedek dosyası oluşturulamadı: {e}"))?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, &backup)
        .map_err(|e| format!("Yedek JSON oluşturulamadı: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("Yedek dosyası yazılamadı: {e}"))
}

fn validate_record(item: &Value) -> bool {
    let obj = match item.as_object() {
        Some(o) => o,
        None => return false,
    };
    let has_name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let has_date = obj
        .get("date")
        .and_then(Value::as_str)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    has_name && has_date
}

pub fn import_backup_file(path: &Path) -> Result<StudioData, String> {
    let file = File::open(path).map_err(|e| format!("Yedek dosyası okunamadı: {e}"))?;
    let reader = BufReader::new(file);
    let parsed: Value = serde_json::from_reader(reader)
        .map_err(|_| "Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string())?;

    let (exams, branches, mistakes_meta) = if let Some(arr) = parsed.as_array() {
        (arr.clone(), Vec::new(), None)
    } else if let Some(obj) = parsed.as_object() {
        let exam_arr = obj
            .get("exams")
            .and_then(Value::as_array)
            .ok_or_else(|| "Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string())?
            .clone();
        let branch_arr = obj
            .get("branches")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let meta = obj.get("mistakesMeta").cloned();
        (exam_arr, branch_arr, meta)
    } else {
        return Err("Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string());
    };

    if !exams.iter().all(validate_record) || !branches.iter().all(validate_record) {
        return Err("Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string());
    }

    Ok(StudioData {
        exams,
        branches,
        mistakes_meta,
    })
}

pub fn gallery_dir_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(GALLERY_DIR_NAME)
}

fn gallery_index_path(app_data_dir: &Path) -> PathBuf {
    gallery_dir_path(app_data_dir).join(GALLERY_INDEX_NAME)
}

fn read_gallery_index(app_data_dir: &Path) -> Vec<GalleryItemMeta> {
    let path = gallery_index_path(app_data_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<GalleryItemMeta>>(&raw).unwrap_or_default()
}

fn write_gallery_index(app_data_dir: &Path, items: &[GalleryItemMeta]) -> Result<(), String> {
    let dir = gallery_dir_path(app_data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Galeri klasörü oluşturulamadı: {e}"))?;
    let target = gallery_index_path(app_data_dir);
    let tmp = dir.join(format!("{GALLERY_INDEX_NAME}.{}.tmp", Uuid::new_v4()));
    let json = serde_json::to_string_pretty(items)
        .map_err(|e| format!("Galeri dizini serileştirilemedi: {e}"))?;
    fs::write(&tmp, json).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Galeri dizini yazılamadı: {e}")
    })?;
    atomic_replace(&tmp, &target).map_err(|e| format!("Galeri dizini güncellenemedi: {e}"))
}

fn parse_data_url(data_url: &str) -> Result<(String, &'static str, Vec<u8>), String> {
    use base64::Engine;
    let (header, b64) = data_url
        .split_once(',')
        .ok_or_else(|| "Geçersiz görsel verisi.".to_string())?;
    let mime = header
        .strip_prefix("data:")
        .and_then(|s| s.split(';').next())
        .map(str::trim)
        .filter(|s| s.starts_with("image/"))
        .unwrap_or("image/png")
        .to_string();
    let ext = if mime.contains("jpeg") || mime.contains("jpg") {
        "jpg"
    } else if mime.contains("webp") {
        "webp"
    } else {
        "png"
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "Görsel base64 verisi çözümlenemedi.".to_string())?;
    if bytes.is_empty() {
        return Err("Görsel verisi boş.".to_string());
    }
    Ok((mime, ext, bytes))
}

pub fn gallery_save(
    app_data_dir: &Path,
    data_url: &str,
    prompt: &str,
    original_prompt: Option<&str>,
    model: &str,
) -> Result<GalleryItemMeta, String> {
    let (mime, ext, bytes) = parse_data_url(data_url)?;
    let dir = gallery_dir_path(app_data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Galeri klasörü oluşturulamadı: {e}"))?;

    let id = Uuid::new_v4().to_string();
    let filename = format!("{id}.{ext}");
    let target = dir.join(&filename);
    let tmp = dir.join(format!("{filename}.tmp"));
    fs::write(&tmp, &bytes).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Görsel diske yazılamadı: {e}")
    })?;
    atomic_replace(&tmp, &target).map_err(|e| format!("Görsel kaydedilemedi: {e}"))?;

    let meta = GalleryItemMeta {
        id,
        filename,
        prompt: prompt.trim().to_string(),
        original_prompt: original_prompt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        model: if model.trim().is_empty() {
            "Görsel".to_string()
        } else {
            model.trim().to_string()
        },
        created_at: Utc::now().to_rfc3339(),
        mime,
        size_bytes: bytes.len(),
    };

    let mut items = read_gallery_index(app_data_dir);
    items.insert(0, meta.clone());
    if items.len() > GALLERY_MAX_ITEMS {
        for old in items.drain(GALLERY_MAX_ITEMS..) {
            let _ = fs::remove_file(dir.join(&old.filename));
        }
    }
    write_gallery_index(app_data_dir, &items)?;
    Ok(meta)
}

pub fn gallery_list(app_data_dir: &Path) -> Result<Vec<GalleryItem>, String> {
    use base64::Engine;
    let dir = gallery_dir_path(app_data_dir);
    let items = read_gallery_index(app_data_dir);
    let mut out = Vec::with_capacity(items.len());
    for meta in items {
        let path = dir.join(&meta.filename);
        if let Ok(bytes) = fs::read(&path) {
            if !bytes.is_empty() {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                let data_url = format!("data:{};base64,{b64}", meta.mime);
                out.push(GalleryItem { meta, data_url });
            }
        }
    }
    Ok(out)
}

/// Yalnızca meta verileri döndürür (base64 kodlama ve dosya okuma yok) — açılışta hızlı.
pub fn gallery_list_meta(app_data_dir: &Path) -> Result<Vec<GalleryItemMeta>, String> {
    let dir = gallery_dir_path(app_data_dir);
    let items = read_gallery_index(app_data_dir);
    Ok(items
        .into_iter()
        .filter(|meta| {
            fs::metadata(dir.join(&meta.filename))
                .map(|m| m.is_file() && m.len() > 0)
                .unwrap_or(false)
        })
        .collect())
}

/// Bilinen meta verisiyle tek bir galeri görselini (index.json'ı yeniden okumadan) yükler.
pub fn gallery_read_item(app_data_dir: &Path, meta: &GalleryItemMeta) -> Result<String, String> {
    use base64::Engine;
    let dir = gallery_dir_path(app_data_dir);
    let path = dir.join(&meta.filename);
    // Dizin dışına çıkmayı engelle
    if path.parent() != Some(dir.as_path()) {
        return Err("Geçersiz galeri dosya yolu.".to_string());
    }
    let bytes = fs::read(&path).map_err(|e| format!("Galeri görseli okunamadı: {e}"))?;
    if bytes.is_empty() {
        return Err("Galeri görseli boş.".to_string());
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{};base64,{b64}", meta.mime))
}

/// Tek bir galeri görselini ihtiyaç anında data URL olarak okur.
pub fn gallery_read(app_data_dir: &Path, id: &str) -> Result<String, String> {
    let items = read_gallery_index(app_data_dir);
    let meta = items
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "Galeri görseli bulunamadı.".to_string())?;
    gallery_read_item(app_data_dir, &meta)
}

pub fn gallery_delete(app_data_dir: &Path, id: &str) -> Result<bool, String> {
    let dir = gallery_dir_path(app_data_dir);
    let mut items = read_gallery_index(app_data_dir);
    let before = items.len();
    let mut removed_file: Option<String> = None;
    items.retain(|item| {
        if item.id == id {
            removed_file = Some(item.filename.clone());
            false
        } else {
            true
        }
    });
    if items.len() == before {
        return Ok(false);
    }
    if let Some(filename) = removed_file {
        let _ = fs::remove_file(dir.join(filename));
    }
    write_gallery_index(app_data_dir, &items)?;
    Ok(true)
}

pub fn gallery_clear(app_data_dir: &Path) -> Result<usize, String> {
    let dir = gallery_dir_path(app_data_dir);
    let items = read_gallery_index(app_data_dir);
    let count = items.len();
    for item in &items {
        let _ = fs::remove_file(dir.join(&item.filename));
    }
    if dir.exists() {
        write_gallery_index(app_data_dir, &[])?;
    }
    Ok(count)
}

fn write_json_atomic<T: Serialize>(
    app_data_dir: &Path,
    target: &Path,
    tmp_prefix: &str,
    value: &T,
    err_label: &str,
) -> Result<(), String> {
    fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Uygulama veri klasörü oluşturulamadı: {e}"))?;

    let tmp = app_data_dir.join(format!("{tmp_prefix}.{}.tmp", Uuid::new_v4()));
    let write_res = (|| -> Result<(), String> {
        let file =
            File::create(&tmp).map_err(|e| format!("Geçici {err_label} dosyası oluşturulamadı: {e}"))?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, value)
            .map_err(|e| format!("{err_label} JSON formatına dönüştürülemedi: {e}"))?;
        writer
            .flush()
            .map_err(|e| format!("Geçici {err_label} dosyası yazılamadı: {e}"))?;
        let inner = writer
            .into_inner()
            .map_err(|e| format!("Geçici {err_label} dosyası kapatılamadı: {e}"))?;
        let _ = inner.sync_all();
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }

    atomic_replace(&tmp, target).map_err(|e| format!("{err_label} dosyası güncellenemedi: {e}"))
}

pub fn settings_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(SETTINGS_FILE_NAME)
}

pub fn settings_load(app_data_dir: &Path) -> AppSettings {
    let path = settings_file_path(app_data_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    if raw.trim().is_empty() {
        return AppSettings::default();
    }
    match serde_json::from_str::<AppSettings>(&raw) {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("settings.json bozuk, varsayılan ayarlara dönülüyor: {err}");
            AppSettings::default()
        }
    }
}

pub fn settings_save(app_data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    let target = settings_file_path(app_data_dir);
    write_json_atomic(app_data_dir, &target, "settings", settings, "Ayarlar")
}

pub fn chat_history_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(CHAT_HISTORY_FILE_NAME)
}

pub fn chat_history_load(app_data_dir: &Path) -> ChatHistoryStore {
    let path = chat_history_file_path(app_data_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return ChatHistoryStore::default();
    };
    if raw.trim().is_empty() {
        return ChatHistoryStore::default();
    }
    match serde_json::from_str::<ChatHistoryStore>(&raw) {
        Ok(mut store) => {
            store.sessions.retain(|s| !s.id.trim().is_empty());
            store
        }
        Err(err) => {
            eprintln!("chat_history.json bozuk, boş geçmişle devam ediliyor: {err}");
            ChatHistoryStore::default()
        }
    }
}

fn write_chat_history(app_data_dir: &Path, store: &ChatHistoryStore) -> Result<(), String> {
    let target = chat_history_file_path(app_data_dir);
    write_json_atomic(app_data_dir, &target, "chat_history", store, "Sohbet geçmişi")
}

pub fn chat_history_save_session(
    app_data_dir: &Path,
    mut session: ChatSession,
    set_active: bool,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    if session.id.trim().is_empty() {
        session.id = Uuid::new_v4().to_string();
    }
    if session.created_at.trim().is_empty() {
        session.created_at = now.clone();
    }
    if session.updated_at.trim().is_empty() {
        session.updated_at = now;
    }

    let mut store = chat_history_load(app_data_dir);
    let session_id = session.id.clone();

    if let Some(existing) = store.sessions.iter_mut().find(|s| s.id == session_id) {
        *existing = session;
    } else {
        store.sessions.insert(0, session);
    }

    store.sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    if store.sessions.len() > CHAT_HISTORY_MAX_SESSIONS {
        store.sessions.truncate(CHAT_HISTORY_MAX_SESSIONS);
    }

    if set_active {
        store.active_session_id = Some(session_id);
    }

    write_chat_history(app_data_dir, &store)
}

pub fn chat_history_set_active(
    app_data_dir: &Path,
    id: Option<String>,
) -> Result<(), String> {
    let mut store = chat_history_load(app_data_dir);
    store.active_session_id = match id {
        Some(target) if !target.trim().is_empty() => {
            if store.sessions.iter().any(|s| s.id == target) {
                Some(target)
            } else {
                store.active_session_id
            }
        }
        _ => None,
    };
    write_chat_history(app_data_dir, &store)
}

pub fn chat_history_delete_session(app_data_dir: &Path, id: &str) -> Result<bool, String> {
    let mut store = chat_history_load(app_data_dir);
    let before = store.sessions.len();
    store.sessions.retain(|s| s.id != id);
    if store.sessions.len() == before {
        return Ok(false);
    }
    if store.active_session_id.as_deref() == Some(id) {
        store.active_session_id = store.sessions.first().map(|s| s.id.clone());
    }
    write_chat_history(app_data_dir, &store)?;
    Ok(true)
}

pub fn chat_history_clear(app_data_dir: &Path) -> Result<(), String> {
    let empty = ChatHistoryStore::default();
    write_chat_history(app_data_dir, &empty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn save_and_load_atomic() {
        let dir = std::env::temp_dir().join(format!("tyt_studio_test_{}", uuid::Uuid::new_v4()));
        let sample = StudioData {
            exams: vec![json!({
                "id": "e1",
                "name": "3D TYT Deneme 1",
                "date": "2026-12-20",
                "examType": "tyt",
                "total": 87.5
            })],
            branches: vec![json!({
                "id": "b1",
                "name": "Bilgi Sarmal Matematik",
                "date": "2026-12-20",
                "examType": "tyt",
                "subject": "matematik",
                "net": 32.25
            })],
            mistakes_meta: Some(json!({
                "resolved": { "exam|matematik|türev": true },
                "custom": [{ "id": "c1", "topic": "Limit", "reason": "Tekrar", "date": "2026-12-20" }]
            })),
        };

        save_data(&dir, &sample).expect("save should succeed");
        let loaded = load_data(&dir).expect("load should succeed");
        assert_eq!(loaded.exams.len(), 1);
        assert_eq!(loaded.branches.len(), 1);
        assert_eq!(loaded.exams[0]["name"], "3D TYT Deneme 1");
        assert_eq!(loaded.mistakes_meta.as_ref().unwrap()["custom"][0]["topic"], "Limit");

        let backup_path = dir.join("yedek.json");
        export_backup_file(&backup_path, &sample).expect("export should succeed");
        let imported = import_backup_file(&backup_path).expect("import should succeed");
        assert_eq!(imported.exams.len(), 1);
        assert_eq!(imported.branches.len(), 1);
        assert_eq!(imported.mistakes_meta.as_ref().unwrap()["custom"][0]["topic"], "Limit");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_legacy_array_format() {
        let dir = std::env::temp_dir().join(format!("tyt_studio_leg_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("legacy.json");
        fs::write(
            &path,
            r#"[{"id":"1","name":"Eski TYT","date":"2026-01-10","total":75}]"#,
        )
        .unwrap();

        let imported = import_backup_file(&path).expect("legacy array import should work");
        assert_eq!(imported.exams.len(), 1);
        assert!(imported.branches.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_meta_exists_and_atomic_overwrite_leaves_no_tmp() {
        let dir = std::env::temp_dir().join(format!("yks_studio_meta_{}", Uuid::new_v4()));
        let missing = load_data_with_meta(&dir).expect("missing load should succeed");
        assert!(!missing.exists);

        let first = StudioData {
            exams: vec![json!({ "id": "1", "name": "İlk", "date": "2026-12-20", "total": 60 })],
            branches: vec![],
            mistakes_meta: None,
        };
        save_data(&dir, &first).expect("first save should succeed");

        let second = StudioData {
            exams: vec![json!({ "id": "2", "name": "İkinci", "date": "2026-12-21", "total": 85 })],
            branches: vec![],
            mistakes_meta: None,
        };
        save_data(&dir, &second).expect("overwrite save should succeed");

        let loaded = load_data_with_meta(&dir).expect("loaded should succeed");
        assert!(loaded.exists);
        assert_eq!(loaded.exams.len(), 1);
        assert_eq!(loaded.exams[0]["name"], "İkinci");

        let tmp_count = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(tmp_count, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_rejects_invalid_backup_records() {
        let dir = std::env::temp_dir().join(format!("yks_studio_bad_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let bad_json = dir.join("bad.json");
        fs::write(&bad_json, "not valid json").unwrap();
        assert!(import_backup_file(&bad_json).is_err());

        let missing_date = dir.join("missing_date.json");
        fs::write(&missing_date, r#"{"exams":[{"id":"1","name":"Deneme 1"}]}"#).unwrap();
        assert!(import_backup_file(&missing_date).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gallery_save_list_delete_clear_round_trip() {
        let dir = std::env::temp_dir().join(format!("yks_studio_gallery_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        assert!(gallery_list(&dir).unwrap().is_empty());

        let sample = "data:image/png;base64,iVBORw0KGgo=";
        let saved = gallery_save(
            &dir,
            sample,
            "Minimalist desk",
            Some("Minimalist masa"),
            "free-flux",
        )
        .expect("gallery_save should succeed");

        let list = gallery_list(&dir).expect("gallery_list should succeed");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].meta.id, saved.id);
        assert_eq!(list[0].meta.prompt, "Minimalist desk");
        assert_eq!(list[0].meta.original_prompt.as_deref(), Some("Minimalist masa"));
        assert_eq!(list[0].data_url, sample);

        let meta_list = gallery_list_meta(&dir).expect("gallery_list_meta should succeed");
        assert_eq!(meta_list.len(), 1);
        assert_eq!(meta_list[0].id, saved.id);
        assert_eq!(gallery_read(&dir, &saved.id).unwrap(), sample);
        assert_eq!(gallery_read_item(&dir, &meta_list[0]).unwrap(), sample);
        assert!(gallery_read(&dir, "missing-id").is_err());

        assert!(gallery_delete(&dir, &saved.id).unwrap());
        assert!(gallery_list(&dir).unwrap().is_empty());

        gallery_save(&dir, sample, "One", None, "free-flux").unwrap();
        gallery_save(&dir, sample, "Two", None, "free-flux").unwrap();
        let removed = gallery_clear(&dir).unwrap();
        assert_eq!(removed, 2);
        assert!(gallery_list(&dir).unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
