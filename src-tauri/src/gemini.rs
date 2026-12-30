use base64::Engine;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const DEFAULT_GEMINI_MODEL: &str = "gemini-flash-lite-latest";
pub const FALLBACK_GEMINI_MODEL: &str = "gemini-flash-latest";
pub const DEFAULT_POLLINATIONS_MODEL_NAME: &str = "sana";
pub const DEFAULT_POLLINATIONS_IMAGE_MODEL: &str = "pollinations:sana";
const DEFAULT_POLLINATIONS_WAIT_SECS: u64 = 45;
const MAX_POLLINATIONS_WAIT_SECS: u64 = 300;
const USER_AGENT: &str = concat!("YKS-Studio/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Copy)]
struct CooldownState {
    until: Instant,
    total_secs: u64,
}

static POLLINATIONS_COOLDOWN: Mutex<Option<CooldownState>> = Mutex::new(None);
static POLLINATIONS_COOLDOWN_GEN: AtomicU64 = AtomicU64::new(0);
const MAX_POLLINATIONS_IMAGE_BYTES: usize = 25 * 1024 * 1024;
static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();
static INVALID_KEY_RE: OnceLock<Regex> = OnceLock::new();
static MENTIONS_INTERACTIONS_RE: OnceLock<Regex> = OnceLock::new();
static SUGGESTED_MODEL_RE: OnceLock<Regex> = OnceLock::new();
static RETRY_AFTER_TEXT_RE: OnceLock<Regex> = OnceLock::new();

fn http_client() -> Result<&'static Client, String> {
    if let Some(client) = HTTP_CLIENT.get() {
        return Ok(client);
    }
    let client = Client::builder()
        .gzip(true)
        .connect_timeout(Duration::from_secs(10))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(4)
        .tcp_keepalive(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))?;
    Ok(HTTP_CLIENT.get_or_init(|| client))
}

fn invalid_key_re() -> &'static Regex {
    INVALID_KEY_RE.get_or_init(|| Regex::new(r"(?i)API_KEY_INVALID|key not valid").unwrap())
}

fn mentions_interactions_re() -> &'static Regex {
    MENTIONS_INTERACTIONS_RE.get_or_init(|| Regex::new(r"(?i)interactions api").unwrap())
}

fn suggested_model_re() -> &'static Regex {
    SUGGESTED_MODEL_RE
        .get_or_init(|| Regex::new(r"(?i)use\s+(?:models/)?(gemini-[0-9a-z.-]+)").unwrap())
}

fn retry_after_text_re() -> &'static Regex {
    RETRY_AFTER_TEXT_RE
        .get_or_init(|| Regex::new(r"(?i)retry\s+after\s+(\d+)\s*s?").unwrap())
}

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
    #[serde(default)]
    pub translate_to_en: Option<bool>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translated_prompt: Option<String>,
    #[serde(default)]
    pub cooldown_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageCooldownResponse {
    pub remaining_secs: u64,
    pub total_secs: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancePromptPayload {
    pub prompt: Option<String>,
    #[serde(default)]
    pub translate_to_en: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancePromptResponse {
    pub text: String,
    pub original: String,
    pub enhanced: bool,
    pub used_ai: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslateResponse {
    pub text: String,
    pub original: String,
    pub translated: bool,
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

pub fn pretty_pollinations_model_name(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "sana" => "Sana".to_string(),
        "flux" => "FLUX".to_string(),
        "turbo" => "Turbo".to_string(),
        "zimage" | "z-image" | "z-image-turbo" => "Z-Image Turbo".to_string(),
        "klein" | "flux-klein" => "FLUX Klein".to_string(),
        "kontext" => "FLUX Kontext".to_string(),
        _ => {
            let base = trimmed.rsplit('/').next().unwrap_or(trimmed);
            let words: Vec<String> = base
                .split(['-', '_'])
                .filter(|w| !w.is_empty())
                .map(|w| {
                    let mut chars = w.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    }
                })
                .collect();
            if words.is_empty() {
                "Pollinations".to_string()
            } else {
                words.join(" ")
            }
        }
    }
}

pub fn pollinations_model_to_info(raw: &str) -> ModelInfo {
    let clean = raw.trim();
    ModelInfo {
        id: format!("pollinations:{clean}"),
        label: format!("{} (Pollinations · Ücretsiz)", pretty_pollinations_model_name(clean)),
        kind: "image".to_string(),
        free: true,
        badge: "Ücretsiz · Anahtarsız".to_string(),
    }
}

pub fn parse_pollinations_models_json(body: &Value) -> Vec<String> {
    let Some(arr) = body.as_array() else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for item in arr {
        if item.is_object() {
            if item.get("paid_only").and_then(Value::as_bool) == Some(true)
                || item.get("paidOnly").and_then(Value::as_bool) == Some(true)
            {
                continue;
            }
            if let Some(tier) = item.get("tier").and_then(Value::as_str).map(str::trim) {
                if !tier.is_empty()
                    && !tier.eq_ignore_ascii_case("anonymous")
                    && !tier.eq_ignore_ascii_case("free")
                {
                    continue;
                }
            }
        }
        let name_opt = item
            .as_str()
            .or_else(|| item.get("name").and_then(Value::as_str))
            .or_else(|| item.get("id").and_then(Value::as_str));
        let Some(raw) = name_opt else { continue };
        let clean = raw.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        {
            continue;
        }
        if !out.iter().any(|existing| existing.eq_ignore_ascii_case(clean)) {
            out.push(clean.to_string());
        }
    }
    out
}

pub fn resolve_pollinations_model(model: &str) -> Option<(String, String)> {
    let trimmed = model.trim();
    if trimmed == "free-flux"
        || trimmed == "free-sana"
        || trimmed == "pollinations"
        || trimmed == "pollinations:"
    {
        return Some((
            DEFAULT_POLLINATIONS_MODEL_NAME.to_string(),
            DEFAULT_POLLINATIONS_IMAGE_MODEL.to_string(),
        ));
    }
    if let Some(rest) = trimmed.strip_prefix("pollinations:") {
        let clean = rest.trim();
        if !clean.is_empty()
            && clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        {
            return Some((clean.to_string(), format!("pollinations:{clean}")));
        }
        return Some((
            DEFAULT_POLLINATIONS_MODEL_NAME.to_string(),
            DEFAULT_POLLINATIONS_IMAGE_MODEL.to_string(),
        ));
    }
    None
}

pub fn default_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: DEFAULT_GEMINI_MODEL.to_string(),
            label: "Gemini".to_string(),
            kind: "chat".to_string(),
            free: true,
            badge: "Ücretsiz".to_string(),
        },
        pollinations_model_to_info(DEFAULT_POLLINATIONS_MODEL_NAME),
    ]
}

