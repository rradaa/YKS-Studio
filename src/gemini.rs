use crate::models::{BranchRecord, ExamRecord};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const FLUX_COOLDOWN_SECS: u64 = 60;

static GEMINI_REQUEST_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_FLUX_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

struct AnalysisGuard;

impl AnalysisGuard {
    fn acquire() -> Result<Self, String> {
        if GEMINI_REQUEST_ACTIVE
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(
                "Gemini analizi zaten çalışıyor. Mevcut analiz tamamlanınca tekrar dene."
                    .to_string(),
            );
        }
        Ok(Self)
    }
}

impl Drop for AnalysisGuard {
    fn drop(&mut self) {
        GEMINI_REQUEST_ACTIVE.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    /// "chat" veya "image"
    pub kind: String,
    pub badge: String,
}

#[derive(Debug, Clone)]
pub struct ChatHistoryEntry {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct AiTextResponse {
    pub text: String,
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
    pub prompt: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GeminiPart {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GeminiContent {
    pub role: String,
    pub parts: Vec<GeminiPart>,
}

#[derive(Debug, Clone, Copy)]
struct GenerationConfig {
    max_output_tokens: u32,
    temperature: f32,
}

/// Sadece ücretsiz Google AI Studio API anahtarıyla çalışan Gemini modelleri + Ücretsiz Flux görsel modeli.
pub fn default_free_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "gemini-3.5-flash-lite".to_string(),
            label: "Gemini 3.5 Flash-Lite".to_string(),
            kind: "chat".to_string(),
            badge: "Ücretsiz · Hızlı".to_string(),
        },
        ModelInfo {
            id: "gemini-3.8-flash".to_string(),
            label: "Gemini 3.8 Flash".to_string(),
            kind: "chat".to_string(),
            badge: "Ücretsiz · Güçlü".to_string(),
        },
        ModelInfo {
            id: "gemini-3.6-flash".to_string(),
            label: "Gemini 3.6 Flash".to_string(),
            kind: "chat".to_string(),
            badge: "Ücretsiz · Dengeli".to_string(),
        },
        ModelInfo {
            id: "gemini-flash-latest".to_string(),
            label: "Gemini Flash (Otomatik Güncel)".to_string(),
            kind: "chat".to_string(),
            badge: "Ücretsiz".to_string(),
        },
        ModelInfo {
            id: "free-flux".to_string(),
            label: "Görsel Oluştur (Flux — Ücretsiz)".to_string(),
            kind: "image".to_string(),
            badge: "1/dk Ücretsiz".to_string(),
        },
    ]
}

/// Canlı API listesinden yalnızca ücretsiz (Free Tier) Flash / Flash-Lite sohbet modellerini süzer.
pub fn filter_free_models(body: &Value) -> Vec<ModelInfo> {
    let mut chat_models: Vec<ModelInfo> = Vec::new();

    if let Some(arr) = body.get("models").and_then(Value::as_array) {
        for item in arr {
            let raw_name = item.get("name").and_then(Value::as_str).unwrap_or_default();
            let id = raw_name.trim_start_matches("models/").trim();
            if !id.starts_with("gemini-") {
                continue;
            }
            let lower = id.to_lowercase();

            // Yalnızca ücretsiz Flash / Flash-Lite sohbet modellerini al; Pro, Image, Embedding, TTS ele
            if !lower.contains("flash") {
                continue;
            }
            if lower.contains("image")
                || lower.contains("pro")
                || lower.contains("embedding")
                || lower.contains("tts")
                || lower.contains("aqa")
                || lower.contains("bisect")
                || lower.contains("robotics")
                || lower.contains("computer-use")
                || lower.contains("audio")
                || lower.contains("live")
            {
                continue;
            }

            let supports_generate = item
                .get("supportedGenerationMethods")
                .and_then(Value::as_array)
                .map(|m| m.iter().any(|v| v.as_str() == Some("generateContent")))
                .unwrap_or(false);
            if !supports_generate {
                continue;
            }

            let display = item
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id)
                .to_string();

            if !chat_models.iter().any(|m| m.id == id) {
                let badge = if lower.contains("lite") {
                    "Ücretsiz · Hızlı"
                } else {
                    "Ücretsiz · Flash"
                };
                chat_models.push(ModelInfo {
                    id: id.to_string(),
                    label: display,
                    kind: "chat".to_string(),
                    badge: badge.to_string(),
                });
            }
        }
    }

