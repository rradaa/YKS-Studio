use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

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
}