fn free_image_models() -> Vec<ModelInfo> {
    vec![pollinations_model_to_info(DEFAULT_POLLINATIONS_MODEL_NAME)]
}

pub async fn fetch_free_pollinations_models() -> (Vec<ModelInfo>, bool) {
    let Ok(client) = http_client() else {
        return (free_image_models(), false);
    };
    let resp = match client
        .get("https://image.pollinations.ai/models")
        .timeout(Duration::from_secs(6))
        .header("User-Agent", USER_AGENT)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        _ => return (free_image_models(), false),
    };
    let Ok(body) = resp.json::<Value>().await else {
        return (free_image_models(), false);
    };
    let names = parse_pollinations_models_json(&body);
    if names.is_empty() {
        return (free_image_models(), false);
    }
    let models = names
        .into_iter()
        .map(|name| pollinations_model_to_info(&name))
        .collect();
    (models, true)
}

pub fn count_active_chat_models(body: &Value) -> usize {
    let Some(arr) = body.get("models").and_then(Value::as_array) else {
        return 0;
    };
    let mut seen: Vec<String> = Vec::new();
    for item in arr {
        let raw_name = item.get("name").and_then(Value::as_str).unwrap_or_default();
        let id = raw_name.trim_start_matches("models/").trim();
        if !id.starts_with("gemini-") {
            continue;
        }
        let lower = id.to_lowercase();
        // Omni ve sohbet dışı modelleri dışarıda bırak
        if !lower.contains("flash")
            || lower.contains("omni")
            || lower.contains("image")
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
        if supports_generate && !seen.iter().any(|s| s == id) {
            seen.push(id.to_string());
        }
    }
    seen.len()
}

#[allow(dead_code)]
pub fn filter_active_models(body: &Value) -> Vec<ModelInfo> {
    // Kullanıcıya her zaman tek bir "Gemini" sohbet seçeneği gösterilir;
    // arka planda önce flash-lite-latest, hata verirse flash-latest denenir.
    let _active_count = count_active_chat_models(body);
    let mut models = vec![ModelInfo {
        id: DEFAULT_GEMINI_MODEL.to_string(),
        label: "Gemini".to_string(),
        kind: "chat".to_string(),
        free: true,
        badge: "Ücretsiz".to_string(),
    }];
    models.extend(free_image_models());
    models
}

async fn fetch_active_models_body(api_key: &str) -> Result<Value, String> {
    let client = http_client()?;

    let resp = client
        .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=100")
        .timeout(Duration::from_secs(12))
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

    Ok(data)
}

pub async fn list_active_models(api_key: Option<&str>) -> Result<(Vec<ModelInfo>, bool), String> {
    // Pollinations ve Gemini model keşfini paralel çalıştır
    let pol_task = tokio::spawn(fetch_free_pollinations_models());
    let mut gemini_live = false;
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        if let Ok(data) = fetch_active_models_body(key).await {
            let _ = count_active_chat_models(&data);
            gemini_live = true;
        }
    }
    let (pollinations_models, pol_live) = pol_task
        .await
        .unwrap_or_else(|_| (free_image_models(), false));

    let mut models = vec![ModelInfo {
        id: DEFAULT_GEMINI_MODEL.to_string(),
        label: "Gemini".to_string(),
        kind: "chat".to_string(),
        free: true,
        badge: "Ücretsiz".to_string(),
    }];
    models.extend(pollinations_models);
    Ok((models, gemini_live || pol_live))
}

fn sanitize_gemini_model(raw: &str) -> Option<String> {
    let s = raw
        .trim()
        .strip_prefix("models/")
        .unwrap_or_else(|| raw.trim())
        .trim()
        .trim_end_matches('.');
    if s.is_empty() || s.len() > 80 {
        return None;
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        Some(s.to_string())
    } else {
        None
    }
}

pub async fn test_api_key(api_key: &str) -> Result<usize, String> {
    let data = fetch_active_models_body(api_key.trim()).await?;
    Ok(count_active_chat_models(&data))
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

pub fn flux_cooldown_remaining_secs() -> u64 {
    let mut guard = POLLINATIONS_COOLDOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(state) = *guard {
        let now = Instant::now();
        if state.until > now {
            let rem = state.until.duration_since(now);
            let secs = rem.as_secs() + u64::from(rem.subsec_nanos() > 0);
            return secs.max(1);
        }
        *guard = None;
    }
    0
}

pub fn image_cooldown_info() -> ImageCooldownResponse {
    let mut guard = POLLINATIONS_COOLDOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(state) = *guard {
        let now = Instant::now();
        if state.until > now {
            let rem = state.until.duration_since(now);
            let secs = (rem.as_secs() + u64::from(rem.subsec_nanos() > 0)).max(1);
            return ImageCooldownResponse {
                remaining_secs: secs,
                total_secs: state.total_secs,
            };
        }
        *guard = None;
    }
    ImageCooldownResponse {
        remaining_secs: 0,
        total_secs: 0,
    }
}

fn set_pollinations_cooldown(secs: u64) -> u64 {
    let clamped = secs.clamp(1, MAX_POLLINATIONS_WAIT_SECS);
    POLLINATIONS_COOLDOWN_GEN.fetch_add(1, Ordering::AcqRel);
    let mut guard = POLLINATIONS_COOLDOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = Some(CooldownState {
        until: Instant::now() + Duration::from_secs(clamped),
        total_secs: clamped,
    });
    clamped
}

#[cfg(test)]
fn clear_pollinations_cooldown() {
    let gen = POLLINATIONS_COOLDOWN_GEN.load(Ordering::Acquire);
    clear_pollinations_cooldown_if_unchanged(gen);
}

fn clear_pollinations_cooldown_if_unchanged(expected_gen: u64) {
    if POLLINATIONS_COOLDOWN_GEN.load(Ordering::Acquire) != expected_gen {
        return;
    }
    let mut guard = POLLINATIONS_COOLDOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if POLLINATIONS_COOLDOWN_GEN.load(Ordering::Acquire) == expected_gen {
        *guard = None;
    }
}

pub fn parse_retry_after_secs(retry_after_header: Option<&str>, body: &str) -> Option<u64> {
    if let Some(raw) = retry_after_header.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(secs) = raw.parse::<u64>() {
            return Some(secs.clamp(1, MAX_POLLINATIONS_WAIT_SECS));
        }
        if let Ok(secs_f) = raw.parse::<f64>() {
            if secs_f.is_finite() && secs_f >= 0.0 {
                return Some((secs_f.ceil() as u64).clamp(1, MAX_POLLINATIONS_WAIT_SECS));
            }
        }
    }

    if let Ok(v) = serde_json::from_str::<Value>(body) {
        for ptr in ["/error/retry_after", "/error/retryAfter", "/retry_after", "/retryAfter"] {
            if let Some(n) = v.pointer(ptr).and_then(Value::as_u64) {
                return Some(n.clamp(1, MAX_POLLINATIONS_WAIT_SECS));
            }
            if let Some(f) = v.pointer(ptr).and_then(Value::as_f64) {
                if f.is_finite() && f >= 0.0 {
                    return Some((f.ceil() as u64).clamp(1, MAX_POLLINATIONS_WAIT_SECS));
                }
            }
        }
    }

    if let Some(caps) = retry_after_text_re().captures(body) {
        if let Some(m) = caps.get(1) {
            if let Ok(secs) = m.as_str().parse::<u64>() {
                return Some(secs.clamp(1, MAX_POLLINATIONS_WAIT_SECS));
            }
        }
    }

    None
}

