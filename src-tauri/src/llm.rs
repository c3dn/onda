//! One way to ask a text model, whoever hosts it: the local llama-server, OpenRouter, or a CLI the
//! user is already signed in to (Claude Code, Codex).

use crate::engine::LLAMA_PORT;
use crate::pipeline::shared_http_client;
use crate::subscription;
use crate::types::{CleanupProvider, OndaConfig};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const OPENROUTER_BASE: &str = "https://openrouter.ai/api/v1";

pub struct ChatRequest<'a> {
    pub system: &'a str,
    pub user: &'a str,
    /// Budget for the visible answer. Room for mandatory reasoning is added on top.
    pub max_tokens: u32,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct ChatReply {
    pub text: String,
    pub ms: u64,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    Local { model: String, port: u16 },
    OpenRouter { key: String, model: String, private: bool },
    Claude { model: String },
    Codex { model: String },
}

impl Backend {
    /// The backend for a provider choice, or `None` when it cannot be used as configured.
    pub fn for_provider(provider: CleanupProvider, model: &str, config: &OndaConfig) -> Option<Self> {
        let model = model.trim().to_string();
        match provider {
            CleanupProvider::Instant => None,
            CleanupProvider::Local => Some(Self::Local {
                model: config.selected_llm_model.clone(),
                port: LLAMA_PORT,
            }),
            CleanupProvider::Openrouter => {
                let key = config.openrouter_api_key.trim().to_string();
                (!key.is_empty() && !model.is_empty()).then_some(Self::OpenRouter {
                    key,
                    model,
                    private: config.openrouter_private,
                })
            }
            CleanupProvider::Claude => Some(Self::Claude { model }),
            CleanupProvider::Codex => Some(Self::Codex { model }),
        }
    }

    /// The backend that cleans up dictations.
    pub fn for_cleanup(config: &OndaConfig) -> Option<Self> {
        let model = match config.cleanup_provider {
            CleanupProvider::Openrouter => &config.openrouter_model,
            CleanupProvider::Claude => &config.claude_model,
            CleanupProvider::Codex => &config.codex_model,
            _ => "",
        };
        Self::for_provider(config.cleanup_provider, model, config)
    }

    /// The backend that writes meeting summaries.
    pub fn for_summary(config: &OndaConfig) -> Option<Self> {
        let model = match config.summary_provider {
            CleanupProvider::Openrouter => &config.summary_openrouter_model,
            CleanupProvider::Claude => &config.summary_claude_model,
            CleanupProvider::Codex => &config.codex_model,
            _ => "",
        };
        Self::for_provider(config.summary_provider, model, config)
    }

    pub fn label(&self) -> String {
        match self {
            Self::Local { model, .. } => crate::pipeline::local_llm_provider_label(model),
            Self::OpenRouter { .. } => "OpenRouter".to_string(),
            Self::Claude { .. } => "Claude-Abo".to_string(),
            Self::Codex { .. } => "ChatGPT-Abo".to_string(),
        }
    }
}

