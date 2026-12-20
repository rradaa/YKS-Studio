use std::fs;
use std::path::{Path, PathBuf};

const KEY_FILE_NAME: &str = "gemini-api-key.bin";

pub fn key_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(KEY_FILE_NAME)
}

#[cfg(windows)]
pub fn encrypt_string(plaintext: &str) -> Result<Vec<u8>, String> {
    use std::ptr;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::Foundation::LocalFree;

    let bytes = plaintext.as_bytes();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == 0 {
        return Err("Windows güvenli saklama alanı (DPAPI) şifreleme hatası.".to_string());
    }

    let encrypted =
        unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as *mut core::ffi::c_void);
    }

    Ok(encrypted)
}

#[cfg(windows)]
pub fn decrypt_string(ciphertext: &[u8]) -> Result<String, String> {
    use std::ptr;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::Foundation::LocalFree;

    if ciphertext.is_empty() {
        return Err("Şifreli veri boş.".to_string());
    }

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == 0 {
        return Err("Windows DPAPI çözme hatası.".to_string());
    }

    let decrypted =
        unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as *mut core::ffi::c_void);
    }

    String::from_utf8(decrypted).map_err(|_| "Çözülen anahtar geçerli UTF-8 değil.".to_string())
}

#[cfg(not(windows))]
pub fn encrypt_string(plaintext: &str) -> Result<Vec<u8>, String> {
    Ok(plaintext.as_bytes().to_vec())
}

#[cfg(not(windows))]
pub fn decrypt_string(ciphertext: &[u8]) -> Result<String, String> {
    String::from_utf8(ciphertext.to_vec())
        .map_err(|_| "Çözülen anahtar geçerli UTF-8 değil.".to_string())
}

pub fn read_stored_key(app_data_dir: &Path) -> Option<String> {
    let path = key_file_path(app_data_dir);
    if path.exists() {
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(key) = decrypt_string(&bytes) {
                let trimmed = key.trim().to_string();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }

    std::env::var("GEMINI_API_KEY")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn write_stored_key(app_data_dir: &Path, raw_key: &str) -> Result<(), String> {
    let value = raw_key.trim();
    if value.len() < 20 || value.chars().any(char::is_whitespace) {
        return Err("Geçerli bir Google Gemini API anahtarı girin (AIza...)".to_string());
    }

    fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Uygulama veri klasörü oluşturulamadı: {e}"))?;

    let encrypted = encrypt_string(value)?;
    let path = key_file_path(app_data_dir);
    fs::write(&path, encrypted).map_err(|e| format!("Anahtar güvenli alana yazılamadı: {e}"))?;

    Ok(())
}

pub fn delete_stored_key(app_data_dir: &Path) -> Result<(), String> {
    let path = key_file_path(app_data_dir);
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encrypt_decrypt() {
        let sample = "AIzaSyTestKey1234567890_ÖzelTürkçeKarakterler";
        let encrypted = encrypt_string(sample).expect("encryption should succeed");
        assert_ne!(encrypted, sample.as_bytes());
        let decrypted = decrypt_string(&encrypted).expect("decryption should succeed");
        assert_eq!(decrypted, sample);
    }
}
