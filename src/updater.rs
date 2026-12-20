use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST_JSON_URL: &str =
    "https://github.com/rradaa/YKS-Studio/releases/latest/download/latest.json";

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone)]
pub enum UpdateProgress {
    Downloading(f32),
    Done,
    Error(String),
}

pub fn is_newer_version(current: &str, remote: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let clean = s.trim().trim_start_matches('v');
        let mut parts = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(remote) > parse(current)
}

/// Önceki güncellemeden kalan `.old` dosyasını açılışta temizler.
pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = PathBuf::from(format!("{}.old", exe.display()));
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

pub async fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("Güncelleme istemcisi hatası: {e}"))?;

    let resp = client
        .get(LATEST_JSON_URL)
        .header("User-Agent", format!("YKS-Studio/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|_| "Güncelleme sunucusuna ulaşılamadı.".to_string())?;

    if !resp.status().is_success() {
        return Ok(None);
    }

    let info: UpdateInfo = resp
        .json()
        .await
        .map_err(|_| "Güncelleme bilgisi okunamadı.".to_string())?;

    if is_newer_version(CURRENT_VERSION, &info.version) {
        Ok(Some(info))
    } else {
        Ok(None)
    }
}

pub async fn download_and_install(url: &str, tx: Sender<UpdateProgress>) {
    let client = match Client::builder().timeout(Duration::from_secs(120)).build() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(UpdateProgress::Error(e.to_string()));
            return;
        }
    };

    let mut resp = match client
        .get(url)
        .header("User-Agent", format!("YKS-Studio/{CURRENT_VERSION}"))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            let _ = tx.send(UpdateProgress::Error(format!(
                "İndirme başarısız ({})",
                r.status()
            )));
            return;
        }
        Err(e) => {
            let _ = tx.send(UpdateProgress::Error(format!("Bağlantı hatası: {e}")));
            return;
        }
    };

    let total = resp.content_length().unwrap_or(0);
    let mut bytes = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        bytes.extend_from_slice(&chunk);
        if total > 0 {
            let pct = (bytes.len() as f32 / total as f32).clamp(0.0, 1.0);
            let _ = tx.send(UpdateProgress::Downloading(pct));
        }
    }

    if bytes.len() < 100_000 {
        let _ = tx.send(UpdateProgress::Error("İndirilen dosya geçersiz.".to_string()));
        return;
    }

    let current_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            let _ = tx.send(UpdateProgress::Error(format!("Uygulama yolu bulunamadı: {e}")));
            return;
        }
    };

    let old_exe = PathBuf::from(format!("{}.old", current_exe.display()));
    let new_exe = PathBuf::from(format!("{}.new", current_exe.display()));

    if let Err(e) = fs::write(&new_exe, &bytes) {
        let _ = tx.send(UpdateProgress::Error(format!("Yeni dosya yazılamadı: {e}")));
        return;
    }

    let _ = fs::remove_file(&old_exe);
    if let Err(e) = fs::rename(&current_exe, &old_exe) {
        let _ = fs::remove_file(&new_exe);
        let _ = tx.send(UpdateProgress::Error(format!(
            "Mevcut dosya değiştirilemedi: {e}"
        )));
        return;
    }

    if let Err(e) = fs::rename(&new_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        let _ = tx.send(UpdateProgress::Error(format!(
            "Yeni sürüm yerleştirilemedi: {e}"
        )));
        return;
    }

    let _ = Command::new(&current_exe).spawn();
    let _ = tx.send(UpdateProgress::Done);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison() {
        assert!(is_newer_version("1.1.0", "1.1.1"));
        assert!(is_newer_version("1.1.0", "v1.2.0"));
        assert!(is_newer_version("1.9.9", "2.0.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
    }
}