pub async fn chat(backend: &Backend, req: &ChatRequest<'_>) -> Result<ChatReply, String> {
    let started = Instant::now();
    let (text, model) = match backend {
        Backend::Local { model, port } => (chat_local(*port, req).await?, model.clone()),
        Backend::OpenRouter {
            key,
            model,
            private,
        } => (chat_openrouter(key, model, *private, req).await?, model.clone()),
        Backend::Claude { model } => (subscription::claude(model, req).await?, model.clone()),
        Backend::Codex { model } => (subscription::codex(model, req).await?, model.clone()),
    };
    let text = strip_think(&text);
    if text.is_empty() {
        return Err("Das Modell hat eine leere Antwort geliefert.".to_string());
    }
    Ok(ChatReply {
        text,
        ms: started.elapsed().as_millis() as u64,
        model,
    })
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

fn answer_from(body: &str, who: &str) -> Result<String, String> {
    let parsed: ChatResponse = serde_json::from_str(body)
        .map_err(|_| error_message(body).unwrap_or_else(|| format!("Ungültige Antwort von {who}.")))?;
    let choice = parsed
        .choices
        .into_iter()
        .next()
        .ok_or_else(|| format!("{who} hat keine Antwort geliefert."))?;
    // A cut-off answer would paste half a dictation, so it counts as a failure.
    if choice.finish_reason.as_deref() == Some("length") {
        return Err(format!("{who}: Antwort war zu lang und wurde abgeschnitten."));
    }
    Ok(choice.message.content.unwrap_or_default())
}

/// Reads the human-readable part of an API error body.
pub fn error_message(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let e = v.get("error")?;
    let msg = e
        .pointer("/metadata/raw")
        .and_then(Value::as_str)
        .filter(|s| s.len() < 300)
        .or_else(|| e.get("message").and_then(Value::as_str))
        .or_else(|| e.as_str())?;
    Some(msg.chars().take(240).collect())
}

const TOO_MANY_REQUESTS: &str = "Zu viele Anfragen, bitte kurz warten.";
const UNREACHABLE: &str = "ist nicht erreichbar.";

/// Whether the same request may work a few seconds later.
pub fn is_temporary(error: &str) -> bool {
    error.ends_with(TOO_MANY_REQUESTS)
        || error.ends_with(UNREACHABLE)
        || error.contains(": Fehler 5")
}

pub fn http_error(who: &str, status: u16, body: &str) -> String {
    let detail = error_message(body).map(|m| format!(" {m}")).unwrap_or_default();
    match status {
        404 if detail.contains("data policy") => format!(
            "{who}: Dieses Modell gibt es nicht bei Anbietern, die nichts speichern. Wähle ein anderes oder schalte in den Einstellungen „Nur Anbieter, die nichts speichern“ aus."
        ),
        401 => format!("{who}: Der API-Key ist ungültig."),
        403 => format!("{who}: Keine Berechtigung.{detail}"),
        402 => format!("{who}: Guthaben aufgebraucht."),
        404 => format!("{who}: Modell nicht verfügbar.{detail}"),
        429 => format!("{who}: {TOO_MANY_REQUESTS}"),
        _ => format!("{who}: Fehler {status}.{detail}"),
    }
}

fn connection_error(who: &str, e: reqwest::Error) -> String {
    if e.is_timeout() {
        format!("{who} hat nicht rechtzeitig geantwortet.")
    } else {
        format!("{who} {UNREACHABLE}")
    }
}

async fn chat_local(port: u16, req: &ChatRequest<'_>) -> Result<String, String> {
    const WHO: &str = "Lokales Textmodell";
    let payload = json!({
        "model": "local-cleanup",
        "temperature": 0.0,
        "max_tokens": req.max_tokens,
        "cache_prompt": true,
        "chat_template_kwargs": { "enable_thinking": false },
        "messages": [
            { "role": "system", "content": req.system },
            { "role": "user", "content": req.user }
        ]
    });
    let resp = shared_http_client()
        .post(format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .timeout(req.timeout)
        .json(&payload)
        .send()
        .await
        .map_err(|e| connection_error(WHO, e))?;
    let status = resp.status();
    let body = resp.text().await.map_err(|e| connection_error(WHO, e))?;
    if !status.is_success() {
        return Err(http_error(WHO, status.as_u16(), &body));
    }
    answer_from(&body, WHO)
}

/// What OpenRouter says a model accepts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ModelTraits {
    temperature: bool,
    reasoning: bool,
    reasoning_mandatory: bool,
    efforts: Vec<String>,
}

static TRAITS: OnceLock<Mutex<HashMap<String, ModelTraits>>> = OnceLock::new();

fn traits_cache() -> &'static Mutex<HashMap<String, ModelTraits>> {
    TRAITS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn parse_traits(models: &Value) -> HashMap<String, ModelTraits> {
    let mut out = HashMap::new();
    for m in models["data"].as_array().into_iter().flatten() {
        let Some(id) = m["id"].as_str() else { continue };
        let supports = |name: &str| {
            m["supported_parameters"]
                .as_array()
                .is_some_and(|a| a.iter().any(|p| p == name))
        };
        out.insert(
            id.to_string(),
            ModelTraits {
                temperature: supports("temperature"),
                reasoning: supports("reasoning"),
                reasoning_mandatory: m["reasoning"]["mandatory"] == true,
                efforts: m["reasoning"]["supported_efforts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.as_str().map(str::to_string))
                    .collect(),
            },
        );
    }
    out
}

fn traits_of(model: &str) -> Option<ModelTraits> {
    let base = model.split(':').next().unwrap_or(model);
    let cache = traits_cache().lock().unwrap();
    cache.get(model).or_else(|| cache.get(base)).cloned()
}

/// Opens the connection ahead of time and learns what the models accept. Called when a recording
/// starts, so neither the TLS handshake nor the lookup costs time after the speaker finished.
pub async fn prewarm_openrouter() {
    let client = shared_http_client();
    if traits_cache().lock().unwrap().is_empty() {
        if let Ok(resp) = client
            .get(format!("{OPENROUTER_BASE}/models"))
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            if let Ok(v) = resp.json::<Value>().await {
                *traits_cache().lock().unwrap() = parse_traits(&v);
            }
        }
    } else {
        let _ = client
            .head(format!("{OPENROUTER_BASE}/models"))
            .timeout(Duration::from_secs(5))
            .send()
            .await;
    }
}

fn openrouter_payload(
    model: &str,
    private: bool,
    traits: Option<&ModelTraits>,
    req: &ChatRequest<'_>,
) -> Value {
    let mut p = json!({
        "model": model,
        "max_tokens": req.max_tokens,
        "messages": [
            { "role": "system", "content": req.system },
            { "role": "user", "content": req.user }
        ],
        "provider": { "sort": "latency" }
    });
    if private {
        p["provider"]["zdr"] = json!(true);
        p["provider"]["data_collection"] = json!("deny");
    }
    let Some(t) = traits else { return p };
    if t.temperature {
        p["temperature"] = json!(0.0);
    }
    if t.reasoning {
        // Cleaning up a sentence needs no long thinking, but some models think at "high" unless
        // told otherwise. Take the lowest level the model allows.
        let lowest = ["none", "minimal", "low", "medium"]
            .into_iter()
            .find(|e| t.efforts.iter().any(|x| x == e));
        match lowest {
            Some(effort) => p["reasoning"] = json!({ "effort": effort, "exclude": true }),
            None if !t.reasoning_mandatory => p["reasoning"] = json!({ "enabled": false }),
            None => p["reasoning"] = json!({ "exclude": true }),
        }
        if t.reasoning_mandatory {
            // Thinking counts against the limit and must not eat up the answer.
            p["max_tokens"] = json!(req.max_tokens + 2048);
        }
    }
    p
}

async fn chat_openrouter(
    key: &str,
    model: &str,
    private: bool,
    req: &ChatRequest<'_>,
) -> Result<String, String> {
    const WHO: &str = "OpenRouter";
    if traits_of(model).is_none() {
        prewarm_openrouter().await;
    }
    let traits = traits_of(model);
    let mut payload = openrouter_payload(model, private, traits.as_ref(), req);
    let mut retried = false;
    loop {
        let resp = shared_http_client()
            .post(format!("{OPENROUTER_BASE}/chat/completions"))
            .bearer_auth(key)
            .header("X-Title", "Onda")
            .timeout(req.timeout)
            .json(&payload)
            .send()
            .await
            .map_err(|e| connection_error(WHO, e))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| connection_error(WHO, e))?;
        if status.is_success() {
            return answer_from(&body, WHO);
        }
        // A parameter the host dislikes must not cost the user the cleanup: retry once, bare. The
        // privacy setting stays.
        if status.as_u16() == 400 && !retried {
            retried = true;
            let map = payload.as_object_mut().expect("payload is an object");
            map.remove("temperature");
            map.remove("reasoning");
            continue;
        }
        return Err(http_error(WHO, status.as_u16(), &body));
    }
}