pub fn is_pollinations_rate_limit(
    status: u16,
    retry_after_header: Option<&str>,
    body: &str,
) -> bool {
    if status == 429 {
        return true;
    }
    if status == 402 || status == 503 {
        if retry_after_header
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some()
        {
            return true;
        }
        let lower = body.to_ascii_lowercase();
        if lower.contains("free_limit")
            || lower.contains("retry after")
            || lower.contains("rate limit")
        {
            return true;
        }
    }
    false
}

async fn generate_pollinations_image(
    client: &Client,
    prompt: &str,
    model_param: &str,
    response_model_id: &str,
    label: &str,
) -> Result<ImageResponse, String> {
    let wait = flux_cooldown_remaining_secs();
    if wait > 0 {
        return Err(format!(
            "Ücretsiz görsel servisi ({label}) bekleme süresi aktif. Yeni görsel için {wait} saniye bekle."
        ));
    }

    let encoded = percent_encode(prompt);
    let seed = (Uuid::new_v4().as_u128() % 999_999_999) as u64;
    let model_q = percent_encode(model_param);
    let url = format!(
        "https://image.pollinations.ai/prompt/{encoded}?model={model_q}&nologo=true&seed={seed}"
    );

    const MAX_ATTEMPTS: usize = 2;
    for attempt in 0..MAX_ATTEMPTS {
        let gen_before = POLLINATIONS_COOLDOWN_GEN.load(Ordering::Acquire);
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(50))
            .header("User-Agent", USER_AGENT)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    "Ücretsiz görsel servisi 50 saniyede yanıt vermedi (zaman aşımı). Daha kısa bir prompt deneyip tekrar gönderebilirsin.".to_string()
                } else {
                    "Ücretsiz görsel servisine şu an ulaşılamıyor. İnternet bağlantını kontrol edip tekrar dene.".to_string()
                }
            })?;

        let status = resp.status().as_u16();
        let retry_after_hdr = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let model_used_hdr = resp
            .headers()
            .get("x-model-used")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if status == 429 || status == 402 || status == 503 {
            let body_text = resp.text().await.unwrap_or_default();
            if is_pollinations_rate_limit(status, retry_after_hdr.as_deref(), &body_text) {
                let raw_wait = parse_retry_after_secs(retry_after_hdr.as_deref(), &body_text)
                    .unwrap_or(if status == 503 {
                        10
                    } else {
                        DEFAULT_POLLINATIONS_WAIT_SECS
                    });
                let applied_wait = set_pollinations_cooldown(raw_wait);
                let reason = if status == 503 {
                    "geçici olarak yoğun (HTTP 503)"
                } else {
                    "bekleme süresi bildirdi"
                };
                return Err(format!(
                    "Ücretsiz görsel servisi ({label}) {reason}. Yeni görsel için {applied_wait} saniye bekle."
                ));
            }
            if status == 503 {
                if attempt + 1 < MAX_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(2000)).await;
                    continue;
                }
                return Err(format!(
                    "Ücretsiz görsel servisi ({label}) geçici olarak yoğun veya bakımda (HTTP 503). Biraz bekleyip tekrar dene."
                ));
            }
            return Err(format!(
                "Ücretsiz görsel servisi ({label}) şu an erişim/kota sınırı uyguluyor (HTTP {status}). Bir süre sonra tekrar dene."
            ));
        }

        if status == 401 {
            return Err(format!(
                "Ücretsiz görsel servisi ({label}) bu model için API anahtarı istiyor (HTTP 401). Ücretsiz anahtarsız bir model seçebilirsin."
            ));
        }

        if matches!(status, 502 | 504) && attempt + 1 < MAX_ATTEMPTS {
            tokio::time::sleep(Duration::from_millis(2000)).await;
            continue;
        }

        if status >= 500 {
            return Err(format!(
                "Ücretsiz görsel servisi ({label}) geçici olarak yoğun veya bakımda (HTTP {status}). Biraz bekleyip tekrar dene."
            ));
        }

        if !resp.status().is_success() {
            return Err(format!(
                "Görsel oluşturulamadı (HTTP {status}). Promptu sadeleştirip tekrar deneyebilirsin."
            ));
        }

        let mime = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.split(';').next().unwrap_or("image/jpeg").trim().to_string())
            .unwrap_or_else(|| "image/jpeg".to_string());

        if !mime.starts_with("image/") {
            return Err(format!(
                "Ücretsiz görsel servisi ({label}) görsel yerine beklenmeyen bir yanıt döndürdü ({mime}). Biraz bekleyip tekrar dene."
            ));
        }

        if let Some(cl) = resp.content_length() {
            if cl > MAX_POLLINATIONS_IMAGE_BYTES as u64 {
                return Err("Ücretsiz görsel servisi beklenenden çok büyük bir yanıt döndürdü.".to_string());
            }
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Görsel indirilemedi: {e}"))?;
        if bytes.len() > MAX_POLLINATIONS_IMAGE_BYTES {
            return Err("Ücretsiz görsel servisi beklenenden çok büyük bir görüntü döndürdü.".to_string());
        }
        if bytes.len() <= 512 {
            return Err("Ücretsiz görsel servisi boş veya eksik görüntü döndürdü. Biraz bekleyip tekrar dene.".to_string());
        }

        // Başarılı yanıtta bekleme süresi başlatma; yalnızca sunucu bekleme döndürürse başlar.
        clear_pollinations_cooldown_if_unchanged(gen_before);

        let used_label = model_used_hdr
            .as_deref()
            .map(|m| format!("Pollinations · {}", pretty_pollinations_model_name(m)))
            .unwrap_or_else(|| label.to_string());

        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Ok(ImageResponse {
            data_url: format!("data:{mime};base64,{b64}"),
            text: Some(format!("Ücretsiz {used_label} ile oluşturuldu: \"{prompt}\"")),
            model: response_model_id.to_string(),
            provider: "pollinations".to_string(),
            translated_prompt: None,
            cooldown_secs: 0,
        });
    }

    Err(format!(
        "Ücretsiz görsel servisi ({label}) geçici olarak yanıt veremedi. Biraz bekleyip tekrar dene."
    ))
}