    chat_models.sort_by(|a, b| b.id.cmp(&a.id));

    if chat_models.is_empty() {
        chat_models = default_free_models()
            .into_iter()
            .filter(|m| m.kind == "chat")
            .collect();
    }

    chat_models.push(ModelInfo {
        id: "free-flux".to_string(),
        label: "Görsel Oluştur (Flux — Ücretsiz)".to_string(),
        kind: "image".to_string(),
        badge: "1/dk Ücretsiz".to_string(),
    });

    chat_models
}

pub async fn list_active_free_models(api_key: &str) -> Result<Vec<ModelInfo>, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))?;

    let resp = client
        .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=100")
        .header("x-goog-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Modeller çekilemedi: {e}"))?;

    let status = resp.status().as_u16();
    let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));

    if !(200..300).contains(&status) {
        let msg = data
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("API anahtarı doğrulanamadı.");
        return Err(format!("Gemini API hatası ({status}): {msg}"));
    }

    Ok(filter_free_models(&data))
}

pub async fn test_api_key(api_key: &str) -> Result<usize, String> {
    let models = list_active_free_models(api_key).await?;
    Ok(models.iter().filter(|m| m.kind == "chat").count())
}

pub fn flux_cooldown_remaining_secs() -> u64 {
    let guard = LAST_FLUX_REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(last) = *guard {
        let elapsed = last.elapsed().as_secs();
        if elapsed < FLUX_COOLDOWN_SECS {
            return FLUX_COOLDOWN_SECS - elapsed;
        }
    }
    0
}

fn mark_flux_request_now() {
    let mut guard = LAST_FLUX_REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(Instant::now());
}

pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Pollinations anonim ücretsiz Flux uç noktası (60 sn yerel cooldown korumalı, 401 fallback yok).
pub async fn generate_free_flux_image(prompt: &str) -> Result<GeneratedImage, String> {
    let clean = prompt.trim();
    if clean.is_empty() {
        return Err("Görsel oluşturmak için bir açıklama yazın.".to_string());
    }

    let wait = flux_cooldown_remaining_secs();
    if wait > 0 {
        return Err(format!(
            "Ücretsiz görsel servisi (Flux) dakikada 1 görsel üretir. Yeni görsel için {wait} saniye bekle."
        ));
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(50))
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))?;

    let encoded = percent_encode(clean);
    let seed = (Uuid::new_v4().as_u128() % 999_999_999) as u64;
    let url = format!(
        "https://image.pollinations.ai/prompt/{encoded}?model=flux&width=1024&height=1024&nologo=true&seed={seed}"
    );

    // İsteği başlattığımız an 60 sn sayacını devreye al (hızlı çift tıklamayı ve IP bloklarını önler)
    mark_flux_request_now();

    let resp = client
        .get(&url)
        .header("User-Agent", "YKS-Studio/1.1")
        .send()
        .await
        .map_err(|_| {
            "Ücretsiz görsel servisine şu an ulaşılamıyor. İnternetini kontrol edip 1 dakika sonra tekrar dene."
                .to_string()
        })?;

    let status = resp.status().as_u16();
    if status == 401 || status == 402 || status == 429 || status >= 500 {
        return Err(
            "Ücretsiz görsel servisi (Flux) dakikada 1 görsel sınırı nedeniyle şu an bekletiyor. 60 saniye bekleyip tekrar dene."
                .to_string(),
        );
    }

    if !resp.status().is_success() {
        return Err(format!(
            "Görsel oluşturulamadı (durum {status}). Bir dakika bekleyip tekrar dene."
        ));
    }

    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_lowercase();

    if !mime.starts_with("image/") {
        return Err(
            "Ücretsiz görsel servisi şu an yoğun. 60 saniye bekleyip tekrar dene.".to_string(),
        );
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Görsel indirilemedi: {e}"))?
        .to_vec();

    if bytes.len() < 1024 {
        return Err("Görsel verisi eksik döndü. 60 saniye bekleyip tekrar dene.".to_string());
    }

    Ok(GeneratedImage {
        bytes,
        prompt: clean.to_string(),
        model: "Flux (Ücretsiz)".to_string(),
    })
}

