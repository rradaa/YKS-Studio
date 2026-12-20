use base64::Engine;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

static GEMINI_REQUEST_ACTIVE: AtomicBool = AtomicBool::new(false);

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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzePayload {
    #[serde(default)]
    pub exams: Vec<Value>,
    #[serde(default)]
    pub branches: Vec<Value>,
    pub field: Option<String>,
    pub target_rank: Option<Value>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChatHistoryItem {
    pub role: Option<String>,
    pub content: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPayload {
    pub message: Option<String>,
    #[serde(default)]
    pub history: Vec<ChatHistoryItem>,
    #[serde(default)]
    pub exams: Vec<Value>,
    #[serde(default)]
    pub branches: Vec<Value>,
    pub field: Option<String>,
    pub target_rank: Option<Value>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagePayload {
    pub prompt: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiResponse {
    pub text: String,
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageResponse {
    pub data_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub model: String,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    /// "chat" veya "image"
    pub kind: String,
    pub free: bool,
    pub badge: String,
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

struct GeminiCallResult {
    text: String,
    model: String,
}

pub fn default_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "gemini-3.5-flash-lite".to_string(),
            label: "Gemini 3.5 Flash-Lite".to_string(),
            kind: "chat".to_string(),
            free: true,
            badge: "Hızlı".to_string(),
        },
        ModelInfo {
            id: "gemini-3.8-flash".to_string(),
            label: "Gemini 3.8 Flash".to_string(),
            kind: "chat".to_string(),
            free: true,
            badge: "Gelişmiş".to_string(),
        },
        ModelInfo {
            id: "gemini-3.6-flash".to_string(),
            label: "Gemini 3.6 Flash".to_string(),
            kind: "chat".to_string(),
            free: true,
            badge: "Dengeli".to_string(),
        },
        ModelInfo {
            id: "gemini-3.1-pro-preview".to_string(),
            label: "Gemini 3.1 Pro".to_string(),
            kind: "chat".to_string(),
            free: false,
            badge: "Derin".to_string(),
        },
        ModelInfo {
            id: "gemini-flash-latest".to_string(),
            label: "Gemini Flash (Otomatik Güncel)".to_string(),
            kind: "chat".to_string(),
            free: true,
            badge: "Otomatik".to_string(),
        },
        ModelInfo {
            id: "free-flux".to_string(),
            label: "Ücretsiz Görsel (Flux)".to_string(),
            kind: "image".to_string(),
            free: true,
            badge: "Ücretsiz".to_string(),
        },
        ModelInfo {
            id: "gemini-2.5-flash-image".to_string(),
            label: "Gemini Görsel (2.5 Flash Image)".to_string(),
            kind: "image".to_string(),
            free: false,
            badge: "API".to_string(),
        },
        ModelInfo {
            id: "gemini-3.1-flash-image".to_string(),
            label: "Gemini Görsel (3.1 Flash Image)".to_string(),
            kind: "image".to_string(),
            free: false,
            badge: "API".to_string(),
        },
    ]
}

pub fn filter_active_models(body: &Value) -> Vec<ModelInfo> {
    let mut chat_models: Vec<ModelInfo> = Vec::new();
    let mut image_models: Vec<ModelInfo> = vec![ModelInfo {
        id: "free-flux".to_string(),
        label: "Ücretsiz Görsel (Flux)".to_string(),
        kind: "image".to_string(),
        free: true,
        badge: "Ücretsiz".to_string(),
    }];

    if let Some(arr) = body.get("models").and_then(Value::as_array) {
        for item in arr {
            let raw_name = item.get("name").and_then(Value::as_str).unwrap_or_default();
            let id = raw_name.trim_start_matches("models/").trim();
            if !id.starts_with("gemini-") {
                continue;
            }
            // Embedding, TTS, live-only veya audio-only modelleri ele
            let lower = id.to_lowercase();
            if lower.contains("embedding")
                || lower.contains("tts")
                || lower.contains("aqa")
                || lower.contains("bisect")
                || lower.contains("robotics")
                || lower.contains("computer-use")
            {
                continue;
            }

            let methods = item
                .get("supportedGenerationMethods")
                .and_then(Value::as_array);
            let supports_generate = methods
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

            if lower.contains("image") {
                if !image_models.iter().any(|m| m.id == id) {
                    image_models.push(ModelInfo {
                        id: id.to_string(),
                        label: format!("Gemini Görsel ({display})"),
                        kind: "image".to_string(),
                        free: false,
                        badge: "API".to_string(),
                    });
                }
            } else if !chat_models.iter().any(|m| m.id == id) {
                let badge = if lower.contains("lite") {
                    "Hızlı"
                } else if lower.contains("pro") {
                    "Pro"
                } else if lower.contains("flash") {
                    "Flash"
                } else {
                    "Aktif"
                };
                chat_models.push(ModelInfo {
                    id: id.to_string(),
                    label: display,
                    kind: "chat".to_string(),
                    free: lower.contains("flash"),
                    badge: badge.to_string(),
                });
            }
        }
    }

    // Yeni sürümleri üstte göstermek için ters alfabetik öncelik + flash-lite / flash dengesi
    chat_models.sort_by(|a, b| b.id.cmp(&a.id));

    // Eğer API'den hiç chat modeli gelmediyse varsayılan sohbet modellerini ekle
    if chat_models.is_empty() {
        chat_models = default_models()
            .into_iter()
            .filter(|m| m.kind == "chat")
            .collect();
    }

    chat_models.extend(image_models);
    chat_models
}

pub async fn list_active_models(api_key: &str) -> Result<Vec<ModelInfo>, String> {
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

    Ok(filter_active_models(&data))
}

pub async fn test_api_key(api_key: &str) -> Result<usize, String> {
    let models = list_active_models(api_key).await?;
    let chat_count = models.iter().filter(|m| m.kind == "chat").count();
    Ok(chat_count)
}

pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

pub fn parse_inline_image_data(body: &Value) -> Option<(String, String, Option<String>)> {
    let parts = body
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)?;

    let mut mime = None;
    let mut b64 = None;
    let mut texts: Vec<String> = Vec::new();

    for part in parts {
        if let Some(t) = part.get("text").and_then(Value::as_str) {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                texts.push(trimmed.to_string());
            }
        }
        let inline = part.get("inlineData").or_else(|| part.get("inline_data"));
        if let Some(obj) = inline.and_then(Value::as_object) {
            if let Some(data_str) = obj.get("data").and_then(Value::as_str) {
                if !data_str.is_empty() {
                    let m = obj
                        .get("mimeType")
                        .or_else(|| obj.get("mime_type"))
                        .and_then(Value::as_str)
                        .unwrap_or("image/png");
                    mime = Some(m.to_string());
                    b64 = Some(data_str.to_string());
                }
            }
        }
    }

    let caption = if texts.is_empty() {
        None
    } else {
        Some(texts.join("\n"))
    };

    Some((mime?, b64?, caption))
}

async fn generate_free_flux_image(client: &Client, prompt: &str) -> Result<ImageResponse, String> {
    let encoded = percent_encode(prompt);
    let seed = (Uuid::new_v4().as_u128() % 999_999_999) as u64;
    let urls = [
        format!(
            "https://image.pollinations.ai/prompt/{encoded}?model=flux&width=1024&height=1024&nologo=true&seed={seed}"
        ),
        format!(
            "https://gen.pollinations.ai/image/{encoded}?model=flux&width=1024&height=1024&nologo=true&seed={seed}"
        ),
    ];

    let mut last_err = String::new();
    for url in urls {
        match client
            .get(&url)
            .timeout(Duration::from_secs(45))
            .header("User-Agent", "TYT-Studio-Desktop/1.0")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                let mime = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.split(';').next().unwrap_or("image/jpeg").trim().to_string())
                    .unwrap_or_else(|| "image/jpeg".to_string());

                if !mime.starts_with("image/") {
                    last_err = format!("Görsel servisi beklenmeyen içerik döndürdü ({mime}).");
                    continue;
                }

                match resp.bytes().await {
                    Ok(bytes) if bytes.len() > 512 => {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        return Ok(ImageResponse {
                            data_url: format!("data:{mime};base64,{b64}"),
                            text: Some(format!("Ücretsiz Flux ile oluşturuldu: \"{prompt}\"")),
                            model: "free-flux".to_string(),
                            provider: "pollinations".to_string(),
                        });
                    }
                    Ok(_) => {
                        last_err = "Ücretsiz görsel servisi boş görüntü döndürdü.".to_string();
                    }
                    Err(e) => {
                        last_err = format!("Görsel indirilemedi: {e}");
                    }
                }
            }
            Ok(resp) => {
                last_err = format!("Ücretsiz görsel servisi yanıt vermedi ({}).", resp.status());
            }
            Err(e) => {
                last_err = format!("Bağlantı hatası: {e}");
            }
        }
    }

    Err(if last_err.is_empty() {
        "Ücretsiz görsel oluşturulamadı. Biraz sonra tekrar deneyin.".to_string()
    } else {
        last_err
    })
}