const TRANSLATE_BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn parse_google_translate_response(v: &Value) -> Option<String> {
    let arr = v.as_array()?;
    let first = arr.first()?;

    // Shape 1: clients5.google.com -> ["Hello"] or ["Part 1", "Part 2"]
    if first.is_string() {
        let joined: String = arr
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("");
        let trimmed = joined.trim();
        return if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }

    // Shape 2: clients5.google.com with sl=auto -> [["Hello", "tr"]]
    if let Some(inner) = first.as_array() {
        if inner.first().and_then(Value::as_str).is_some() {
            let joined: String = arr
                .iter()
                .filter_map(|seg| seg.get(0).and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("");
            let trimmed = joined.trim();
            return if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }

        // Shape 3: translate.googleapis.com gtx -> [[["Hello ", "Merhaba ", ...], ...]]
        let mut out = String::new();
        for seg in inner {
            if let Some(part) = seg.get(0).and_then(Value::as_str) {
                out.push_str(part);
            }
        }
        let trimmed = out.trim();
        return if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }

    None
}

async fn translate_prompt_to_english(client: &Client, text: &str) -> Option<String> {
    // Primary: clients5.google.com (reliable, keyless)
    if let Ok(resp) = client
        .get("https://clients5.google.com/translate_a/t")
        .query(&[
            ("client", "dict-chrome-ex"),
            ("sl", "tr"),
            ("tl", "en"),
            ("q", text),
        ])
        .timeout(Duration::from_secs(8))
        .header("User-Agent", TRANSLATE_BROWSER_UA)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(tr) = parse_google_translate_response(&json) {
                    return Some(tr);
                }
            }
        }
    }

    // Fallback 1: translate.googleapis.com gtx
    if let Ok(resp) = client
        .get("https://translate.googleapis.com/translate_a/single")
        .query(&[
            ("client", "gtx"),
            ("sl", "tr"),
            ("tl", "en"),
            ("dt", "t"),
            ("q", text),
        ])
        .timeout(Duration::from_secs(8))
        .header("User-Agent", TRANSLATE_BROWSER_UA)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(tr) = parse_google_translate_response(&json) {
                    return Some(tr);
                }
            }
        }
    }

    // Fallback 2: MyMemory public API
    if let Ok(resp) = client
        .get("https://api.mymemory.translated.net/get")
        .query(&[("q", text), ("langpair", "tr|en")])
        .timeout(Duration::from_secs(8))
        .header("User-Agent", TRANSLATE_BROWSER_UA)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                let status_ok = json
                    .get("responseStatus")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok())))
                    .unwrap_or(200)
                    == 200;
                if status_ok {
                    if let Some(tr) = json
                        .pointer("/responseData/translatedText")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| {
                            !s.is_empty()
                                && !s.eq_ignore_ascii_case(text)
                                && !s.to_ascii_uppercase().starts_with("MYMEMORY WARNING")
                        })
                    {
                        return Some(tr.to_string());
                    }
                }
            }
        }
    }

    None
}

fn fallback_enhance_prompt(raw: &str, in_english: bool) -> String {
    let base = raw.trim().trim_end_matches(&['.', ','][..]).trim();
    if base.is_empty() {
        return String::new();
    }
    let lower = base.to_lowercase();
    let suffix = if in_english {
        let has_lighting = ["light", "lighting", "sunset", "neon", "glow", "shadow"]
            .iter()
            .any(|k| lower.contains(k));
        let has_comp = ["composition", "framing", "depth of field", "close-up", "wide shot"]
            .iter()
            .any(|k| lower.contains(k));
        let mut extras = Vec::new();
        if !has_lighting {
            extras.push("soft natural cinematic lighting");
        }
        if !has_comp {
            extras.push("balanced composition, shallow depth of field");
        }
        extras.push("rich textures, ultra detailed, crisp focus, high resolution");
        extras.join(", ")
    } else {
        let has_lighting = ["ışık", "isik", "aydınlatma", "gün batımı", "lamba", "neon"]
            .iter()
            .any(|k| lower.contains(k));
        let has_comp = ["kompozisyon", "kadraj", "alan derinliği", "yakın çekim"]
            .iter()
            .any(|k| lower.contains(k));
        let mut extras = Vec::new();
        if !has_lighting {
            extras.push("yumuşak sinematik doğal aydınlatma");
        }
        if !has_comp {
            extras.push("dengeli kompozisyon, hafif alan derinliği");
        }
        extras.push("zengin doku, yüksek detay, net odak");
        extras.join(", ")
    };
    format!("{base}, {suffix}")
}