pub fn extract_gemini_text(body: &Value) -> Option<String> {
    if let Some(t) = body.get("text").and_then(Value::as_str) {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    if let Some(parts) = body
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)
    {
        let joined: String = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let trimmed = joined.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    fn collect_text(value: &Value) -> String {
        match value {
            Value::String(s) => s.clone(),
            Value::Array(arr) => arr
                .iter()
                .map(collect_text)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            Value::Object(map) => {
                if let Some(t) = map.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        return t.to_string();
                    }
                }
                const KEYS: &[&str] = &[
                    "content", "parts", "output", "outputs", "steps", "candidates", "response", "result",
                ];
                KEYS.iter()
                    .filter_map(|k| map.get(*k))
                    .map(collect_text)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            _ => String::new(),
        }
    }

    let fallback = ["candidates", "content", "response"]
        .iter()
        .filter_map(|k| body.get(*k))
        .map(collect_text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");

    let trimmed = fallback.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn sanitize_contents(
    raw_history: &[ChatHistoryEntry],
    user_message: &str,
) -> Vec<GeminiContent> {
    let mut contents: Vec<GeminiContent> = Vec::new();
    for item in raw_history {
        if item.content.is_empty() {
            continue;
        }
        let role = if item.role == "user" { "user" } else { "model" };
        contents.push(GeminiContent {
            role: role.to_string(),
            parts: vec![GeminiPart {
                text: item.content.clone(),
            }],
        });
    }
    contents.push(GeminiContent {
        role: "user".to_string(),
        parts: vec![GeminiPart {
            text: user_message.to_string(),
        }],
    });

    let mut sanitized: Vec<GeminiContent> = Vec::new();
    for c in contents {
        if sanitized.is_empty() && c.role != "user" {
            continue;
        }
        if let Some(last) = sanitized.last_mut() {
            if last.role == c.role {
                if let Some(first_part) = last.parts.first_mut() {
                    if let Some(new_part) = c.parts.first() {
                        first_part.text.push('\n');
                        first_part.text.push_str(&new_part.text);
                    }
                }
                continue;
            }
        }
        sanitized.push(c);
    }

    if sanitized.is_empty() {
        sanitized.push(GeminiContent {
            role: "user".to_string(),
            parts: vec![GeminiPart {
                text: user_message.to_string(),
            }],
        });
    }

    sanitized
}

async fn call_gemini(
    api_key: &str,
    model: Option<&str>,
    system_instruction: Option<&str>,
    contents: &[GeminiContent],
    gen_cfg: GenerationConfig,
    timeout_ms: u64,
) -> Result<AiTextResponse, String> {
    let client = Client::builder()
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))?;

    let initial_model = model
        .map(|m| m.trim().trim_start_matches("models/").to_string())
        .filter(|m| !m.is_empty() && m != "free-flux")
        .unwrap_or_else(|| "gemini-3.5-flash-lite".to_string());

    let mut model_list: Vec<String> = Vec::new();
    for candidate in [
        initial_model.as_str(),
        "gemini-3.5-flash-lite",
        "gemini-3.8-flash",
        "gemini-3.6-flash",
        "gemini-flash-latest",
        "gemini-flash-lite-latest",
    ] {
        if !candidate.is_empty() && !model_list.iter().any(|m| m == candidate) {
            model_list.push(candidate.to_string());
        }
    }

    let invalid_key_re = Regex::new(r"(?i)API_KEY_INVALID|key not valid").unwrap();
    let fallback_re = Regex::new(
        r"(?i)no longer available|not available|not found|unsupported|deprecated|capacity|overloaded",
    )
    .unwrap();
    let suggested_model_re = Regex::new(r"(?i)use\s+(?:models/)?(gemini-[0-9a-z.-]+)").unwrap();

    let mut last_error = String::new();
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);

    let mut i = 0;
    while i < model_list.len() {
        let current_model = model_list[i].clone();
        i += 1;

        let now = Instant::now();
        if now >= deadline {
            return Err("Gemini isteği zaman aşımına uğradı. Tekrar dene.".to_string());
        }
        let req_timeout = deadline.duration_since(now).min(Duration::from_secs(25));

        let mut body = json!({
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": gen_cfg.max_output_tokens,
                "temperature": gen_cfg.temperature
            },
            "safetySettings": [
                { "category": "HARM_CATEGORY_HARASSMENT", "threshold": "BLOCK_NONE" },
                { "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_NONE" },
                { "category": "HARM_CATEGORY_SEXUALLY_EXPLICIT", "threshold": "BLOCK_NONE" },
                { "category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": "BLOCK_NONE" }
            ]
        });

        if let Some(sys) = system_instruction {
            body["system_instruction"] = json!({ "parts": [{ "text": sys }] });
        }

        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{current_model}:generateContent"
        );

        let response = match client
            .post(&url)
            .timeout(req_timeout)
            .header("Content-Type", "application/json")
            .header("x-goog-api-key", api_key)
            .header("X-Client-Request-Id", Uuid::new_v4().to_string())
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(err) => {
                if err.is_timeout() {
                    last_error = "İstek zaman aşımına uğradı, sıradaki model deneniyor...".to_string();
                    continue;
                }
                return Err(format!("Bağlantı hatası: {err}"));
            }
        };

        let status = response.status().as_u16();
        let data: Value = response.json().await.unwrap_or_else(|_| json!({}));

        if (200..300).contains(&status) {
            if let Some(text) = extract_gemini_text(&data) {
                return Ok(AiTextResponse {
                    text,
                    model: current_model,
                });
            }
            last_error = "Gemini boş yanıt döndürdü.".to_string();
            continue;
        }

        let msg = data
            .pointer("/error/message")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| format!("Gemini API hatası ({status})"));
        last_error = msg.clone();

        if status == 429 {
            return Err(
                "Ücretsiz Gemini dakikalık/günlük kotası doldu (429). Kısa süre bekleyip tekrar dene."
                    .to_string(),
            );
        }
        if status == 400 && invalid_key_re.is_match(&msg) {
            return Err("Geçersiz Gemini API anahtarı. Anahtarını kontrol et.".to_string());
        }

        if status == 404 || status == 503 || fallback_re.is_match(&msg) {
            if let Some(caps) = suggested_model_re.captures(&msg) {
                if let Some(m) = caps.get(1) {
                    let s = m.as_str().to_string();
                    if s.contains("flash") && !model_list.iter().any(|x| x == &s) {
                        model_list.push(s);
                    }
                }
            }
            continue;
        }

        return Err(msg);
    }

    Err(if last_error.is_empty() {
        "Gemini modellerine ulaşılamadı. İnternet ve API anahtarını kontrol et.".to_string()
    } else {
        last_error
    })
}