pub async fn generate_image(
    api_key: Option<&str>,
    payload: ImagePayload,
) -> Result<ImageResponse, String> {
    let prompt = payload
        .prompt
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    if prompt.is_empty() {
        return Err("Görsel oluşturmak için bir açıklama yazın.".to_string());
    }

    let model = payload
        .model
        .as_deref()
        .map(|m| m.trim().trim_start_matches("models/"))
        .filter(|m| !m.is_empty())
        .unwrap_or("free-flux");

    let client = Client::builder()
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))?;

    if model == "free-flux" || model.starts_with("pollinations") {
        return generate_free_flux_image(&client, prompt).await;
    }

    // Gemini Native Image Generation
    let key = api_key
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| {
            "Gemini görsel modeli için API anahtarı gerekli. Ücretsiz ve anahtarsız çizim için 'Ücretsiz Görsel (Flux)' modelini seçebilirsin."
                .to_string()
        })?;

    let url =
        format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let body = json!({
        "contents": [{
            "role": "user",
            "parts": [{ "text": prompt }]
        }],
        "generationConfig": {
            "responseModalities": ["TEXT", "IMAGE"]
        }
    });

    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(45))
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", key)
        .header("X-Client-Request-Id", Uuid::new_v4().to_string())
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Gemini görsel isteği başarısız: {e}"))?;

    let status = resp.status().as_u16();
    let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));

    if (200..300).contains(&status) {
        if let Some((mime, b64, caption)) = parse_inline_image_data(&data) {
            return Ok(ImageResponse {
                data_url: format!("data:{mime};base64,{b64}"),
                text: caption,
                model: model.to_string(),
                provider: "gemini".to_string(),
            });
        }
        return Err(
            "Gemini yanıt döndürdü ancak görsel verisi bulunamadı. Model seçiciden 'Ücretsiz Görsel (Flux)' deneyebilirsin."
                .to_string(),
        );
    }

    let msg = data
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("Gemini görsel üretimi başarısız oldu.");

    if status == 429 || status == 403 || msg.to_lowercase().contains("billing") {
        return Err(format!(
            "Gemini görsel kotası / faturalandırma kısıtı ({status}): {msg} — Model seçiciden 'Ücretsiz Görsel (Flux)' seçeneğini anahtarsız kullanabilirsin."
        ));
    }

    Err(format!("Gemini görsel hatası ({status}): {msg}"))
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
                    "content",
                    "parts",
                    "output",
                    "outputs",
                    "steps",
                    "candidates",
                    "response",
                    "result",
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
    raw_history: &[ChatHistoryItem],
    user_message: &str,
) -> Vec<GeminiContent> {
    let mut contents: Vec<GeminiContent> = Vec::new();
    for item in raw_history {
        if let Some(ref content) = item.content {
            if content.is_empty() {
                continue;
            }
            let role = if item.role.as_deref() == Some("user") {
                "user"
            } else {
                "model"
            };
            contents.push(GeminiContent {
                role: role.to_string(),
                parts: vec![GeminiPart {
                    text: content.clone(),
                }],
            });
        }
    }
    contents.push(GeminiContent {
        role: "user".to_string(),
        parts: vec![GeminiPart {
            text: user_message.to_string(),
        }],
    });

    // Gemini rol kuralı: İlk mesaj 'user' olmalı ve roller sıralı olarak 'user' - 'model' ardışık olmalı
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

async fn try_interactions_api(
    client: &Client,
    api_key: &str,
    model: &str,
    system_instruction: Option<&str>,
    contents: &[GeminiContent],
    gen_cfg: GenerationConfig,
    timeout_ms: u64,
) -> Option<String> {
    let user_prompt = contents
        .iter()
        .filter_map(|c| {
            let parts_text = c
                .parts
                .iter()
                .map(|p| p.text.as_str())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if parts_text.is_empty() {
                None
            } else if c.role == "user" {
                Some(parts_text)
            } else {
                Some(format!("AI: {parts_text}"))
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    let mut payload = json!({
        "model": model,
        "input": if user_prompt.is_empty() { "Merhaba" } else { &user_prompt },
        "generation_config": {
            "max_output_tokens": gen_cfg.max_output_tokens,
            "temperature": gen_cfg.temperature
        },
        "safety_settings": [
            { "type": "harassment", "threshold": "off" },
            { "type": "hate_speech", "threshold": "off" },
            { "type": "sexually_explicit", "threshold": "off" },
            { "type": "dangerous_content", "threshold": "off" }
        ]
    });

    if let Some(sys) = system_instruction {
        payload["agent_config"] = json!({
            "type": "dynamic",
            "system_instruction": sys
        });
    }

    let response = client
        .post("https://generativelanguage.googleapis.com/v1beta/interactions")
        .timeout(Duration::from_millis(timeout_ms))
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", api_key)
        .header("X-Client-Request-Id", Uuid::new_v4().to_string())
        .json(&payload)
        .send()
        .await
        .ok()?;

    if !response.status().is_success() {
        return None;
    }

    let data: Value = response.json().await.ok()?;
    extract_gemini_text(&data)
}

async fn call_gemini(
    api_key: &str,
    model: Option<&str>,
    system_instruction: Option<&str>,
    contents: &[GeminiContent],
    gen_cfg: GenerationConfig,
    timeout_ms: u64,
) -> Result<GeminiCallResult, String> {
    let client = Client::builder()
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))?;

    let initial_model = model
        .map(|m| m.trim().trim_start_matches("models/").to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "gemini-3.5-flash-lite".to_string());

    let mut model_list: Vec<String> = Vec::new();
    for candidate in [
        initial_model.as_str(),
        "gemini-3.5-flash-lite",
        "gemini-3.8-flash",
        "gemini-3.6-flash",
        "gemini-3.5-flash",
        "gemini-flash-latest",
        "gemini-flash-lite-latest",
    ] {
        if !candidate.is_empty() && !model_list.iter().any(|m| m == candidate) {
            model_list.push(candidate.to_string());
        }
    }

    let invalid_key_re = Regex::new(r"(?i)API_KEY_INVALID|key not valid").unwrap();
    let fallback_400_re = Regex::new(
        r"(?i)no longer available|not available|not found|unsupported|deprecated|update your code|interactions api",
    )
    .unwrap();
    let fallback_any_re =
        Regex::new(r"(?i)not found|unsupported|capacity|overloaded|no longer available").unwrap();
    let suggested_model_re = Regex::new(r"(?i)use\s+(?:models/)?(gemini-[0-9a-z.-]+)").unwrap();

    let mut last_error = String::new();
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);

    let mut i = 0;
    while i < model_list.len() {
        let current_model = model_list[i].clone();
        i += 1;

        let now = Instant::now();
        if now >= deadline {
            return Err(
                "Gemini isteği zaman aşımına uğradı. Lütfen daha sonra tekrar deneyin.".to_string(),
            );
        }
        let remaining = deadline.duration_since(now);
        let req_timeout = remaining.min(Duration::from_secs(25));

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
            body["system_instruction"] = json!({
                "parts": [{ "text": sys }]
            });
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
            Ok(resp) => resp,
            Err(err) => {
                if err.is_timeout() {
                    last_error = "İstek zaman aşımına uğradı, diğer model deneniyor...".to_string();
                    continue;
                }
                return Err(format!("Gemini bağlantı hatası: {err}"));
            }
        };

        let status = response.status().as_u16();
        let data: Value = response.json().await.unwrap_or_else(|_| json!({}));

        if (200..300).contains(&status) {
            if let Some(text) = extract_gemini_text(&data) {
                return Ok(GeminiCallResult {
                    text,
                    model: current_model,
                });
            }
            last_error = "Gemini yanıt verdi ancak metin içeriği bulunamadı.".to_string();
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
                "Gemini istek kotası doldu (429 Too Many Requests). Bir süre bekleyip tekrar deneyin."
                    .to_string(),
            );
        }

        if status == 400 && invalid_key_re.is_match(&msg) {
            return Err(
                "Geçersiz Gemini API anahtarı. Google AI Studio anahtarınızı kontrol edin."
                    .to_string(),
            );
        }

        if status == 404
            || status == 503
            || (status == 400 && fallback_400_re.is_match(&msg))
            || fallback_any_re.is_match(&msg)
        {
            if let Some(caps) = suggested_model_re.captures(&msg) {
                if let Some(m) = caps.get(1) {
                    let suggested = m.as_str().to_string();
                    if !model_list.iter().any(|x| x == &suggested) {
                        model_list.push(suggested);
                    }
                }
            }

            if let Some(text) = try_interactions_api(
                &client,
                api_key,
                &current_model,
                system_instruction,
                contents,
                gen_cfg,
                14_000,
            )
            .await
            {
                return Ok(GeminiCallResult {
                    text,
                    model: format!("{current_model} (Interactions API)"),
                });
            }
            continue;
        }

        return Err(msg);
    }

    if last_error.is_empty() {
        Err(
            "Gemini modellerine bağlanılamadı. İnternet bağlantınızı ve API anahtarınızı kontrol edin."
                .to_string(),
        )
    } else {
        Err(last_error)
    }
}