fn clean_enhanced_prompt(text: &str) -> String {
    let trimmed = text.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| trimmed.strip_prefix('“').and_then(|s| s.strip_suffix('”')))
        .unwrap_or(trimmed);
    unquoted
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub async fn enhance_prompt(
    api_key: Option<&str>,
    text: &str,
    translate_to_en: bool,
) -> Result<EnhancePromptResponse, String> {
    let original = text.trim();
    if original.is_empty() {
        return Err("Zenginleştirmek için önce kısa bir görsel açıklaması yaz.".to_string());
    }

    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        let system = if translate_to_en {
            "You are an expert AI image generation prompt engineer. Transform the user's short Turkish or English idea into ONE concise, vivid, high-detail English image prompt (35-70 words). Preserve the user's exact subject and intent. Add specific lighting, composition, color palette, mood, material/texture details, and camera or artistic style. Output ONLY the final prompt text with no quotes, labels, bullet points, or explanations."
        } else {
            "Sen uzman bir görsel üretim prompt mühendisisin. Kullanıcının kısa isteğini koruyarak onu TEK PARAGRAF halinde canlı, detaylı ve estetik bir Türkçe görsel üretim promptuna dönüştür (35-65 kelime). Işık, kompozisyon, renk paleti, atmosfer, doku ve stil detayları ekle. YALNIZCA son prompt metnini yaz; tırnak işareti, başlık, madde işareti veya açıklama ekleme."
        };
        let contents = vec![GeminiContent {
            role: "user".to_string(),
            parts: vec![GeminiPart {
                text: original.to_string(),
            }],
        }];
        let cfg = GenerationConfig {
            max_output_tokens: 220,
            temperature: 0.7,
        };
        if let Ok(res) = call_gemini(key, Some(DEFAULT_GEMINI_MODEL), Some(system), &contents, cfg, 15_000).await {
            let cleaned = clean_enhanced_prompt(&res.text);
            if !cleaned.is_empty() && !cleaned.eq_ignore_ascii_case(original) {
                return Ok(EnhancePromptResponse {
                    text: cleaned,
                    original: original.to_string(),
                    enhanced: true,
                    used_ai: true,
                });
            }
        }
    }

    let mut base = original.to_string();
    let mut is_english = false;
    if translate_to_en {
        if let Ok(client) = http_client() {
            if let Some(tr) = translate_prompt_to_english(client, original).await {
                if !tr.trim().is_empty() {
                    base = tr;
                    is_english = true;
                }
            }
        }
    }
    let enhanced = fallback_enhance_prompt(&base, is_english);
    Ok(EnhancePromptResponse {
        text: enhanced,
        original: original.to_string(),
        enhanced: true,
        used_ai: false,
    })
}

