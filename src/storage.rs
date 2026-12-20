use crate::models::{BranchRecord, ExamRecord, StudioData};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const DATA_FILE_NAME: &str = "data.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub app: String,
    pub version: u32,
    pub exported_at: String,
    pub exams: Vec<ExamRecord>,
    pub branches: Vec<BranchRecord>,
}

pub fn default_app_data_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("YKS Studio");
    migrate_legacy_data(&base, &dir);
    dir
}

/// Eski Tauri sürümündeki (`com.tytstudio.desktop`) verileri ilk açılışta otomatik taşır.
fn migrate_legacy_data(roaming_base: &Path, new_dir: &Path) {
    let legacy = roaming_base.join("com.tytstudio.desktop");
    if !legacy.exists() {
        return;
    }
    let _ = fs::create_dir_all(new_dir);
    for file in ["data.json", "gemini-api-key.bin"] {
        let src = legacy.join(file);
        let dst = new_dir.join(file);
        if src.exists() && !dst.exists() {
            let _ = fs::copy(&src, &dst);
        }
    }
}

pub fn data_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(DATA_FILE_NAME)
}

pub fn load_data(app_data_dir: &Path) -> Result<StudioData, String> {
    let path = data_file_path(app_data_dir);
    if !path.exists() {
        return Ok(StudioData::default());
    }

    let raw = fs::read_to_string(&path).map_err(|e| format!("Veri dosyası okunamadı: {e}"))?;
    if raw.trim().is_empty() {
        return Ok(StudioData::default());
    }

    serde_json::from_str::<StudioData>(&raw)
        .map_err(|e| format!("Veri dosyası ayrıştırılamadı: {e}"))
}

pub fn save_data(app_data_dir: &Path, data: &StudioData) -> Result<(), String> {
    fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Uygulama veri klasörü oluşturulamadı: {e}"))?;

    let target = data_file_path(app_data_dir);
    let tmp = app_data_dir.join("data.json.tmp");

    let serialized = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Veri JSON formatına dönüştürülemedi: {e}"))?;

    fs::write(&tmp, serialized.as_bytes())
        .map_err(|e| format!("Geçici veri dosyası yazılamadı: {e}"))?;

    if fs::rename(&tmp, &target).is_err() {
        fs::copy(&tmp, &target).map_err(|e| format!("Veri dosyası güncellenemedi: {e}"))?;
        let _ = fs::remove_file(&tmp);
    }

    Ok(())
}

pub fn export_backup_file(path: &Path, data: &StudioData) -> Result<(), String> {
    let backup = BackupFile {
        app: "YKS Studio".to_string(),
        version: 3,
        exported_at: Utc::now().to_rfc3339(),
        exams: data.exams.clone(),
        branches: data.branches.clone(),
    };

    let serialized = serde_json::to_string_pretty(&backup)
        .map_err(|e| format!("Yedek JSON oluşturulamadı: {e}"))?;

    fs::write(path, serialized).map_err(|e| format!("Yedek dosyası yazılamadı: {e}"))
}

pub fn import_backup_file(path: &Path) -> Result<StudioData, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Yedek dosyası okunamadı: {e}"))?;
    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|_| "Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string())?;

    let (exams_val, branches_val) = if parsed.is_array() {
        (parsed, Value::Array(Vec::new()))
    } else if let Some(obj) = parsed.as_object() {
        let ex = obj
            .get("exams")
            .cloned()
            .ok_or_else(|| "Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string())?;
        let br = obj
            .get("branches")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        (ex, br)
    } else {
        return Err("Bu dosya geçerli YKS Studio JSON yedeği değil.".to_string());
    };

    let mut exams: Vec<ExamRecord> = serde_json::from_value(exams_val)
        .map_err(|_| "Deneme kayıtları okunamadı.".to_string())?;
    let mut branches: Vec<BranchRecord> = serde_json::from_value(branches_val)
        .map_err(|_| "Branş kayıtları okunamadı.".to_string())?;

    for e in &mut exams {
        if e.id.trim().is_empty() {
            e.id = uuid::Uuid::new_v4().to_string();
        }
    }
    for b in &mut branches {
        if b.id.trim().is_empty() {
            b.id = uuid::Uuid::new_v4().to_string();
        }
    }

    Ok(StudioData { exams, branches })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_atomic() {
        let dir = std::env::temp_dir().join(format!("yks_studio_test_{}", uuid::Uuid::new_v4()));
        let sample = StudioData {
            exams: vec![ExamRecord {
                id: "e1".to_string(),
                name: "3D TYT Deneme 1".to_string(),
                date: "2026-12-20".to_string(),
                duration: 165,
                exam_type: "tyt".to_string(),
                field: "say".to_string(),
                total: 87.5,
                ..Default::default()
            }],
            branches: vec![BranchRecord {
                id: "b1".to_string(),
                name: "Bilgi Sarmal Matematik".to_string(),
                date: "2026-12-20".to_string(),
                exam_type: "tyt".to_string(),
                subject: "matematik".to_string(),
                questions: 40,
                duration: 45,
                correct: 33,
                wrong: 3,
                net: 32.25,
                ..Default::default()
            }],
        };

        save_data(&dir, &sample).expect("save should succeed");
        let loaded = load_data(&dir).expect("load should succeed");
        assert_eq!(loaded.exams.len(), 1);
        assert_eq!(loaded.branches.len(), 1);
        assert_eq!(loaded.exams[0].name, "3D TYT Deneme 1");

        let backup_path = dir.join("yedek.json");
        export_backup_file(&backup_path, &sample).expect("export should succeed");
        let imported = import_backup_file(&backup_path).expect("import should succeed");
        assert_eq!(imported.exams.len(), 1);
        assert_eq!(imported.branches.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_legacy_array_format() {
        let dir = std::env::temp_dir().join(format!("yks_studio_leg_{}", uuid::Uuid::new_v4()));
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
}
