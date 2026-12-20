use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const DATA_FILE_NAME: &str = "data.json";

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

    // Windows'ta hedef dosya mevcutsa rename yerine güvenli değiştirme
    if fs::rename(&tmp, &target).is_err() {
        fs::copy(&tmp, &target).map_err(|e| format!("Veri dosyası güncellenemedi: {e}"))?;
        let _ = fs::remove_file(&tmp);
    }

    Ok(())
}

pub fn export_backup_file(path: &Path, data: &StudioData) -> Result<(), String> {
    let backup = BackupFile {
        app: "TYT Studio".to_string(),
        version: 4,
        exported_at: Utc::now().to_rfc3339(),
        exams: data.exams.clone(),
        branches: data.branches.clone(),
        mistakes_meta: data.mistakes_meta.clone(),
    };

    let serialized = serde_json::to_string_pretty(&backup)
        .map_err(|e| format!("Yedek JSON oluşturulamadı: {e}"))?;

    fs::write(path, serialized).map_err(|e| format!("Yedek dosyası yazılamadı: {e}"))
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
    let raw = fs::read_to_string(path).map_err(|e| format!("Yedek dosyası okunamadı: {e}"))?;
    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|_| "Bu dosya geçerli TYT Studio JSON yedeği değil.".to_string())?;

    let (exams, branches, mistakes_meta) = if let Some(arr) = parsed.as_array() {
        (arr.clone(), Vec::new(), None)
    } else if let Some(obj) = parsed.as_object() {
        let exam_arr = obj
            .get("exams")
            .and_then(Value::as_array)
            .ok_or_else(|| "Bu dosya geçerli TYT Studio JSON yedeği değil.".to_string())?
            .clone();
        let branch_arr = obj
            .get("branches")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let meta = obj.get("mistakesMeta").cloned();
        (exam_arr, branch_arr, meta)
    } else {
        return Err("Bu dosya geçerli TYT Studio JSON yedeği değil.".to_string());
    };

    if !exams.iter().all(validate_record) || !branches.iter().all(validate_record) {
        return Err("Bu dosya geçerli TYT Studio JSON yedeği değil.".to_string());
    }

    Ok(StudioData {
        exams,
        branches,
        mistakes_meta,
    })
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
}