pub async fn translate_to_english(text: &str) -> Result<TranslateResponse, String> {
    let original = text.trim();
    if original.is_empty() {
        return Ok(TranslateResponse {
            text: String::new(),
            original: String::new(),
            translated: false,
        });
    }
    let client = http_client()?;
    if let Some(tr) = translate_prompt_to_english(client, original).await {
        let changed = !tr.eq_ignore_ascii_case(original);
        return Ok(TranslateResponse {
            text: tr,
            original: original.to_string(),
            translated: changed,
        });
    }
    Ok(TranslateResponse {
        text: original.to_string(),
        original: original.to_string(),
        translated: false,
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
        .unwrap_or(DEFAULT_POLLINATIONS_IMAGE_MODEL);

    let client = http_client()?;

    let mut translated_out: Option<String> = None;
    let effective_prompt: String = if payload.translate_to_en.unwrap_or(false) {
        if let Some(tr) = translate_prompt_to_english(client, prompt).await {
            if !tr.eq_ignore_ascii_case(prompt) {
                translated_out = Some(tr.clone());
            }
            tr
        } else {
            prompt.to_string()
        }
    } else {
        prompt.to_string()
    };

    if let Some((model_param, response_model_id)) = resolve_pollinations_model(model) {
        let label = format!("Pollinations · {}", pretty_pollinations_model_name(&model_param));
        let mut res = generate_pollinations_image(
            client,
            &effective_prompt,
            &model_param,
            &response_model_id,
            &label,
        )
        .await?;
        res.translated_prompt = translated_out;
        return Ok(res);
    }

    // Gemini Native Image Generation
    let key = api_key
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .ok_or_else(|| {
            "Gemini görsel modeli için API anahtarı gerekli. Ücretsiz ve anahtarsız çizim için 'Ücretsiz Görsel (Pollinations)' modelini seçebilirsin."
                .to_string()
        })?;

    let safe_model = sanitize_gemini_model(model)
        .ok_or_else(|| "Geçersiz Gemini görsel model adı.".to_string())?;
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{safe_model}:generateContent"
    );
    let body = json!({
        "contents": [{
            "role": "user",
            "parts": [{ "text": effective_prompt }]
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
                translated_prompt: translated_out,
                cooldown_secs: 0,
            });
        }
        return Err(
            "Gemini yanıt döndürdü ancak görsel verisi bulunamadı. Model seçiciden 'Ücretsiz Görsel (Pollinations)' deneyebilirsin."
                .to_string(),
        );
    }

    let msg = data
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("Gemini görsel üretimi başarısız oldu.");

    if status == 429 || status == 403 || msg.to_lowercase().contains("billing") {
        return Err(format!(
            "Gemini görsel kotası / faturalandırma kısıtı ({status}): {msg} — Model seçiciden 'Ücretsiz Görsel (Pollinations)' seçeneğini anahtarsız kullanabilirsin."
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
        .header("x-goog-api-key", api_key.trim())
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

pub fn build_model_order(requested: Option<&str>) -> Vec<String> {
    let cleaned = requested.and_then(sanitize_gemini_model);

    let mut order: Vec<String> = Vec::new();
    if let Some(m) = cleaned {
        let lower = m.to_lowercase();
        let is_legacy_or_alias = lower == "gemini"
            || lower.contains("omni")
            || lower.starts_with("gemini-1.")
            || lower.starts_with("gemini-2.")
            || lower.starts_with("gemini-3.")
            || lower == DEFAULT_GEMINI_MODEL
            || lower == FALLBACK_GEMINI_MODEL;
        if !is_legacy_or_alias {
            order.push(m);
        }
    }

    for candidate in [DEFAULT_GEMINI_MODEL, FALLBACK_GEMINI_MODEL] {
        if !order.iter().any(|x| x == candidate) {
            order.push(candidate.to_string());
        }
    }

    order
}

async fn call_gemini(
    api_key: &str,
    model: Option<&str>,
    system_instruction: Option<&str>,
    contents: &[GeminiContent],
    gen_cfg: GenerationConfig,
    timeout_ms: u64,
) -> Result<GeminiCallResult, String> {
    let api_key = api_key.trim();
    let client = http_client()?;

    let mut model_list = build_model_order(model);

    let invalid_key_re = invalid_key_re();
    let mentions_interactions_re = mentions_interactions_re();
    let suggested_model_re = suggested_model_re();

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
                    if i < model_list.len() {
                        last_error = "İstek zaman aşımına uğradı, diğer model deneniyor...".to_string();
                        continue;
                    }
                    last_error = "İstek zaman aşımına uğradı. Lütfen internet bağlantını kontrol edip tekrar dene.".to_string();
                    return Err(last_error);
                }
                last_error = format!("Gemini bağlantı hatası: {err}");
                if i < model_list.len() {
                    continue;
                }
                return Err(last_error);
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

        if (status == 400 && invalid_key_re.is_match(&msg)) || status == 401 {
            return Err(
                "Geçersiz veya yetkisiz Gemini API anahtarı. Google AI Studio anahtarınızı kontrol edin."
                    .to_string(),
            );
        }
        if status == 403 {
            return Err(format!(
                "Gemini erişim/yetki hatası (403): {msg}"
            ));
        }

        // Eğer API başka bir (omni olmayan) model önerdiyse sona ekle
        if let Some(caps) = suggested_model_re.captures(&msg) {
            if let Some(m) = caps.get(1) {
                if let Some(suggested) = sanitize_gemini_model(m.as_str()) {
                    if !suggested.to_lowercase().contains("omni")
                        && !model_list.iter().any(|x| x == &suggested)
                    {
                        model_list.push(suggested);
                    }
                }
            }
        }

        // İlk model (gemini-flash-lite-latest) hata verirse sıradaki modele (gemini-flash-latest) geç
        if i < model_list.len() {
            continue;
        }

        if mentions_interactions_re.is_match(&msg) {
            let left = deadline.saturating_duration_since(Instant::now());
            let inter_ms = (left.as_millis() as u64).min(10_000);
            if inter_ms >= 1_000 {
                if let Some(text) = try_interactions_api(
                    client,
                    api_key,
                    &current_model,
                    system_instruction,
                    contents,
                    gen_cfg,
                    inter_ms,
                )
                .await
                {
                    return Ok(GeminiCallResult {
                        text,
                        model: format!("{current_model} (Interactions API)"),
                    });
                }
            }
        }

        if status == 429 {
            return Err(
                "Gemini istek kotası doldu (429 Too Many Requests). Bir süre bekleyip tekrar deneyin."
                    .to_string(),
            );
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

    let exams_slice = if payload.exams.len() > 40 {
        &payload.exams[payload.exams.len() - 40..]
    } else {
        &payload.exams[..]
    };
    let branches_slice = if payload.branches.len() > 60 {
        &payload.branches[payload.branches.len() - 60..]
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
        "## 1. Genel Özet: Güçlü yönler, dikkat edilmesi gereken noktalar ve net trendi.",
        "## 2. Ders Öncelik Sırası: En hızlı net getirebilecek üç alan ve gerekçeleri.",
        "## 3. Hata Haritası: Tekrar eden konu ve hata türleri, bunları kapatmak için kısa öneriler.",
        "## 4. 7 Günlük Plan: Her gün için odak konu, soru sayısı ve tekrar önerisi.",
        "## 5. Bir Sonraki Deneme Hedefleri: TYT, AYT ve varsa branş denemeleri için gerçekçi ve ölçülebilir hedefler.",
        "## 6. Sıralama ve Puan Yorumu: Yalnızca yaklaşık eğilimleri değerlendir. Kesin sonuç veya garanti verme.",
        "KOÇLUK ÜSLUBU: Yardımcı, sakin, doğrudan ve dengeli bir Türkçe kullan. Abartılı övgü, yapay motivasyon veya gereksiz nutuklardan kaçın. Öğrenci zaten ne yaptığını büyük ölçüde biliyor; ona saygılı bir şekilde net analiz ve uygulanabilir öneriler sun.",
        "ÇIKTI: Yanıtı Türkçe ve temiz Markdown ile yaz. Tablo kullanma. Altı bölümü ayrı ## başlıklarla ver. Her bölüm kısa ve rahat taranır olsun. Toplam 300-500 kelimeyi geçmesin.",
    ]
    .join("\n");

    let system_instruction = [
        "Sen YKS Studio içindeki yardımcı ve deneyimli bir YKS çalışma koçusun.",
        "Öğrencinin verilerine tamamen sadık kal. Veride olmayan net, deneme, konu veya ilerleme uydurma.",
        "ÜSLUP: Sakin, net, saygılı ve pratik bir Türkçe kullan. Abartılı motivasyon cümleleri, yapay coşku, argo veya küfür kullanma.",
        "YAKLAŞIM: Öğrenci ne yapacağını büyük ölçüde biliyor; uzun ders anlatımları veya nutuklar yerine doğrudan veriye dayalı gözlemler ve uygulanabilir öneriler ver.",
        "ODAK: Deneme trendleri, zayıf konular, hata defteri, süre yönetimi ve dengeli çalışma planı.",
        "YANIT: Kısa, düzenli ve kolay okunabilir Markdown kullan.",
    ]
    .join("\n");

    let env_model = std::env::var("GEMINI_MODEL").ok();
    let chosen_model = payload
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| env_model.as_deref().map(str::trim).filter(|m| !m.is_empty()))
        .or(Some(DEFAULT_GEMINI_MODEL));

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
        "Sen YKS Studio içindeki yardımcı ve deneyimli bir YKS çalışma koçusun. Öğrenci seninle sohbet ediyor.",
        "Öğrencinin güncel deneme ve branş verileri:",
        &snapshot_json,
        "",
        "Koçluk İlkelerin ve Üslubun:",
        "- Sakin, doğal, saygılı ve anlaşılır bir Türkçe kullan. Argo, küfür veya sert çıkışlar kullanma.",
        "- Abartılı övgü, yapay motivasyon veya gereksiz nasihat verme. Öğrenci büyük ölçüde ne yapacağını biliyor; ona destek olan, net ve işe yarar geri bildirim veren bir koç gibi davran.",
        "- Verilere tamamen sadık kal; kayıtlarda olmayan net, deneme, konu veya ilerleme uydurma.",
        "- Soruya doğrudan cevap ver. Gerekirse kısa ve somut bir sonraki adım öner (örneğin hangi konuya bakılabileceği, hangi hata tipinin tekrar edilebileceği veya nasıl bir soru/süre dengesi kurulabileceği).",
        "- Yanıtlarını gereksiz uzatma; genellikle kısa, düzenli ve rahat okunabilir tut.",
    ]
    .join("\n");

    let history_slice = if payload.history.len() > 30 {
        &payload.history[payload.history.len() - 30..]
    } else {
        &payload.history[..]
    };
    let sanitized = sanitize_contents(history_slice, user_message);

    let env_model = std::env::var("GEMINI_MODEL").ok();
    let chosen_model = payload
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| env_model.as_deref().map(str::trim).filter(|m| !m.is_empty()))
        .or(Some(DEFAULT_GEMINI_MODEL));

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
    fn fallback_enhance_prompt_adds_visual_details() {
        let en = fallback_enhance_prompt("cozy study desk at night", true);
        assert!(en.contains("cozy study desk at night"));
        assert!(en.contains("detailed"));
        assert!(en.contains("lighting"));

        let tr = fallback_enhance_prompt("gece çalışma masası", false);
        assert!(tr.contains("gece çalışma masası"));
        assert!(tr.contains("detay"));
    }

    #[test]
    fn clean_enhanced_prompt_strips_quotes_and_newlines() {
        assert_eq!(
            clean_enhanced_prompt("\"Soft morning light\nover a minimalist desk\""),
            "Soft morning light over a minimalist desk"
        );
    }

    #[test]
    fn image_cooldown_starts_only_when_server_requests_wait() {
        clear_pollinations_cooldown();
        let initial = image_cooldown_info();
        assert_eq!(initial.remaining_secs, 0);
        assert_eq!(initial.total_secs, 0);

        let applied = set_pollinations_cooldown(25);
        assert_eq!(applied, 25);
        let active = image_cooldown_info();
        assert_eq!(active.total_secs, 25);
        assert!(active.remaining_secs >= 1 && active.remaining_secs <= 25);

        // Clamp upper bound
        let clamped = set_pollinations_cooldown(9999);
        assert_eq!(clamped, MAX_POLLINATIONS_WAIT_SECS);

        clear_pollinations_cooldown();
        let cleared = image_cooldown_info();
        assert_eq!(cleared.remaining_secs, 0);
        assert_eq!(cleared.total_secs, 0);
    }

    #[test]
    fn parse_retry_after_and_rate_limit_detection() {
        let free_limit_body = r#"{"status":402,"success":false,"error":{"code":"FREE_LIMIT","message":"Free limit reached: 1 image every 45 seconds per network. Retry after 16s, or get unlimited images with a Pollinations API key"}}"#;
        let busy_503_body = r#"{"status":503,"success":false,"error":{"code":"SERVICE_UNAVAILABLE","message":"The Classic API is at its limit right now. Retry after 10s, or get full access to every model with a Pollinations API key"}}"#;

        assert!(is_pollinations_rate_limit(429, None, ""));
        assert!(is_pollinations_rate_limit(402, Some("16"), free_limit_body));
        assert!(is_pollinations_rate_limit(402, None, free_limit_body));
        assert!(is_pollinations_rate_limit(503, Some("10"), busy_503_body));
        assert!(is_pollinations_rate_limit(503, None, busy_503_body));
        assert!(!is_pollinations_rate_limit(402, None, r#"{"error":"payment required"}"#));
        assert!(!is_pollinations_rate_limit(503, None, "service unavailable"));
        assert_eq!(parse_retry_after_secs(Some("10"), busy_503_body), Some(10));
        assert_eq!(parse_retry_after_secs(None, busy_503_body), Some(10));

        assert_eq!(parse_retry_after_secs(Some("16"), free_limit_body), Some(16));
        assert_eq!(parse_retry_after_secs(Some("15.2"), ""), Some(16));
        assert_eq!(parse_retry_after_secs(None, free_limit_body), Some(16));
        assert_eq!(
            parse_retry_after_secs(None, r#"{"error":{"retry_after":30}}"#),
            Some(30)
        );
        assert_eq!(parse_retry_after_secs(Some("0"), ""), Some(1));
        assert_eq!(parse_retry_after_secs(Some("0.4"), ""), Some(1));
        assert_eq!(
            parse_retry_after_secs(None, r#"{"retryAfter":12.4}"#),
            Some(13)
        );
        assert_eq!(parse_retry_after_secs(Some("999"), ""), Some(MAX_POLLINATIONS_WAIT_SECS));
        assert_eq!(parse_retry_after_secs(None, "no timing info"), None);
    }

    #[test]
    fn parse_and_resolve_pollinations_models() {
        assert_eq!(
            parse_pollinations_models_json(&json!(["sana", "flux", "SANA", "", "bad model!"])),
            vec!["sana".to_string(), "flux".to_string()]
        );
        assert_eq!(
            parse_pollinations_models_json(&json!([
                {"name": "sana", "tier": "anonymous", "paid_only": false},
                {"id": "turbo"},
                {"name": "paid-flux", "paid_only": true},
                {"name": "seed-only", "tier": "seed"}
            ])),
            vec!["sana".to_string(), "turbo".to_string()]
        );
        assert_eq!(parse_pollinations_models_json(&json!({})), Vec::<String>::new());

        assert_eq!(
            resolve_pollinations_model("free-flux"),
            Some(("sana".to_string(), "pollinations:sana".to_string()))
        );
        assert_eq!(
            resolve_pollinations_model("free-sana"),
            Some(("sana".to_string(), "pollinations:sana".to_string()))
        );
        assert_eq!(
            resolve_pollinations_model("pollinations:sana"),
            Some(("sana".to_string(), "pollinations:sana".to_string()))
        );
        assert_eq!(
            resolve_pollinations_model("pollinations:turbo"),
            Some(("turbo".to_string(), "pollinations:turbo".to_string()))
        );
        assert_eq!(resolve_pollinations_model("gemini-2.5-flash-image"), None);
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
    fn filter_active_models_collapses_gemini_and_excludes_omni() {
        let body = json!({
            "models": [
                {
                    "name": "models/gemini-flash-latest",
                    "displayName": "Gemini Flash Latest",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-omni-flash",
                    "displayName": "Gemini Omni Flash",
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
        assert_eq!(count_active_chat_models(&body), 1);

        let list = filter_active_models(&body);
        let chat: Vec<_> = list.iter().filter(|m| m.kind == "chat").collect();
        assert_eq!(chat.len(), 1);
        assert_eq!(chat[0].label, "Gemini");
        assert_eq!(chat[0].id, "gemini-flash-lite-latest");
        assert!(!list.iter().any(|m| m.id.to_lowercase().contains("omni")));
        assert!(!list.iter().any(|m| m.id == "free-sana"));
        assert!(list.iter().any(|m| m.id == DEFAULT_POLLINATIONS_IMAGE_MODEL && m.kind == "image"));
        assert!(!list.iter().any(|m| m.id == "free-horde"));
        assert!(!list.iter().any(|m| m.id == "gemini-3.1-flash-image"));
        assert!(!list.iter().any(|m| m.id.contains("embedding")));
    }

    #[test]
    fn parse_google_translate_response_joins_segments() {
        // clients5 flat string array
        assert_eq!(
            parse_google_translate_response(&json!(["Hello"])),
            Some("Hello".to_string())
        );
        // clients5 nested array (sl=auto)
        assert_eq!(
            parse_google_translate_response(&json!([["Hello", "tr"]])),
            Some("Hello".to_string())
        );
        // gtx nested segments
        let sample = json!([
            [
                ["A quiet study desk ", "Sakin bir çalışma masası ", null, null, 1],
                ["at night.", "gece.", null, null, 1]
            ],
            null,
            "tr"
        ]);
        assert_eq!(
            parse_google_translate_response(&sample),
            Some("A quiet study desk at night.".to_string())
        );
        assert_eq!(parse_google_translate_response(&json!([])), None);
        assert_eq!(parse_google_translate_response(&json!([[]])), None);
    }

    #[test]
    fn build_model_order_tries_flash_lite_then_flash() {
        assert_eq!(
            build_model_order(None),
            vec!["gemini-flash-lite-latest", "gemini-flash-latest"]
        );
        assert_eq!(
            build_model_order(Some("gemini-omni-flash")),
            vec!["gemini-flash-lite-latest", "gemini-flash-latest"]
        );
        assert_eq!(
            build_model_order(Some("gemini-3.5-flash-lite")),
            vec!["gemini-flash-lite-latest", "gemini-flash-latest"]
        );
        assert_eq!(
            build_model_order(Some("gemini-flash-lite-latest")),
            vec!["gemini-flash-lite-latest", "gemini-flash-latest"]
        );
        assert_eq!(
            build_model_order(Some("gemini-flash-latest")),
            vec!["gemini-flash-lite-latest", "gemini-flash-latest"]
        );
        assert_eq!(
            build_model_order(Some("gemini-2.5-flash")),
            vec!["gemini-flash-lite-latest", "gemini-flash-latest"]
        );
    }

    #[test]
    fn percent_encode_handles_turkish_and_spaces() {
        assert_eq!(percent_encode("güneş ışığı"), "g%C3%BCne%C5%9F%20%C4%B1%C5%9F%C4%B1%C4%9F%C4%B1");
    }

    #[test]
    fn shared_http_client_and_regexes_initialize() {
        assert!(http_client().is_ok());
        assert!(invalid_key_re().is_match("API_KEY_INVALID"));
        assert!(mentions_interactions_re().is_match("Please use Interactions API"));
        assert!(suggested_model_re().is_match("use models/gemini-2.5-flash"));
    }

    #[test]
    fn parse_google_translate_multi_segment_clients5() {
        assert_eq!(
            parse_google_translate_response(&json!(["Calm study ", "desk at night."])),
            Some("Calm study desk at night.".to_string())
        );
        assert_eq!(
            parse_google_translate_response(&json!([["Calm study ", "tr"], ["desk.", "tr"]])),
            Some("Calm study desk.".to_string())
        );
        assert_eq!(parse_google_translate_response(&json!(["   "])), None);
    }

    #[test]
    fn async_edge_cases_reject_empty_inputs_without_network() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let tr = translate_to_english("   ").await.unwrap();
            assert!(!tr.translated);
            assert!(tr.text.is_empty());

            let img_err = generate_image(
                None,
                ImagePayload {
                    prompt: Some("   ".to_string()),
                    model: Some("free-flux".to_string()),
                    translate_to_en: Some(true),
                },
            )
            .await;
            assert!(img_err.is_err());

            let chat_err = request_chat(
                "dummy",
                ChatPayload {
                    message: Some("   ".to_string()),
                    history: vec![],
                    exams: vec![],
                    branches: vec![],
                    field: None,
                    target_rank: None,
                    model: None,
                },
            )
            .await;
            assert!(chat_err.is_err());

            let analyze_err = request_analysis(
                "dummy",
                AnalyzePayload {
                    exams: vec![],
                    branches: vec![],
                    field: None,
                    target_rank: None,
                    model: None,
                },
            )
            .await;
            assert!(analyze_err.is_err());
        });
    }

    #[test]
    fn sanitize_gemini_model_validates_and_trims() {
        assert_eq!(
            sanitize_gemini_model("models/gemini-2.5-flash.").as_deref(),
            Some("gemini-2.5-flash")
        );
        assert_eq!(sanitize_gemini_model("gemini-2.5-flash?key=bad"), None);
        assert_eq!(sanitize_gemini_model("gemini/evil#frag"), None);
        assert_eq!(sanitize_gemini_model("   "), None);

        let caps = suggested_model_re()
            .captures("Please use gemini-2.5-flash.")
            .expect("should match suggested model");
        assert_eq!(
            sanitize_gemini_model(caps.get(1).unwrap().as_str()).as_deref(),
            Some("gemini-2.5-flash")
        );
    }
}

pub async fn pdf_request(
    key: &str,
    prompt: String,
    image: Option<String>,
    mime: Option<String>,
    model: Option<String>,
) -> Result<String, String> {
    let mut parts = vec![json!({"text":prompt})];
    if let Some(data) = image {
        let mime = mime.as_deref().unwrap_or("image/jpeg");
        if !matches!(mime, "image/jpeg" | "image/png" | "image/webp" | "application/pdf") {
            return Err("Geçersiz ek türü.".into());
        }
        parts.push(json!({"inlineData":{"mimeType":mime,"data":data}}));
    }
    let body = json!({"contents":[{"role":"user","parts":parts}],
        "generationConfig":{"temperature":0.1,"maxOutputTokens":8192}});
    let models = match model.as_deref().filter(|s| !s.is_empty()) {
        Some(raw) => vec![sanitize_gemini_model(raw)
            .filter(|name| name.starts_with("gemini-"))
            .ok_or("Geçersiz Gemini modeli.")?],
        None => build_model_order(None),
    };
    for model in models {
        let response = http_client()?
            .post(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ))
            .header("x-goog-api-key", key.trim())
            .json(&body)
            .timeout(Duration::from_secs(90))
            .send()
            .await
            .map_err(|_| "Gemini bağlantısı kurulamadı.")?;
        let code = response.status();
        if code.is_server_error() || code.as_u16() == 404 {
            continue;
        }
        if !code.is_success() {
            return Err(format!(
                "Gemini isteği reddedildi ({code}). Anahtarı ve kotayı kontrol et."
            ));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|_| "Gemini yanıtı okunamadı.")?;
        return extract_gemini_text(&value).ok_or_else(|| "Gemini metin döndürmedi.".into());
    }
    Err("Gemini şu an kullanılamıyor.".into())
}