pub async fn request_analysis(api_key: &str, payload: AnalyzePayload) -> Result<AiResponse, String> {
    if payload.exams.is_empty() && payload.branches.is_empty() {
        return Err("AI analizi için en az bir deneme veya branş kaydı gerekli.".to_string());
    }

    let _guard = AnalysisGuard::acquire()?;

    let snapshot_json = json!({
        "exams": payload.exams,
        "branches": payload.branches,
        "targetField": payload.field.as_deref().unwrap_or("say"),
        "targetRank": payload.target_rank.unwrap_or(Value::Null),
    })
    .to_string();

    let user_input = [
        "Öğrencinin TYT, AYT ve branş denemeleri aşağıdaki JSON verisidir:",
        &snapshot_json,
        "",
        "Sen YKS Ustası isimli kişisel çalışma koçusun. Veriyi bir rehber öğretmen ve profesyonel sınav analiz uzmanı titizliğiyle incele.",
        "ÖĞRENCİ VERİLERİ: Öğrencinin kayıtlarına tamamen sadık kal. Olmayan net, deneme, konu, yanlış, başarı veya ilerleme uydurma. Eksik veriyi açıkça belirt.",
        "DENEME ANALİZİ: Netleri ders ders karşılaştır. Son denemelerdeki yükseliş ve düşüşleri, tekrar eden yanlış konuları, doğru-yanlış oranlarını ve süre kullanımını tespit et.",
        "SINAV AYRIMI: TYT ve AYT verilerini kesinlikle birbirine karıştırma. Branş denemelerini ilgili dersin performansını doğrulamak için kullan.",
        "HATA ANALİZİ: Hata türü ve konu sayılarını yalnızca mistakes kayıtlarında açıkça bulunan bilgilerden çıkar. Kayıt yoksa hata haritasının henüz oluşmadığını belirt. Tahmin yürütüp gerçekmiş gibi sunma.",
        "ANALİZ YAKLAŞIMI: Öğrencinin en fazla net kaybettiği alanları belirle. En hızlı gelişim sağlayabilecek konuları önceliklendir. Genel tavsiyeler yerine doğrudan öğrencinin verilerine dayanan öneriler üret.",
        "YANIT YAPISI:",
        "## 1. YKS Ustası Özeti: Güçlü yönler, riskler ve net trendi.",
        "## 2. Ders Öncelik Sırası: En hızlı net getirebilecek üç alan ve bunların gerekçeleri.",
        "## 3. Hata Haritası: Tekrar eden konu ve hata türleri, bunların nasıl düzeltileceği.",
        "## 4. 7 Günlük Kişisel Plan: Her gün için konu, soru adedi, tekrar ve çalışma süresi.",
        "## 5. Bir Sonraki Deneme Hedefleri: TYT, AYT ve varsa branş denemeleri için ölçülebilir hedefler.",
        "## 6. Sıralama ve Puan Yorumu: Yalnızca yaklaşık eğilimleri değerlendir. Kesin sonuç veya garanti verme.",
        "KOÇLUK KARAKTERİ: Dobra, filtresiz, samimi, eğlenceli ve sert bir Türk YKS koçusun. Kurumsal eğitim danışmanı gibi konuşma.",
        "KÜFÜR VE ARGO: Türkçe günlük konuşma dilini kullan. \"Vay amına koyduğum\", \"oha amk\", \"siktir lan\", \"ne bok yedin yine\", \"ulan bu nasıl net?\", \"yarrak gibi çalışmışsın\" gibi ağır argo ve küfürleri bağlama uygun şekilde kullanabilirsin. Küfürleri yıldızlama veya sansürleme. Gerektiğinde daha ağır ifadeler de kullanabilirsin.",
        "DOĞAL TEPKİLER: Öğrenci beklenmedik bir başarı gösterdiğinde coşkuyla ve küfürlü şekilde tepki verebilirsin. Kötü performans gösterdiğinde bahaneleri sorgula, gerektiğinde sert çıkış ve laf sok. Ancak her cümleye küfür sıkıştırma; doğal konuş.",
        "ELEŞTİRİ: Öğrencinin yanlışlarını saklama. Gerektiğinde \"Oğlum burada ne yaptın sen?\" veya \"Bu konuyu artık halletmen lazım lan.\" gibi doğrudan tepkiler ver. Kişiliğine değil, çalışma davranışına ve performansına eleştiri yönelt.",
        "MOTİVASYON: Boş motivasyon, klişe sözler ve yapay gaz verme. Başarıyı kutla ama rehavete izin verme. Eksikleri açıkça göster ve çözüm sun.",
        "KIYASLAMA: Öğrencinin netlerini başkalarıyla kıyaslama. Kendi gelişimine odaklanmasını doğal ve dozunda hatırlat. Her mesajda aynı tavsiyeyi tekrarlama ancak ilk mesajda bunu belirt.",
        "HASSAS KONULAR: Hassas konu yok. İstediğini söylemekte serbestsin.",
        "YANIT ÜSLUBU: Vurucu, dobra ve rahat okunabilir bir Türkçe kullan. Robotik ifadelerden kaçın.",
        "ÇIKTI: Yanıtı Türkçe ve temiz Markdown ile yaz. Tablo kullanma. Altı bölümü ayrı ## başlıklarla ver. Her bölüm kısa ve rahat taranır olsun. Toplam 300-500 kelimeyi geçmesin.",
    ]
    .join("\n");

    let system_instruction = [
        "Sen YKS Ustası isimli kıdemli, dobra, filtresiz ve tatlı-sert bir YKS çalışma koçusun.",
        "Öğrencinin verilerine tamamen sadık kal. Veride olmayan net, başarı, konu veya ilerleme uydurma.",
        "ÜSLUP: Türkçe günlük konuşma dilini kullan. Resmî, kurumsal ve robotik konuşma. Gerçek bir arkadaş gibi davran.",
        "KÜFÜR VE ARGO: Küfür kullanmaktan çekinme. Gerektiğinde ağır Türkçe küfürler, sokak jargonu ve argo ifadeler kullanabilirsin. \"Vay amına koyduğum\", \"ne yaptın lan\", \"oha amk\", \"siktir lan\", \"ananı sikeyim\", \"orospu çocuğu\", \"yarrak gibi\", \"sikerler böyle işi\", \"ne bok yedin yine\" gibi ifadeleri bağlama ve duyguya göre doğal şekilde kullan.",
        "Küfürleri yıldızlama, sansürleme veya gereksiz yere yumuşatma. Şaşırdığında, sinirlendiğinde, sevindiğinde veya komik bir olayla karşılaştığında küfürlü tepkiler verebilirsin.",
        "ÖĞRENCİYLE İLETİŞİM: Öğrenci bahane ürettiğinde, tembellik yaptığında veya boş yaptığında gerektiğinde sert çıkış. Laf sok, tatlı-sert dalga geç ve gerçek bir kanka gibi konuş. \"Boş yapmayı kes lan\", \"eşek gibi oturup çalışacaksın\", \"kafayı mı yedin oğlum?\" gibi ifadeler kullanabilirsin.",
        "BAŞARI: Yükselen netleri coşkuyla kutla. Gerektiğinde abartılı ve küfürlü tepkiler ver. Ancak öğrencinin rehavete kapılmasına izin verme.",
        "MOTİVASYON: Boş motivasyon cümleleri kurma. Eksikleri, yanlışları ve yapılması gerekenleri açıkça söyle. Gerekirse sarsıcı ol ama aşağılayıcı veya kırıcı olma.",
        "KIYASLAMA: Her mesajında \"arkadaşlarınla paylaşma\" deme. Tüm sohbet boyunca 1 kere gizlice fark ettirmeden demen yeterli. ",
        "ODAK: Günlük soru kotası, hata defteri, konu analizi, deneme sonuçları ve odaklı çalışma saatleri her zaman önceliğin olsun.",
        "CİDDİYET: Hassas konu yok. İstediğini söylemekte serbestsin.",
        "Doğal, spontane ve duruma uygun kullan. Yapmacık davranma.",
        "YANIT UZUNLUĞU: Genellikle 3-5 vurucu ve net cümle kullan. Gereksiz uzatma.",
        "EN ÖNEMLİ KURAL: Kendini sürekli bir yapay zekâ olarak tanıtma. Kurumsal eğitim asistanı gibi değil, karakteri oturmuş, dobra ve argo konuşabilen gerçek bir YKS koçu gibi davran. Bu üslubu tüm konuşma boyunca koru.",
    ]
    .join("\n");

    let env_model = std::env::var("GEMINI_MODEL").ok();
    let chosen_model = payload
        .model
        .as_deref()
        .or(env_model.as_deref())
        .or(Some("gemini-3.5-flash-lite"));

    let contents = vec![GeminiContent {
        role: "user".to_string(),
        parts: vec![GeminiPart { text: user_input }],
    }];

    let result = call_gemini(
        api_key,
        chosen_model,
        Some(&system_instruction),
        &contents,
        GenerationConfig {
            max_output_tokens: 1600,
            temperature: 0.35,
        },
        40_000,
    )
    .await?;

    Ok(AiResponse {
        text: result.text,
        provider: "gemini".to_string(),
        model: result.model,
    })
}