pub async fn request_analysis(
    api_key: &str,
    model: &str,
    exams: &[ExamRecord],
    branches: &[BranchRecord],
    field: &str,
    target_rank: u64,
) -> Result<AiTextResponse, String> {
    if exams.is_empty() && branches.is_empty() {
        return Err("Analiz için en az bir deneme veya branş kaydı gerekli.".to_string());
    }
    let _guard = AnalysisGuard::acquire()?;

    let snapshot = json!({
        "exams": exams.iter().rev().take(40).collect::<Vec<_>>(),
        "branches": branches.iter().rev().take(60).collect::<Vec<_>>(),
        "targetField": field,
        "targetRank": target_rank,
    })
    .to_string();

    let user_input = format!(
        "Öğrencinin YKS (TYT, AYT ve branş) deneme kayıtları:\n{snapshot}\n\n\
         YKS Ustası olarak öğrencinin verilerine tamamen sadık kalarak (uydurma yapmadan) şu 6 başlıkta net ve uygulanabilir bir analiz yaz (toplam 300-500 kelime, tablo yok):\n\
         ## 1. YKS Ustası Özeti\n\
         ## 2. Ders Öncelik Sırası\n\
         ## 3. Hata Haritası\n\
         ## 4. 7 Günlük Kişisel Plan\n\
         ## 5. Bir Sonraki Deneme Hedefleri\n\
         ## 6. Sıralama ve Puan Yorumu"
    );

    let system_instruction = "Sen YKS Ustası isimli dobra, net ve gerçekçi bir Türk YKS çalışma koçusun. \
        Veride olmayan net, konu veya başarı uydurma. TYT ve AYT'yi karıştırma. \
        Boş motivasyon cümleleri kurma; doğrudan eksiklere, soru kotasına ve çözüm planına odaklan.";

    let contents = vec![GeminiContent {
        role: "user".to_string(),
        parts: vec![GeminiPart { text: user_input }],
    }];

    call_gemini(
        api_key,
        Some(model),
        Some(system_instruction),
        &contents,
        GenerationConfig {
            max_output_tokens: 1600,
            temperature: 0.35,
        },
        40_000,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn request_chat(
    api_key: &str,
    model: &str,
    user_message: &str,
    history: &[ChatHistoryEntry],
    exams: &[ExamRecord],
    branches: &[BranchRecord],
    field: &str,
    target_rank: u64,
) -> Result<AiTextResponse, String> {
    let trimmed = user_message.trim();
    if trimmed.is_empty() {
        return Err("Mesaj boş olamaz.".to_string());
    }

    let snapshot = json!({
        "exams": exams.iter().rev().take(20).collect::<Vec<_>>(),
        "branches": branches.iter().rev().take(40).collect::<Vec<_>>(),
        "targetField": field,
        "targetRank": target_rank,
    })
    .to_string();

    let system_instruction = format!(
        "Sen YKS Ustası isimli dobra, samimi ve gerçekçi bir YKS çalışma koçusun. \
         Öğrencinin güncel kayıtları:\n{snapshot}\n\n\
         Kurallar: Veriye sadık kal, olmayan net/konu uydurma. Kurumsal veya robotik konuşma. \
         Yanıtların 3-6 vurucu ve net cümleyi geçmesin."
    );

    let sanitized = sanitize_contents(history, trimmed);

    call_gemini(
        api_key,
        Some(model),
        Some(&system_instruction),
        &sanitized,
        GenerationConfig {
            max_output_tokens: 800,
            temperature: 0.45,
        },
        40_000,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_free_models_excludes_paid_pro_and_image() {
        let body = json!({
            "models": [
                {
                    "name": "models/gemini-3.5-flash-lite",
                    "displayName": "Gemini 3.5 Flash-Lite",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.1-pro-preview",
                    "displayName": "Gemini 3.1 Pro",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-2.5-flash-image",
                    "displayName": "Gemini 2.5 Flash Image",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-embedding-001",
                    "displayName": "Embedding",
                    "supportedGenerationMethods": ["embedContent"]
                }
            ]
        });
        let list = filter_free_models(&body);
        assert!(list.iter().any(|m| m.id == "gemini-3.5-flash-lite"));
        assert!(list.iter().any(|m| m.id == "free-flux" && m.kind == "image"));
        assert!(!list.iter().any(|m| m.id.contains("pro")));
        assert!(!list.iter().any(|m| m.id.contains("flash-image")));
        assert!(!list.iter().any(|m| m.id.contains("embedding")));
    }

    #[test]
    fn flux_cooldown_prevents_rapid_requests() {
        mark_flux_request_now();
        let remaining = flux_cooldown_remaining_secs();
        assert!(remaining > 0 && remaining <= FLUX_COOLDOWN_SECS);
    }

    #[test]
    fn sanitize_contents_merges_consecutive_roles() {
        let history = vec![
            ChatHistoryEntry { role: "assistant".into(), content: "Atılmalı".into() },
            ChatHistoryEntry { role: "user".into(), content: "Soru 1".into() },
            ChatHistoryEntry { role: "user".into(), content: "Soru 2".into() },
            ChatHistoryEntry { role: "assistant".into(), content: "Cevap 1".into() },
        ];
        let s = sanitize_contents(&history, "Son");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].parts[0].text, "Soru 1\nSoru 2");
        assert_eq!(s[2].parts[0].text, "Son");
    }

    #[test]
    fn extract_text_variants() {
        assert_eq!(
            extract_gemini_text(&json!({ "text": "  Merhaba  " })).as_deref(),
            Some("Merhaba")
        );
        assert_eq!(
            extract_gemini_text(&json!({
                "candidates": [{ "content": { "parts": [{ "text": "A" }, { "text": "B" }] } }]
            }))
            .as_deref(),
            Some("A\nB")
        );
    }
}