/// Removes `<think>` blocks some models put in front of the answer.
pub fn strip_think(text: &str) -> String {
    let mut out = text.to_string();
    while let Some(start) = out.find("<think>") {
        match out[start..].find("</think>") {
            Some(end) => out.replace_range(start..start + end + "</think>".len(), ""),
            None => {
                out.truncate(start);
                break;
            }
        }
    }
    if let Some(end) = out.find("</think>") {
        out = out[end + "</think>".len()..].to_string();
    }
    out.trim().to_string()
}

/// Finds the JSON object in a model answer, with or without a Markdown fence around it.
pub fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start)
        .then(|| serde_json::from_str(&text[start..=end]).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ChatRequest<'static> {
        ChatRequest {
            system: "s",
            user: "u",
            max_tokens: 500,
            timeout: Duration::from_secs(1),
        }
    }

    fn listing() -> HashMap<String, ModelTraits> {
        // Shape and values as served by https://openrouter.ai/api/v1/models on 2026-12-23.
        parse_traits(&json!({ "data": [
            { "id": "mistralai/mistral-5-flash",
              "supported_parameters": ["max_tokens", "reasoning", "reasoning_effort"],
              "reasoning": { "mandatory": true, "supported_efforts": ["max", "high", "low"] } },
            { "id": "mistralai/mistral-small-2603",
              "supported_parameters": ["max_tokens", "reasoning", "temperature"],
              "reasoning": { "mandatory": false, "supported_efforts": ["high", "none"] } },
            { "id": "google/gemini-2.5-flash-lite",
              "supported_parameters": ["max_tokens", "temperature"] }
        ] }))
    }

    #[test]
    fn mandatory_reasoning_runs_at_the_lowest_level_with_extra_room() {
        let t = listing();
        let p = openrouter_payload(
            "mistralai/mistral-5-flash",
            true,
            t.get("mistralai/mistral-5-flash"),
            &req(),
        );
        assert_eq!(p["reasoning"]["effort"], "low");
        assert_eq!(p["max_tokens"], 2548);
        assert!(p.get("temperature").is_none());
        assert_eq!(p["provider"]["zdr"], true);
    }

    #[test]
    fn optional_reasoning_is_switched_off() {
        let t = listing();
        let p = openrouter_payload(
            "mistralai/mistral-small-2603",
            false,
            t.get("mistralai/mistral-small-2603"),
            &req(),
        );
        assert_eq!(p["reasoning"]["effort"], "none");
        assert_eq!(p["temperature"], 0.0);
        assert_eq!(p["max_tokens"], 500);
        assert!(p["provider"].get("zdr").is_none());
    }

    #[test]
    fn plain_and_unknown_models_get_no_reasoning_field() {
        let t = listing();
        let known = openrouter_payload("x", false, t.get("google/gemini-2.5-flash-lite"), &req());
        assert!(known.get("reasoning").is_none());
        let unknown = openrouter_payload("x", false, None, &req());
        assert!(unknown.get("reasoning").is_none() && unknown.get("temperature").is_none());
    }

    #[test]
    fn cut_off_and_empty_answers_are_errors_not_text() {
        let cut = r#"{"choices":[{"message":{"content":"Halber Sa"},"finish_reason":"length"}]}"#;
        assert!(answer_from(cut, "X").is_err());
        let null = r#"{"choices":[{"message":{"content":null},"finish_reason":"stop"}]}"#;
        assert_eq!(answer_from(null, "X").unwrap(), "");
        let policy = r#"{"error":{"message":"No endpoints found matching your data policy (Zero data retention)."}}"#;
        assert!(http_error("OpenRouter", 404, policy).contains("„Nur Anbieter, die nichts speichern“"));
        let err = r#"{"error":{"message":"No endpoints found","code":404}}"#;
        assert_eq!(answer_from(err, "X").unwrap_err(), "No endpoints found");
    }

    #[test]
    fn think_blocks_are_removed_even_when_unclosed() {
        assert_eq!(strip_think("<think>hm</think>\nHallo"), "Hallo");
        assert_eq!(strip_think("hm</think> Hallo"), "Hallo");
        assert_eq!(strip_think("Hallo <think>abc"), "Hallo");
    }

    #[test]
    fn only_passing_problems_are_worth_another_try() {
        assert!(is_temporary(&http_error("OpenRouter", 429, "")));
        assert!(is_temporary(&http_error("OpenRouter", 503, "")));
        assert!(!is_temporary(&http_error("OpenRouter", 401, "")));
        assert!(!is_temporary(&http_error("OpenRouter", 404, "")));
    }

    #[test]
    fn json_is_found_inside_a_fence() {
        let v = extract_json("Hier:\n```json\n{\"title\": \"A {b}\"}\n```").unwrap();
        assert_eq!(v["title"], "A {b}");
        assert!(extract_json("kein json").is_none());
    }
}