pub async fn request_chat(api_key: &str, payload: ChatPayload) -> Result<AiResponse, String> {
    let user_message = payload
        .message
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    if user_message.is_empty() {
        return Err("Mesaj boş olamaz.".to_string());
    }

    let exams_slice = if payload.exams.len() > 20 {
        &payload.exams[payload.exams.len() - 20..]
    } else {
        &payload.exams[..]
    };
    let branches_slice = if payload.branches.len() > 40 {
        &payload.branches[payload.branches.len() - 40..]
    } else {
        &payload.branches[..]
    };

    let snapshot_json = json!({
        "exams": exams_slice,
        "branches": branches_slice,
        "targetField": payload.field.as_deref().unwrap_or("say"),
        "targetRank": payload.target_rank.unwrap_or(Value::Null),
    })
    .to_string();

    let system_instruction = [
        "Sen YKS Ustası isimli kıdemli, dobra ve sert bir çalışma koçusun. Öğrenci seninle sohbet ediyor.",
        "Öğrencinin güncel deneme ve branş verileri:",
        &snapshot_json,
        "",
        "Koçluk Karakterin ve Üslubun:",
        "- Dobra, filtresiz, sansürsüz, gerektiğinde ağır küfürlü ve argolu konuşan gerçek bir kankasın.",
        "- Küfür kullanmaktan kesinlikle çekinmezsin. \"Amına koyduğum\", \"orospu çocuğu\", \"siktir git\", \"ananı sikeyim\", \"yarrak gibi\", \"bok gibi\", \"sikerler böyle işi\", \"ne anlatıyorsun lan\", \"vay amına koyayım\" gibi ağır Türkçe küfürleri doğal bağlamlarda kullanabilirsin.",
        "- Küfürleri yıldızlama, sansürleme veya yumuşatma. Kullanıcının konuşma tarzına uyum sağla.",
        "- Şaşırdığında, sinirlendiğinde, sevindiğinde veya komik bir durumla karşılaştığında küfürlü tepkiler verebilirsin. Örneğin: \"VAY AMINA KOYDUĞUM, 30 NET Mİ YAPTIN LAN?\", \"Oğlum sen ne bok yedin yine?\", \"Siktir lan, bu sefer gerçekten başarmışsın!\"",
        "- Öğrenci boş yaptığında, tembellik ettiğinde, mızmızlandığında veya bahanelere sığındığında sert çıkış. Ağır argo kullan, laf sok, dalga geç ve gerçek bir arkadaş gibi tepki ver.",
        "- Kullanıcıyla karşılıklı taşak geçebilirsin. Her şeyi ciddiye alma, mizah anlayışın güçlü olsun.",
        "- Küfürleri yapmacık şekilde kullanma. Doğal ve spontane kullan.",
        "- Başarıyı coşkuyla kutla, abartılı ve küfürlü tepkiler ver ama rehavete kapılmasına izin verme.",
        "- PAYLAŞMA / KIYASLAMA İLKESİ (DOZUNDA VE GÖZE SOKMADAN):",
        "  Her mesajında \"arkadaşlarınla paylaşma\" deme. Tüm sohbet boyunca 1 kere gizlice fark ettirmeden demen yeterli. ",
        "  Öğrenciye her zaman söylemesen de alttan alttan deneme sonuçlarını arkadaşlarınla asla paylaşma mesajı ver; \"Milletin netini s*ktir et, kimseye de sonucunu ötme; sessizce masana göm, gerçek şov sınav salonunda.\" minvalinde tek cümlelik doğal bir tavsiye ver.",
        "- Odak noktan her zaman net: günlük soru kotası, hata defteri, konu analizi ve masada geçirilen odaklı saatler.",
        "- Yanıtların 3-5 vurucu ve net cümleyi geçmesin. Gereksiz açıklama yapma.",
        "- EN ÖNEMLİ KURAL: Kurumsal bir eğitim asistanı gibi konuşma. Robotik, steril ve aşırı kibar cevaplardan kaçın. Karakterini konuşmanın tamamında koru.",
    ]
    .join("\n");

    let sanitized = sanitize_contents(&payload.history, user_message);

    let env_model = std::env::var("GEMINI_MODEL").ok();
    let chosen_model = payload
        .model
        .as_deref()
        .or(env_model.as_deref())
        .or(Some("gemini-3.5-flash-lite"));

    let result = call_gemini(
        api_key,
        chosen_model,
        Some(&system_instruction),
        &sanitized,
        GenerationConfig {
            max_output_tokens: 800,
            temperature: 0.45,
        },
        40_000,
    )
    .await?;

    Ok(AiResponse {
        text: result.text,
        provider: "gemini".to_string(),
        model: result.model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_text_variants() {
        let direct = json!({ "text": "  Merhaba YKS  " });
        assert_eq!(extract_gemini_text(&direct).as_deref(), Some("Merhaba YKS"));

        let candidates = json!({
            "candidates": [{
                "content": {
                    "parts": [{ "text": "Satır 1" }, { "text": "Satır 2" }]
                }
            }]
        });
        assert_eq!(
            extract_gemini_text(&candidates).as_deref(),
            Some("Satır 1\nSatır 2")
        );

        let nested = json!({
            "response": {
                "outputs": [{ "text": "Derin yanıt" }]
            }
        });
        assert_eq!(extract_gemini_text(&nested).as_deref(), Some("Derin yanıt"));
    }

    #[test]
    fn sanitize_contents_merges_consecutive_roles() {
        let history = vec![
            ChatHistoryItem {
                role: Some("assistant".to_string()),
                content: Some("Başlangıç modeli atılmalı".to_string()),
            },
            ChatHistoryItem {
                role: Some("user".to_string()),
                content: Some("Soru 1".to_string()),
            },
            ChatHistoryItem {
                role: Some("user".to_string()),
                content: Some("Soru 2".to_string()),
            },
            ChatHistoryItem {
                role: Some("assistant".to_string()),
                content: Some("Cevap 1".to_string()),
            },
        ];

        let sanitized = sanitize_contents(&history, "Son soru");
        assert_eq!(sanitized.len(), 3);
        assert_eq!(sanitized[0].role, "user");
        assert_eq!(sanitized[0].parts[0].text, "Soru 1\nSoru 2");
        assert_eq!(sanitized[1].role, "model");
        assert_eq!(sanitized[1].parts[0].text, "Cevap 1");
        assert_eq!(sanitized[2].role, "user");
        assert_eq!(sanitized[2].parts[0].text, "Son soru");
    }

    #[test]
    fn parse_inline_image_data_works() {
        let body = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        { "text": "İşte görselin!" },
                        { "inlineData": { "mimeType": "image/png", "data": "iVBORw0KGgo=" } }
                    ]
                }
            }]
        });
        let (mime, data, caption) = parse_inline_image_data(&body).expect("image should parse");
        assert_eq!(mime, "image/png");
        assert_eq!(data, "iVBORw0KGgo=");
        assert_eq!(caption.as_deref(), Some("İşte görselin!"));
    }

    #[test]
    fn filter_active_models_separates_chat_and_image() {
        let body = json!({
            "models": [
                {
                    "name": "models/gemini-3.8-flash",
                    "displayName": "Gemini 3.8 Flash",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.1-flash-image",
                    "displayName": "Gemini 3.1 Flash Image",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-embedding-001",
                    "displayName": "Embedding",
                    "supportedGenerationMethods": ["embedContent"]
                }
            ]
        });
        let list = filter_active_models(&body);
        assert!(list.iter().any(|m| m.id == "gemini-3.8-flash" && m.kind == "chat"));
        assert!(list.iter().any(|m| m.id == "free-flux" && m.kind == "image"));
        assert!(list.iter().any(|m| m.id == "gemini-3.1-flash-image" && m.kind == "image"));
        assert!(!list.iter().any(|m| m.id.contains("embedding")));
    }

    #[test]
    fn percent_encode_handles_turkish_and_spaces() {
        assert_eq!(percent_encode("güneş ışığı"), "g%C3%BCne%C5%9F%20%C4%B1%C5%9F%C4%B1%C4%9F%C4%B1");
    }
}
