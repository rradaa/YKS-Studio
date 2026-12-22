use crate::dpapi;
use crate::gemini::ModelInfo;
use crate::storage::GalleryItemMeta;
use serde::Serialize;
use std::path::Path;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use tauri::tray::TrayIcon;

const MODELS_CACHE_TTL: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayState {
    pub open: bool,
    pub passthrough: bool,
    pub focusable: bool,
    pub launcher_expanded: bool,
}

pub struct AppState {
    api_key_cache: RwLock<Option<Option<String>>>,
    models_cache: RwLock<Option<(Instant, Vec<ModelInfo>)>>,
    gallery_meta_cache: RwLock<Option<Vec<GalleryItemMeta>>>,
    storage_lock: tokio::sync::RwLock<()>,
    settings_lock: tokio::sync::RwLock<()>,
    chat_history_lock: tokio::sync::RwLock<()>,
    tray_icon: RwLock<Option<TrayIcon>>,
    overlay_state: RwLock<OverlayState>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            api_key_cache: RwLock::new(None),
            models_cache: RwLock::new(None),
            gallery_meta_cache: RwLock::new(None),
            storage_lock: tokio::sync::RwLock::new(()),
            settings_lock: tokio::sync::RwLock::new(()),
            chat_history_lock: tokio::sync::RwLock::new(()),
            tray_icon: RwLock::new(None),
            overlay_state: RwLock::new(OverlayState::default()),
        }
    }

    pub fn get_api_key(&self, app_data_dir: &Path) -> Option<String> {
        {
            let guard = self.api_key_cache.read().unwrap_or_else(|e| e.into_inner());
            if let Some(ref cached) = *guard {
                return cached.clone();
            }
        }

        let loaded = dpapi::read_stored_key(app_data_dir);
        let mut guard = self.api_key_cache.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(loaded.clone());
        loaded
    }

    pub fn set_api_key(&self, key: Option<String>) {
        {
            let mut guard = self.api_key_cache.write().unwrap_or_else(|e| e.into_inner());
            *guard = Some(key);
        }
        self.clear_models_cache();
    }

    pub fn get_cached_models(&self) -> Option<Vec<ModelInfo>> {
        let guard = self.models_cache.read().unwrap_or_else(|e| e.into_inner());
        if let Some((fetched_at, ref models)) = *guard {
            if fetched_at.elapsed() < MODELS_CACHE_TTL {
                return Some(models.clone());
            }
        }
        None
    }

    pub fn set_cached_models(&self, models: Vec<ModelInfo>) {
        let mut guard = self.models_cache.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some((Instant::now(), models));
    }

    pub fn clear_models_cache(&self) {
        let mut guard = self.models_cache.write().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    pub fn get_gallery_meta_item(&self, id: &str) -> Option<GalleryItemMeta> {
        let guard = self
            .gallery_meta_cache
            .read()
            .unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .and_then(|items| items.iter().find(|item| item.id == id).cloned())
    }

    pub fn set_gallery_meta_cache(&self, items: Vec<GalleryItemMeta>) {
        let mut guard = self
            .gallery_meta_cache
            .write()
            .unwrap_or_else(|e| e.into_inner());
        *guard = Some(items);
    }

    pub fn clear_gallery_meta_cache(&self) {
        let mut guard = self
            .gallery_meta_cache
            .write()
            .unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    pub fn storage_lock(&self) -> &tokio::sync::RwLock<()> {
        &self.storage_lock
    }

    pub fn settings_lock(&self) -> &tokio::sync::RwLock<()> {
        &self.settings_lock
    }

    pub fn chat_history_lock(&self) -> &tokio::sync::RwLock<()> {
        &self.chat_history_lock
    }

    pub fn set_tray_icon(&self, tray: TrayIcon) {
        let mut guard = self.tray_icon.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(tray);
    }

    pub fn get_tray_icon(&self) -> Option<TrayIcon> {
        self.tray_icon
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn get_overlay_state(&self) -> OverlayState {
        self.overlay_state
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn update_overlay_state<F>(&self, f: F) -> OverlayState
    where
        F: FnOnce(&mut OverlayState),
    {
        let mut guard = self.overlay_state.write().unwrap_or_else(|e| e.into_inner());
        f(&mut guard);
        guard.clone()
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
