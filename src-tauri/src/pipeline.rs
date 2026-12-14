use crate::audio::RecordedAudio;
use crate::engine::{LLAMA_PORT, WHISPER_PORT};
use crate::models::is_llama_asr_model;
use crate::types::{
    default_groq_stt_model, AppTone, CleanupLevel, CleanupProvider, DictationEntry,
    DictationLanguage, DictionaryTerm, GpuBackend, OndaConfig, SnippetItem, SttProvider,
};
use chrono::Utc;
use reqwest::multipart;
use serde::Deserialize;
use serde_json::json;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use uuid::Uuid;

static SHARED_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub fn shared_http_client() -> &'static reqwest::Client {
    SHARED_HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .pool_max_idle_per_host(6)
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_nodelay(true)
            .timeout(Duration::from_secs(45))
            .user_agent("Onda/0.2.0")
            .build()
            .expect("Failed to initialize shared reqwest client")
    })
}

#[derive(Deserialize)]
struct WhisperResponse {
    text: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: String,
}

pub struct CleanupOutcome {
    pub text: String,
    pub ms: u64,
    pub used_ai_cleanup: bool,
    pub provider_label: String,
    pub model_name: Option<String>,
}

pub type CleanupResult = CleanupOutcome;

const DENGLISCH_SEED_TECHNICAL: &str =
    "Lass uns das UI in Figma designen, den Bug im Backend fixen und das Feature per Pull Request deployen.";
const DENGLISCH_SEED_GENERAL: &str =
    "Lass uns kurz im Call das Update reviewen, das Feedback einarbeiten und den Launch finalisieren.";
const STT_PROMPT_MAX_CHARS: usize = 580;
const STT_DICT_MAX_CHARS: usize = 220;
const STT_CTX_MAX_CHARS: usize = 200;

fn effective_groq_stt_model(config: &OndaConfig) -> String {
    let trimmed = config.groq_stt_model.trim();
    if trimmed.is_empty() {
        default_groq_stt_model()
    } else {
        trimmed.to_string()
    }
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn local_llm_provider_label(model_id: &str) -> String {
    let lower = model_id.to_lowercase();
    if lower.starts_with("gemma-4") {
        "Gemma 4 Lokal".to_string()
    } else if lower.starts_with("qwen3.5") {
        "Qwen3.5 Lokal".to_string()
    } else if lower.starts_with("qwen3") {
        "Qwen3 Lokal".to_string()
    } else {
        "Lokal LLM".to_string()
    }
}

pub fn stt_provider_label(config: &OndaConfig) -> String {
    match config.stt_provider {
        SttProvider::Groq => {
            if effective_groq_stt_model(config) == "whisper-large-v3" {
                "Groq Large v3".to_string()
            } else {
                "Groq Turbo".to_string()
            }
        }
        SttProvider::Local => {
            let prefix = if is_llama_asr_model(&config.selected_stt_model) {
                "Qwen3-ASR"
            } else {
                "Whisper"
            };
            match config.gpu_backend {
                GpuBackend::Cuda => format!("{} CUDA", prefix),
                GpuBackend::Metal => format!("{} Metal", prefix),
                GpuBackend::Vulkan => format!("{} Vulkan", prefix),
                GpuBackend::Cpu => format!("{} CPU", prefix),
            }
        }
    }
}

pub async fn transcribe_wav_with_context(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    prior_context: Option<&str>,
    is_streaming_chunk: bool,
) -> Result<(String, u64), String> {
    match config.stt_provider {
        SttProvider::Local => {
            if is_llama_asr_model(&config.selected_stt_model) {
                transcribe_local_llama_asr(wav_bytes, dictionary, prior_context).await
            } else {
                transcribe_local_whisper(
                    wav_bytes,
                    config,
                    dictionary,
                    tone,
                    prior_context,
                    is_streaming_chunk,
                )
                .await
            }
        }
        SttProvider::Groq => {
            transcribe_groq_whisper(wav_bytes, config, dictionary, tone, prior_context).await
        }
    }
}

fn denglisch_seed_sentence(tone: AppTone) -> &'static str {
    match tone {
        AppTone::Technical => DENGLISCH_SEED_TECHNICAL,
        AppTone::Default | AppTone::Casual | AppTone::Professional => DENGLISCH_SEED_GENERAL,
    }
}

fn local_whisper_language(language: DictationLanguage) -> &'static str {
    match language {
        DictationLanguage::DeEn | DictationLanguage::De => "de",
        DictationLanguage::Auto => "auto",
        DictationLanguage::En => "en",
    }
}

fn groq_whisper_language(language: DictationLanguage) -> Option<&'static str> {
    match language {
        DictationLanguage::Auto => None,
        DictationLanguage::DeEn | DictationLanguage::De => Some("de"),
        DictationLanguage::En => Some("en"),
    }
}

fn local_whisper_beam_params(
    backend: GpuBackend,
    is_streaming_chunk: bool,
) -> (&'static str, &'static str) {
    match backend {
        GpuBackend::Cpu => ("2", "2"),
        GpuBackend::Cuda | GpuBackend::Metal | GpuBackend::Vulkan => {
            if is_streaming_chunk {
                ("3", "3")
            } else {
                ("5", "5")
            }
        }
    }
}

fn utf8_tail_at_word_boundary(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    let start = chars.len() - max_chars;
    let mut slice_start = start;
    // Avoid starting mid-word if the cut fell inside an alphanumeric token
    if start > 0 && !chars[start - 1].is_whitespace() && chars[start].is_alphanumeric() {
        if let Some(ws_rel) = chars[start..].iter().position(|c| c.is_whitespace()) {
            let candidate = start + ws_rel + 1;
            if candidate < chars.len() {
                slice_start = candidate;
            }
        }
    }
    chars[slice_start..]
        .iter()
        .collect::<String>()
        .trim_start()
        .to_string()
}

fn build_stt_prompt(
    language: DictationLanguage,
    tone: AppTone,
    dictionary: &[DictionaryTerm],
    prior_context: Option<&str>,
) -> Option<String> {
    let ctx_trimmed = prior_context.map(str::trim).filter(|s| !s.is_empty());
    let mut parts: Vec<String> = Vec::new();

    // 1. Natural German-matrix Denglisch seed sentence (~100 chars)
    if language == DictationLanguage::DeEn
        || (language == DictationLanguage::Auto && ctx_trimmed.is_none())
    {
        parts.push(denglisch_seed_sentence(tone).to_string());
    }

    // 2. Dictionary terms (newest first, capped at ~220 chars on term boundaries)
    if !dictionary.is_empty() {
        let prefix = "Begriffe: ";
        let mut dict_buf = String::from(prefix);
        let mut added = 0usize;
        let mut seen_lower: Vec<String> = Vec::new();

        for item in dictionary {
            let term = item.term.trim();
            if term.is_empty() {
                continue;
            }
            let lower = term.to_lowercase();
            if seen_lower.iter().any(|s| s == &lower) {
                continue;
            }
            let sep = if added == 0 { "" } else { ", " };
            // Reserve 1 char for trailing period
            let next_len = dict_buf.chars().count() + sep.chars().count() + term.chars().count() + 1;
            if next_len > STT_DICT_MAX_CHARS {
                if added == 0 {
                    // Include truncated single very long term rather than dropping everything
                    let budget = STT_DICT_MAX_CHARS.saturating_sub(prefix.chars().count() + 1);
                    let clipped: String = term.chars().take(budget).collect();
                    if !clipped.is_empty() {
                        dict_buf.push_str(&clipped);
                        added += 1;
                    }
                }
                break;
            }
            dict_buf.push_str(sep);
            dict_buf.push_str(term);
            seen_lower.push(lower);
            added += 1;
        }

        if added > 0 {
            dict_buf.push('.');
            parts.push(dict_buf);
        }
    }

    // 3. Recent context tail placed LAST (highest attention in Whisper's right-most 224-token window)
    if let Some(ctx) = ctx_trimmed {
        let tail = utf8_tail_at_word_boundary(ctx, STT_CTX_MAX_CHARS);
        if !tail.is_empty() {
            parts.push(tail);
        }
    }

    if parts.is_empty() {
        return None;
    }

    let joined = parts.join(" ");
    if joined.chars().count() <= STT_PROMPT_MAX_CHARS {
        Some(joined)
    } else {
        Some(utf8_tail_at_word_boundary(&joined, STT_PROMPT_MAX_CHARS))
    }
}

async fn transcribe_local_whisper(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    prior_context: Option<&str>,
    is_streaming_chunk: bool,
) -> Result<(String, u64), String> {
    let started = Instant::now();
    let client = shared_http_client();

    let lang = local_whisper_language(config.language);
    let (beam_size, best_of) = local_whisper_beam_params(config.gpu_backend, is_streaming_chunk);

    let mut form = multipart::Form::new()
        .part(
            "file",
            multipart::Part::bytes(wav_bytes)
                .file_name("dictation.wav")
                .mime_str("audio/wav")
                .map_err(|e| e.to_string())?,
        )
        .text("temperature", "0.0")
        .text("temperature_inc", "0.2")
        .text("beam_size", beam_size)
        .text("best_of", best_of)
        .text("entropy_thold", "2.4")
        .text("no_speech_thold", "0.6")
        .text("suppress_nst", "true")
        .text("carry_initial_prompt", "true")
        .text("response_format", "json")
        .text("language", lang.to_string());

    if let Some(prompt) = build_stt_prompt(config.language, tone, dictionary, prior_context) {
        form = form.text("prompt", prompt);
    }

    let url = format!("http://127.0.0.1:{}/inference", WHISPER_PORT);
    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(60))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Whisper-Server nicht erreichbar: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Whisper-Fehler: HTTP {}", resp.status()));
    }

    let body: WhisperResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ungültige Whisper-Antwort: {}", e))?;

    let cleaned = sanitize_whisper_text(&body.text);
    Ok((cleaned, started.elapsed().as_millis() as u64))
}

fn build_llama_asr_context(dictionary: &[DictionaryTerm], prior_context: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();

    if !dictionary.is_empty() {
        let mut terms: Vec<&str> = Vec::new();
        let mut seen_lower: Vec<String> = Vec::new();
        let mut char_len = 0usize;
        for item in dictionary {
            let term = item.term.trim();
            if term.is_empty() {
                continue;
            }
            let lower = term.to_lowercase();
            if seen_lower.iter().any(|s| s == &lower) {
                continue;
            }
            let sep_len = if terms.is_empty() { 0 } else { 2 };
            let next_len = char_len + sep_len + term.chars().count();
            if next_len > STT_DICT_MAX_CHARS {
                break;
            }
            terms.push(term);
            seen_lower.push(lower);
            char_len = next_len;
        }
        if !terms.is_empty() {
            parts.push(terms.join(", "));
        }
    }

    if let Some(ctx) = prior_context.map(str::trim).filter(|s| !s.is_empty()) {
        let tail = utf8_tail_at_word_boundary(ctx, STT_CTX_MAX_CHARS);
        if !tail.is_empty() {
            parts.push(tail);
        }
    }

    parts.join("\n")
}

async fn transcribe_local_llama_asr(
    wav_bytes: Vec<u8>,
    dictionary: &[DictionaryTerm],
    prior_context: Option<&str>,
) -> Result<(String, u64), String> {
    let started = Instant::now();
    let client = shared_http_client();
    let b64_audio = encode_base64(&wav_bytes);
    let context = build_llama_asr_context(dictionary, prior_context);

    let payload = json!({
        "model": "local-asr",
        "temperature": 0.0,
        "max_tokens": 1024,
        "messages": [
            { "role": "system", "content": context },
            {
                "role": "user",
                "content": [
                    {
                        "type": "input_audio",
                        "input_audio": {
                            "data": b64_audio,
                            "format": "wav"
                        }
                    }
                ]
            }
        ]
    });

    let url = format!("http://127.0.0.1:{}/v1/chat/completions", WHISPER_PORT);
    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(60))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Qwen3-ASR Server nicht erreichbar: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Qwen3-ASR Fehler: HTTP {}", resp.status()));
    }

    let parsed: ChatResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ungültige Qwen3-ASR-Antwort: {}", e))?;

    let raw = parsed
        .choices
        .first()
        .map(|c| c.message.content.as_str())
        .unwrap_or("");
    let cleaned = sanitize_llama_asr_text(raw);
    Ok((cleaned, started.elapsed().as_millis() as u64))
}

async fn transcribe_groq_whisper(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    prior_context: Option<&str>,
) -> Result<(String, u64), String> {
    let api_key = config.groq_api_key.trim();
    if api_key.is_empty() {
        return Err("Groq API-Key fehlt. Bitte in den Einstellungen hinterlegen.".to_string());
    }

    let started = Instant::now();
    let client = shared_http_client();
    let groq_model = effective_groq_stt_model(config);

    let mut form = multipart::Form::new()
        .part(
            "file",
            multipart::Part::bytes(wav_bytes)
                .file_name("dictation.wav")
                .mime_str("audio/wav")
                .map_err(|e| e.to_string())?,
        )
        .text("model", groq_model)
        .text("response_format", "json")
        .text("temperature", "0");

    if let Some(lang) = groq_whisper_language(config.language) {
        form = form.text("language", lang);
    }

    if let Some(prompt) = build_stt_prompt(config.language, tone, dictionary, prior_context) {
        form = form.text("prompt", prompt);
    }

    let resp = client
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(api_key)
        .timeout(Duration::from_secs(20))
        .multipart(form)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "Groq Timeout — Internetverbindung prüfen".to_string()
            } else {
                format!("Groq nicht erreichbar: {}", e)
            }
        })?;

    let status = resp.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 => "Groq API-Key ungültig (HTTP 401)".to_string(),
            429 => "Groq Rate-Limit erreicht (HTTP 429)".to_string(),
            _ => format!("Groq Fehler (HTTP {})", status.as_u16()),
        });
    }

    let body: WhisperResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ungültige Groq-Antwort: {}", e))?;

    let cleaned = sanitize_whisper_text(&body.text);
    Ok((cleaned, started.elapsed().as_millis() as u64))
}

#[allow(clippy::too_many_arguments)]
pub async fn cleanup_transcript(
    raw_text: &str,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    llama_running: bool,
    tone: AppTone,
    custom_instruction: Option<&str>,
    active_app: Option<&str>,
    recent_context: Option<&str>,
) -> CleanupOutcome {
    if !config.enable_ai_cleanup
        || config.cleanup_level == CleanupLevel::Raw
        || raw_text.trim().is_empty()
    {
        return CleanupOutcome {
            text: raw_text.to_string(),
            ms: 0,
            used_ai_cleanup: false,
            provider_label: "Aus".to_string(),
            model_name: None,
        };
    }

    match config.cleanup_provider {
        CleanupProvider::Instant => run_instant_cleanup(raw_text, dictionary),
        CleanupProvider::Openrouter => {
            if config.openrouter_api_key.trim().is_empty() {
                return run_instant_cleanup(raw_text, dictionary);
            }
            match cleanup_via_openrouter(
                raw_text,
                config,
                dictionary,
                tone,
                custom_instruction,
                active_app,
                recent_context,
            )
            .await
            {
                Ok((text, ms, model)) => CleanupOutcome {
                    text,
                    ms,
                    used_ai_cleanup: true,
                    provider_label: "OpenRouter".to_string(),
                    model_name: Some(model),
                },
                Err(_) => run_instant_cleanup(raw_text, dictionary),
            }
        }
        CleanupProvider::Local => {
            if !llama_running {
                return run_instant_cleanup(raw_text, dictionary);
            }
            match cleanup_via_local_llama(
                raw_text,
                config.cleanup_level,
                dictionary,
                tone,
                custom_instruction,
                active_app,
                recent_context,
            )
            .await
            {
                Ok((text, ms)) => CleanupOutcome {
                    text,
                    ms,
                    used_ai_cleanup: true,
                    provider_label: local_llm_provider_label(&config.selected_llm_model),
                    model_name: Some(config.selected_llm_model.clone()),
                },
                Err(_) => run_instant_cleanup(raw_text, dictionary),
            }
        }
    }
}

/// Executes Onda Command Mode: transforms `selected_text` strictly according to the spoken
/// `instruction` using OpenRouter or local `llama-server`.
pub async fn run_command_transform(
    selected_text: &str,
    instruction: &str,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
) -> CleanupResult {
    let system_prompt = build_command_system_prompt(dictionary);
    let user_prompt = format!(
        "<selected_text>\n{}\n</selected_text>\n\n<instruction>\n{}\n</instruction>",
        selected_text,
        instruction.trim()
    );

    let has_openrouter = !config.openrouter_api_key.trim().is_empty();

    let try_openrouter_first = match config.cleanup_provider {
        CleanupProvider::Openrouter => has_openrouter,
        CleanupProvider::Local => false,
        CleanupProvider::Instant => has_openrouter,
    };

    if try_openrouter_first {
        if let Ok((text, ms, model)) =
            chat_via_openrouter(&system_prompt, &user_prompt, config, 2048, false).await
        {
            return CleanupOutcome {
                text,
                ms,
                used_ai_cleanup: true,
                provider_label: "OpenRouter".to_string(),
                model_name: Some(model),
            };
        }
        if let Ok((text, ms)) =
            chat_via_local_llama(&system_prompt, &user_prompt, 2048, false).await
        {
            return CleanupOutcome {
                text,
                ms,
                used_ai_cleanup: true,
                provider_label: local_llm_provider_label(&config.selected_llm_model),
                model_name: Some(config.selected_llm_model.clone()),
            };
        }
    } else {
        if let Ok((text, ms)) =
            chat_via_local_llama(&system_prompt, &user_prompt, 2048, false).await
        {
            return CleanupOutcome {
                text,
                ms,
                used_ai_cleanup: true,
                provider_label: local_llm_provider_label(&config.selected_llm_model),
                model_name: Some(config.selected_llm_model.clone()),
            };
        }
        if has_openrouter {
            if let Ok((text, ms, model)) =
                chat_via_openrouter(&system_prompt, &user_prompt, config, 2048, false).await
            {
                return CleanupOutcome {
                    text,
                    ms,
                    used_ai_cleanup: true,
                    provider_label: "OpenRouter".to_string(),
                    model_name: Some(model),
                };
            }
        }
    }

    CleanupOutcome {
        text: selected_text.to_string(),
        ms: 0,
        used_ai_cleanup: false,
        provider_label: "Kein KI-Modell".to_string(),
        model_name: None,
    }
}

fn build_glossary_block(dictionary: &[DictionaryTerm]) -> String {
    let mut glossary_block = String::new();
    if !dictionary.is_empty() {
        glossary_block.push_str(
            "\n\n<glossary>\n\
            Use the exact spelling of these terms. Hints in parentheses may describe context or phonetic STT mishearings (e.g. 'statt: ...' or '= ...') that MUST be repaired toward the canonical term:\n",
        );
        for item in dictionary {
            let term = item.term.trim();
            if term.is_empty() {
                continue;
            }
            let hint = item.hint.trim();
            if hint.is_empty() {
                glossary_block.push_str(&format!("- {}\n", term));
            } else {
                glossary_block.push_str(&format!("- {} ({})\n", term, hint));
            }
        }
        glossary_block.push_str("</glossary>");
    }
    glossary_block
}

fn build_context_block(active_app: Option<&str>, recent_context: Option<&str>) -> String {
    let app = active_app.map(str::trim).filter(|s| !s.is_empty());
    let recent = recent_context.map(str::trim).filter(|s| !s.is_empty());
    if app.is_none() && recent.is_none() {
        return String::new();
    }
    let mut block = String::from("\n\n<context>\n");
    if let Some(a) = app {
        block.push_str(&format!("Active app: {}\n", a));
    }
    if let Some(r) = recent {
        let clipped: String = r.chars().take(360).collect();
        block.push_str(&format!(
            "Recent prior dictation (for terminology & homophone disambiguation only — do NOT repeat it): {}\n",
            clipped
        ));
    }
    block.push_str("</context>");
    block
}

fn build_command_system_prompt(dictionary: &[DictionaryTerm]) -> String {
    format!(
        "You are Onda Command Mode. Transform the user's selected text strictly according to their spoken instruction. Output ONLY the transformed text with no commentary or quotes.{}",
        build_glossary_block(dictionary)
    )
}

fn run_instant_cleanup(raw_text: &str, dictionary: &[DictionaryTerm]) -> CleanupOutcome {
    let started = Instant::now();
    let cleaned = instant_cleanup_rust(raw_text, dictionary);
    CleanupOutcome {
        text: cleaned,
        ms: started.elapsed().as_millis() as u64,
        used_ai_cleanup: true,
        provider_label: "Rust Instant".to_string(),
        model_name: None,
    }
}

fn tone_guidance(tone: AppTone, custom_instruction: Option<&str>) -> String {
    let base = match tone {
        AppTone::Technical => "\n- Style (Technical): Preserve code terms, camelCase, snake_case, filenames, paths, and CLI flags verbatim; use markdown backticks for inline code or commands when appropriate.",
        AppTone::Casual => "\n- Style (Casual): Natural, relaxed, concise chat tone; avoid stiff or overly formal email phrasing.",
        AppTone::Professional => "\n- Style (Professional): Crisp, well-structured email/document tone with clean paragraphs.",
        AppTone::Default => "\n- Style (Default): Balanced, clean natural prose.",
    };

    if let Some(instr) = custom_instruction.map(str::trim).filter(|s| !s.is_empty()) {
        format!("{}\n- Custom style instruction: {}", base, instr)
    } else {
        base.to_string()
    }
}

fn denglisch_rules_block() -> &'static str {
    "\n\nDenglisch (DE + EN code-switching) rules:\n\
    - NEVER translate English terms into German (keep Pull Request, Deploy, Branch, Feature, Swarm, Pills, In-Place-Update, Endpoint, Dashboard, Feedback in English).\n\
    - Phonetic STT repair: use <glossary> and <context> to fix German-accented Whisper mishearings (e.g. 'Pool Request' -> 'Pull Request', 'Pilz' -> 'Pills' in UI context, 'Schwarm' -> 'Swarm' in dev context, 'Wisper Flow' -> 'Wispr Flow').\n\
    - Denglisch orthography: capitalize English nouns used with German articles ('das Dashboard', 'den Endpoint', 'der Pull Request'), keep inflected Denglisch verbs lowercase ('deployen', 'mergen', 'refactoren', 'designen', 'reviewen'), and hyphenate mixed DE/EN compounds cleanly ('In-Place-Update', 'Pull-Request-Review').\n\
    - Preserve exact brand/identifier casing (macOS, iOS, GitHub, TypeScript, useEffect, whisper.cpp).\n\n\
    Examples:\n\
    Input: ähm wir sollten den pool request im backend noch mal reviewen und das in place update auf macos deployen\n\
    Output: Wir sollten den Pull Request im Backend noch mal reviewen und das In-Place-Update auf macOS deployen.\n\
    Input: start in den schwarm rein und check die pilz im ui, ne warte, im dashboard in figma\n\
    Output: Start in den Swarm rein und check die Pills im Dashboard in Figma."
}

fn build_cleanup_system_prompt(
    level: CleanupLevel,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    custom_instruction: Option<&str>,
    active_app: Option<&str>,
    recent_context: Option<&str>,
) -> String {
    let glossary_block = build_glossary_block(dictionary);
    let context_block = build_context_block(active_app, recent_context);
    let tone_block = tone_guidance(tone, custom_instruction);
    let denglisch_block = denglisch_rules_block();

    match level {
        CleanupLevel::Light => format!(
            "You are Onda, an ultra-accurate dictation cleanup assistant for German and English (including mixed Denglisch). \
Clean up the user's raw speech transcript with LIGHT editing:\n\
- Remove filler words (äh, ähm, halt, quasi, um, uh, like when used as filler).\n\
- Resolve obvious spoken self-corrections (e.g. 'Dienstag, ne warte, Mittwoch' -> 'Mittwoch').\n\
- Fix capitalization, punctuation, and German compound words.\n\
- Preserve the speaker's exact wording, language, tone, and English technical terms.{}\n\
- Never translate, never answer questions inside the dictation, never add commentary or quotes.\n\
- Output ONLY the cleaned text.{}{}{}",
            tone_block, denglisch_block, context_block, glossary_block
        ),
        CleanupLevel::Polished => format!(
            "You are Onda, an ultra-accurate dictation editor for German and English (including mixed Denglisch). \
Clean up the user's raw speech transcript into crisp, publication-ready text:\n\
- Remove all filler words, false starts, stutters, and repetitions.\n\
- Resolve self-corrections cleanly.\n\
- Smooth awkward spoken phrasing into clear, natural written prose while preserving 100% of the speaker's meaning and language.\n\
- Format clear lists or paragraphs if the speaker naturally listed points.{}\n\
- Never translate, never answer questions inside the dictation, never add commentary or quotes.\n\
- Output ONLY the polished text.{}{}{}",
            tone_block, denglisch_block, context_block, glossary_block
        ),
        CleanupLevel::Raw => String::new(),
    }
}

async fn chat_via_openrouter(
    system_prompt: &str,
    user_content: &str,
    config: &OndaConfig,
    max_tokens: u32,
    strip_quotes: bool,
) -> Result<(String, u64, String), String> {
    let started = Instant::now();
    let client = shared_http_client();
    let model = if config.openrouter_model.trim().is_empty() {
        "google/gemini-2.5-flash-lite".to_string()
    } else {
        config.openrouter_model.trim().to_string()
    };

    let payload = json!({
        "model": model,
        "temperature": 0.0,
        "max_tokens": max_tokens,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });

    let resp = client
        .post("https://openrouter.ai/api/v1/chat/completions")
        .bearer_auth(config.openrouter_api_key.trim())
        .header("HTTP-Referer", "https://github.com/c3dn/onda")
        .header("X-Title", "Onda")
        .timeout(Duration::from_secs(18))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("OpenRouter nicht erreichbar: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("OpenRouter Fehler: HTTP {}", resp.status()));
    }

    let parsed: ChatResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ungültige OpenRouter-Antwort: {}", e))?;

    let content = parsed
        .choices
        .first()
        .map(|c| {
            if strip_quotes {
                strip_think_tags(&c.message.content)
            } else {
                strip_think_tags_only(&c.message.content)
            }
        })
        .unwrap_or_default();

    if content.is_empty() {
        return Err("Leere OpenRouter-Antwort".to_string());
    }

    Ok((content, started.elapsed().as_millis() as u64, model))
}

async fn chat_via_local_llama(
    system_prompt: &str,
    user_content: &str,
    max_tokens: u32,
    strip_quotes: bool,
) -> Result<(String, u64), String> {
    let started = Instant::now();
    let client = shared_http_client();

    let payload = json!({
        "model": "local-cleanup",
        "temperature": 0.0,
        "max_tokens": max_tokens,
        "chat_template_kwargs": { "enable_thinking": false },
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });

    let url = format!("http://127.0.0.1:{}/v1/chat/completions", LLAMA_PORT);
    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(30))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Cleanup-Server nicht erreichbar: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Cleanup-Server Fehler: HTTP {}", resp.status()));
    }

    let parsed: ChatResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ungültige Cleanup-Antwort: {}", e))?;

    let content = parsed
        .choices
        .first()
        .map(|c| {
            if strip_quotes {
                strip_think_tags(&c.message.content)
            } else {
                strip_think_tags_only(&c.message.content)
            }
        })
        .unwrap_or_default();

    if content.is_empty() {
        return Err("Leere Cleanup-Antwort".to_string());
    }

    Ok((content, started.elapsed().as_millis() as u64))
}

#[allow(clippy::too_many_arguments)]
async fn cleanup_via_openrouter(
    raw_text: &str,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    custom_instruction: Option<&str>,
    active_app: Option<&str>,
    recent_context: Option<&str>,
) -> Result<(String, u64, String), String> {
    let system_prompt = build_cleanup_system_prompt(
        config.cleanup_level,
        dictionary,
        tone,
        custom_instruction,
        active_app,
        recent_context,
    );
    chat_via_openrouter(&system_prompt, raw_text, config, 1024, true).await
}

#[allow(clippy::too_many_arguments)]
async fn cleanup_via_local_llama(
    raw_text: &str,
    level: CleanupLevel,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    custom_instruction: Option<&str>,
    active_app: Option<&str>,
    recent_context: Option<&str>,
) -> Result<(String, u64), String> {
    let system_prompt = build_cleanup_system_prompt(
        level,
        dictionary,
        tone,
        custom_instruction,
        active_app,
        recent_context,
    );
    chat_via_local_llama(&system_prompt, raw_text, 1024, true).await
}

/// Zero-latency (< 1 ms, 0 MB VRAM) deterministic cleanup in pure Rust:
/// - removes German/English spoken filler words with clean word boundaries
/// - removes immediate duplicate words ("ich ich" -> "ich")
/// - fixes spacing before punctuation (" ," -> ",")
/// - capitalizes first letter & sentence starts (Unicode-aware for Ä/Ö/Ü)
/// - preserves custom dictionary casing
pub fn instant_cleanup_rust(text: &str, dictionary: &[DictionaryTerm]) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let raw_tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut kept: Vec<String> = Vec::with_capacity(raw_tokens.len());

    let mut i = 0;
    while i < raw_tokens.len() {
        let tok = raw_tokens[i];
        let (lead, core, trail) = split_token_affixes(tok);
        let lower_core = core.to_lowercase();

        if !core.is_empty() && is_spoken_filler(&lower_core) {
            // Check if this filler was wrapped in parenthetical commas (", ähm,")
            let prev_had_comma = kept
                .last()
                .map(|p| p == "," || p.ends_with(','))
                .unwrap_or(false);
            let filler_has_comma = trail.contains(',') || lead.contains(',');
            let next_is_comma = raw_tokens
                .get(i + 1)
                .map(|n| *n == "," || n.starts_with(','))
                .unwrap_or(false);

            if prev_had_comma && (filler_has_comma || next_is_comma) {
                if let Some(last) = kept.last_mut() {
                    if last == "," {
                        kept.pop();
                    } else if last.ends_with(',') {
                        last.pop();
                    }
                }
                // Also consume a standalone trailing comma that closed the parenthetical filler
                if !filler_has_comma && raw_tokens.get(i + 1).copied() == Some(",") {
                    i += 1;
                }
            }

            // Preserve sentence-ending punctuation if a filler sits at the end of a sentence (e.g. "gehe ähm.")
            if let Some(end_ch) = trail
                .chars()
                .find(|c| matches!(c, '.' | '!' | '?'))
                .filter(|_| trail != "..." && trail != "..")
            {
                if let Some(last) = kept.last_mut() {
                    if !last.ends_with(|c: char| matches!(c, '.' | '!' | '?')) {
                        last.push(end_ch);
                    }
                }
            }

            i += 1;
            continue;
        }

        // Remove immediate duplicate words ("ich ich" -> "ich", "the the" -> "the")
        if let Some(prev) = kept.last_mut() {
            let (prev_lead, prev_core, prev_trail) = split_token_affixes(prev);
            if prev_trail.is_empty()
                && lead.is_empty()
                && !prev_core.is_empty()
                && prev_core.chars().all(|c| c.is_alphabetic())
                && prev_core.to_lowercase() == lower_core
            {
                // Preserve capitalization from first occurrence and trailing punctuation from second
                let preserved_core = if prev_core
                    .chars()
                    .next()
                    .map(|c| c.is_uppercase())
                    .unwrap_or(false)
                {
                    prev_core.to_string()
                } else {
                    core.to_string()
                };
                *prev = format!("{}{}{}", prev_lead, preserved_core, trail);
                i += 1;
                continue;
            }
        }

        kept.push(tok.to_string());
        i += 1;
    }

    let joined = kept.join(" ");
    let punct_fixed = fix_punctuation_spacing(&joined);
    let tech_normalized = normalize_denglisch_tech_terms(&punct_fixed);
    let capitalized = capitalize_sentences(&tech_normalized);
    apply_dictionary_casing(&capitalized, dictionary)
}

fn is_spoken_filler(lower_word: &str) -> bool {
    matches!(
        lower_word,
        "äh" | "ähh"
            | "ähhh"
            | "ähm"
            | "ähem"
            | "öhm"
            | "öhmm"
            | "öh"
            | "hm"
            | "hmm"
            | "hmmm"
            | "hmhm"
            | "mhm"
            | "uhm"
            | "um"
            | "umm"
            | "uh"
            | "uhh"
            | "uhhh"
            | "erm"
            | "errm"
    )
}

fn split_token_affixes(token: &str) -> (&str, &str, &str) {
    let mut start = token.len();
    for (idx, ch) in token.char_indices() {
        if ch.is_alphanumeric() {
            start = idx;
            break;
        }
    }
    if start == token.len() {
        return (token, "", "");
    }
    let mut end = start;
    for (idx, ch) in token[start..].char_indices() {
        if ch.is_alphanumeric() {
            end = start + idx + ch.len_utf8();
        }
    }
    (&token[..start], &token[start..end], &token[end..])
}

fn fix_punctuation_spacing(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_was_space = false;

    for ch in input.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !prev_was_space {
                out.push(' ');
                prev_was_space = true;
            }
            continue;
        }

        if matches!(ch, ',' | '.' | '!' | '?' | ':' | ';') {
            if prev_was_space {
                out.pop();
            }
            // Avoid accidental duplicate commas or ",."
            if let Some(last) = out.chars().last() {
                if last == ',' && matches!(ch, ',' | '.' | '!' | '?') {
                    out.pop();
                } else if matches!(last, '.' | '!' | '?') && ch == ',' {
                    prev_was_space = false;
                    continue;
                }
            }
            out.push(ch);
            prev_was_space = false;
        } else {
            out.push(ch);
            prev_was_space = false;
        }
    }

    // Strip orphaned leading commas/semicolons left behind after removing a leading filler
    out.trim_start_matches(|c: char| matches!(c, ',' | ';' | ':' | ' '))
        .trim_end()
        .to_string()
}

const DENGLISCH_TECH_TERMS: &[(&str, &str)] = &[
    // Longest / multi-word unambiguous compounds first
    ("visual studio code", "Visual Studio Code"),
    ("in-place updates", "In-Place-Updates"),
    ("in place updates", "In-Place-Updates"),
    ("in-place update", "In-Place-Update"),
    ("in place update", "In-Place-Update"),
    ("merge requests", "Merge Requests"),
    ("merge request", "Merge Request"),
    ("pull requests", "Pull Requests"),
    ("pull request", "Pull Request"),
    ("apple silicon", "Apple Silicon"),
    ("code review", "Code Review"),
    ("whisper cpp", "whisper.cpp"),
    ("whisper.cpp", "whisper.cpp"),
    ("open router", "OpenRouter"),
    ("tailwindcss", "Tailwind CSS"),
    ("postgresql", "PostgreSQL"),
    ("typescript", "TypeScript"),
    ("javascript", "JavaScript"),
    ("openrouter", "OpenRouter"),
    ("llama cpp", "llama.cpp"),
    ("llama.cpp", "llama.cpp"),
    ("vs code", "VS Code"),
    ("graphql", "GraphQL"),
    ("chatgpt", "ChatGPT"),
    ("next.js", "Next.js"),
    ("node.js", "Node.js"),
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("vscode", "VS Code"),
    ("openai", "OpenAI"),
    ("ipados", "iPadOS"),
    ("iphone", "iPhone"),
    ("nextjs", "Next.js"),
    ("nodejs", "Node.js"),
    ("devops", "DevOps"),
    ("macos", "macOS"),
    ("figma", "Figma"),
    ("oauth", "OAuth"),
    ("ipad", "iPad"),
    ("grpc", "gRPC"),
    ("ios", "iOS"),
];

fn normalize_denglisch_tech_terms(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut current = input.to_string();
    for (pattern, canonical) in DENGLISCH_TECH_TERMS {
        current = replace_phrase_case_insensitive(&current, pattern, canonical);
    }
    current
}

fn should_preserve_token_casing(token: &str) -> bool {
    let core = token
        .trim_start_matches(|c: char| matches!(c, '"' | '\'' | '(' | '[' | '{' | '„' | '«' | '“'))
        .trim_end_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | '!' | '?' | ':' | ';' | '"' | '\'' | ')' | ']' | '}' | '»' | '”'
            )
        });
    if core.is_empty() {
        return true;
    }
    // Preserve CLI flags, paths, URLs, emails, snake_case, and dot-identifiers
    if core.starts_with('-')
        || core.starts_with('/')
        || core.starts_with('.')
        || core.starts_with('~')
        || core.contains("://")
        || core.contains('/')
        || core.contains('\\')
        || core.contains('@')
        || core.contains('_')
        || core.contains('.')
    {
        return true;
    }
    // Preserve mixedCase / camelCase identifiers that already contain an internal uppercase char
    // (e.g. macOS, iOS, iPhone, useEffect, eBay, gRPC)
    let mut chars = core.chars();
    if chars.next().is_some() && chars.any(|c| c.is_uppercase()) {
        return true;
    }
    false
}

fn token_ends_sentence(token: &str) -> bool {
    let trimmed =
        token.trim_end_matches(|c: char| matches!(c, '"' | '\'' | ')' | ']' | '»' | '”'));
    trimmed.ends_with('.') || trimmed.ends_with('!') || trimmed.ends_with('?')
}

fn capitalize_first_alpha(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    let mut done = false;
    for ch in token.chars() {
        if !done && ch.is_alphabetic() {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            done = true;
        } else {
            out.push(ch);
        }
    }
    out
}

fn capitalize_sentences(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = true;
    let mut idx = 0;

    while idx < input.len() {
        let rest = &input[idx..];
        if let Some(ws_len) = rest
            .char_indices()
            .find(|(_, c)| !c.is_whitespace())
            .map(|(i, _)| i)
        {
            if ws_len > 0 {
                out.push_str(&rest[..ws_len]);
                idx += ws_len;
                continue;
            }
        } else {
            out.push_str(rest);
            break;
        }

        let tok_len = rest
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map(|(i, _)| i)
            .unwrap_or(rest.len());
        let token = &rest[..tok_len];

        if capitalize_next {
            if should_preserve_token_casing(token) {
                out.push_str(token);
            } else {
                out.push_str(&capitalize_first_alpha(token));
            }
            capitalize_next = false;
        } else {
            out.push_str(token);
        }

        if token_ends_sentence(token) {
            capitalize_next = true;
        }

        idx += tok_len;
    }

    out
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let n_bytes = needle.as_bytes();
    if n_bytes.is_empty() || haystack.len() < n_bytes.len() {
        return None;
    }
    for (idx, _) in haystack.char_indices() {
        if idx + n_bytes.len() <= haystack.len()
            && haystack.as_bytes()[idx..idx + n_bytes.len()].eq_ignore_ascii_case(n_bytes)
        {
            return Some(idx);
        }
    }
    None
}

fn extract_phonetic_aliases(hint: &str) -> Vec<&str> {
    let trimmed = hint.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let after_marker = if let Some(pos) = find_ascii_case_insensitive(trimmed, "statt:") {
        &trimmed[pos + "statt:".len()..]
    } else if let Some(pos) = find_ascii_case_insensitive(trimmed, "aliases:") {
        &trimmed[pos + "aliases:".len()..]
    } else if let Some(pos) = find_ascii_case_insensitive(trimmed, "alias:") {
        &trimmed[pos + "alias:".len()..]
    } else if let Some(pos) = trimmed.find('=') {
        &trimmed[pos + 1..]
    } else {
        return Vec::new();
    };

    after_marker
        .split(|c| matches!(c, ',' | ';' | '|'))
        .map(|s| s.trim().trim_matches(|c| matches!(c, '"' | '\'')))
        .filter(|s| s.chars().count() >= 2)
        .collect()
}

fn apply_dictionary_casing(input: &str, dictionary: &[DictionaryTerm]) -> String {
    if dictionary.is_empty() || input.is_empty() {
        return input.to_string();
    }

    // Collect both canonical terms and phonetic aliases (from hint `statt:` / `=`),
    // applying longer phrases first so multi-word entries take priority.
    let mut replacements: Vec<(&str, &str)> = Vec::new();
    for entry in dictionary {
        let term = entry.term.trim();
        if term.is_empty() {
            continue;
        }
        replacements.push((term, term));
        for alias in extract_phonetic_aliases(&entry.hint) {
            replacements.push((alias, term));
        }
    }
    replacements.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));

    let mut current = input.to_string();
    for (pattern, canonical) in replacements {
        current = replace_phrase_case_insensitive(&current, pattern, canonical);
    }
    current
}

pub fn join_streaming_segments(segments: &[String]) -> String {
    segments
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn apply_snippets(text: &str, snippets: &[SnippetItem]) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let normalized_full = trimmed
        .trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ','))
        .to_lowercase();

    for snippet in snippets {
        let trig = snippet.trigger.trim().to_lowercase();
        if trig.is_empty() {
            continue;
        }
        if normalized_full == trig {
            return snippet.replacement.clone();
        }
    }

    // Also support inline replacement when trigger appears as a standalone phrase
    let mut result = trimmed.to_string();
    for snippet in snippets {
        let trig = snippet.trigger.trim();
        if trig.chars().count() >= 4 {
            result = replace_phrase_case_insensitive(&result, trig, &snippet.replacement);
        }
    }

    result
}

fn replace_phrase_case_insensitive(text: &str, trigger: &str, replacement: &str) -> String {
    let text_chars: Vec<char> = text.chars().collect();
    let trig_lower: Vec<char> = trigger.to_lowercase().chars().collect();
    let trig_len = trig_lower.len();
    if trig_len == 0 || text_chars.len() < trig_len {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    let mut i = 0;

    while i < text_chars.len() {
        if i + trig_len <= text_chars.len() {
            let before_ok = i == 0 || !text_chars[i - 1].is_alphanumeric();
            let after_ok =
                i + trig_len == text_chars.len() || !text_chars[i + trig_len].is_alphanumeric();
            if before_ok && after_ok {
                let matches = text_chars[i..i + trig_len]
                    .iter()
                    .zip(trig_lower.iter())
                    .all(|(tc, lc)| {
                        let mut lower_it = tc.to_lowercase();
                        lower_it.next() == Some(*lc) && lower_it.next().is_none()
                    });
                if matches {
                    out.push_str(replacement);
                    i += trig_len;
                    continue;
                }
            }
        }
        out.push(text_chars[i]);
        i += 1;
    }

    out
}

pub fn calculate_wpm(text: &str, duration_ms: u64) -> u32 {
    if duration_ms < 500 {
        return 0;
    }
    let word_count = text.split_whitespace().count();
    ((word_count as f64) / (duration_ms as f64 / 60_000.0)).round() as u32
}

#[allow(clippy::too_many_arguments)]
pub fn build_entry(
    audio: &RecordedAudio,
    raw_text: String,
    cleanup: CleanupOutcome,
    stt_ms: u64,
    config: &OndaConfig,
    is_sandbox: bool,
    active_app: Option<String>,
    applied_tone: AppTone,
    is_command_mode: bool,
) -> DictationEntry {
    let stt_model = match config.stt_provider {
        SttProvider::Groq => effective_groq_stt_model(config),
        SttProvider::Local => config.selected_stt_model.clone(),
    };

    let spoken_for_wpm = if is_command_mode {
        raw_text.as_str()
    } else {
        cleanup.text.as_str()
    };
    let wpm = calculate_wpm(spoken_for_wpm, audio.duration_ms);

    DictationEntry {
        id: Uuid::new_v4().to_string(),
        created_at: Utc::now().to_rfc3339(),
        raw_text,
        cleaned_text: cleanup.text.clone(),
        applied_text: cleanup.text,
        cleanup_level: config.cleanup_level,
        language: config.language,
        duration_ms: audio.duration_ms,
        stt_ms,
        llm_ms: cleanup.ms,
        total_ms: stt_ms + cleanup.ms,
        stt_model,
        llm_model: cleanup.model_name,
        used_ai_cleanup: cleanup.used_ai_cleanup,
        reverted_to_raw: false,
        is_sandbox,
        stt_provider_label: stt_provider_label(config),
        cleanup_provider_label: cleanup.provider_label,
        active_app,
        applied_tone,
        is_command_mode,
        wpm,
    }
}

fn remove_case_insensitive_literal(text: &str, needle: &str) -> String {
    let text_chars: Vec<char> = text.chars().collect();
    let needle_lower: Vec<char> = needle.to_lowercase().chars().collect();
    let n_len = needle_lower.len();
    if n_len == 0 || text_chars.len() < n_len {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text_chars.len() {
        if i + n_len <= text_chars.len() {
            let matches = text_chars[i..i + n_len]
                .iter()
                .zip(needle_lower.iter())
                .all(|(tc, lc)| {
                    let mut lower_it = tc.to_lowercase();
                    lower_it.next() == Some(*lc) && lower_it.next().is_none()
                });
            if matches {
                i += n_len;
                continue;
            }
        }
        out.push(text_chars[i]);
        i += 1;
    }
    out
}

fn normalize_for_echo_check(text: &str) -> String {
    text.trim()
        .trim_matches(|c: char| matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | '"' | '\''))
        .to_lowercase()
}

fn sanitize_whisper_text(text: &str) -> String {
    let mut s = text.trim().to_string();
    for artifact in [
        "[BLANK_AUDIO]",
        "[Musik]",
        "(Musik)",
        "[Music]",
        "(Music)",
        "[Silence]",
        "[Stille]",
        "[Applaus]",
        "(Applaus)",
        "[Applause]",
        "(Applause)",
        "[Lachen]",
        "(Lachen)",
        "[Laughter]",
        "(Laughter)",
        "Untertitel der Amara.org-Community",
        "Untertitel der Amara.org Community",
        "Vielen Dank fürs Zuschauen!",
        "Vielen Dank fürs Zuschauen.",
        "Vielen Dank fürs Zuschauen",
    ] {
        s = remove_case_insensitive_literal(&s, artifact);
    }

    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return String::new();
    }

    // Strip full static seed sentence if Whisper echoed it as a prefix before real speech
    for seed in [DENGLISCH_SEED_TECHNICAL, DENGLISCH_SEED_GENERAL] {
        s = remove_case_insensitive_literal(&s, seed);
    }
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return String::new();
    }

    // Discard partial seed-prompt echoes on silence (require >= 20 chars & >= 4 words to avoid
    // ever discarding legitimate short phrases like "Pull Request" or "das Update")
    let norm = normalize_for_echo_check(&s);
    if norm.is_empty() || s.eq_ignore_ascii_case("Begriffe:") {
        return String::new();
    }
    let word_count = norm.split_whitespace().count();
    if norm.chars().count() >= 20 && word_count >= 4 {
        let tech_norm = normalize_for_echo_check(DENGLISCH_SEED_TECHNICAL);
        let gen_norm = normalize_for_echo_check(DENGLISCH_SEED_GENERAL);
        if tech_norm.contains(&norm) || gen_norm.contains(&norm) {
            return String::new();
        }
    }

    s
}

fn sanitize_llama_asr_text(text: &str) -> String {
    let mut s = strip_think_tags_only(text);
    // If an older llama.cpp build did not separate the language tag into `reasoning_content`,
    // Qwen3-ASR outputs `language <Lang><asr_text><transcript>`. Keep only the transcript.
    if let Some((_, after)) = s.rsplit_once("<asr_text>") {
        s = after.trim().to_string();
    }
    // Pure silence can occasionally yield a bare `language None` / `language <Name>` marker.
    let lower = s.to_lowercase();
    if lower == "language none"
        || (lower.starts_with("language ") && lower.split_whitespace().count() == 2)
    {
        return String::new();
    }
    sanitize_whisper_text(&s)
}

fn strip_think_tags_only(text: &str) -> String {
    let mut s = text.trim().to_string();
    // Qwen3 / Qwen3.5 / DeepSeek `<think>...</think>` blocks
    while let (Some(start), Some(end)) = (s.find("<think>"), s.find("</think>")) {
        if end > start {
            s.replace_range(start..end + "</think>".len(), "");
        } else {
            break;
        }
    }
    // Gemma 4 `<|channel>thought\n...<channel|>` blocks
    while let Some(start) = s.find("<|channel>thought") {
        if let Some(rel_end) = s[start..].find("<channel|>") {
            let end = start + rel_end + "<channel|>".len();
            s.replace_range(start..end, "");
        } else {
            break;
        }
    }
    s.trim().to_string()
}

fn strip_think_tags(text: &str) -> String {
    strip_think_tags_only(text)
        .trim_matches('"')
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(terms: &[&str]) -> Vec<DictionaryTerm> {
        terms
            .iter()
            .map(|t| DictionaryTerm {
                id: "1".into(),
                term: (*t).into(),
                hint: String::new(),
                created_at: String::new(),
            })
            .collect()
    }

    #[test]
    fn instant_cleanup_handles_fillers_dupes_punct_caps_and_dictionary() {
        let d = dict(&["Onda", "Tauri", "nyxta.dev"]);
        let res = instant_cleanup_rust(
            "ähm, ich ich wollte sagen , das ist , äh , richtig mit onda und tauri ! er geht zu nyxta.dev .",
            &d,
        );
        assert_eq!(
            res,
            "Ich wollte sagen, das ist richtig mit Onda und Tauri! Er geht zu nyxta.dev."
        );
    }

    #[test]
    fn instant_cleanup_preserves_terminal_punct_and_umlaut_caps() {
        let res = instant_cleanup_rust("um, ärgerlich ähm. öfters! über?", &[]);
        assert_eq!(res, "Ärgerlich. Öfters! Über?");
    }

    #[test]
    fn legacy_config_deserializes_with_defaults() {
        let legacy_json = r#"{
            "onboardingCompleted": true,
            "hotkey": "Alt+Space",
            "hotkeyMode": "pushToTalk",
            "language": "auto",
            "cleanupLevel": "light",
            "selectedSttModel": "whisper-large-v3-turbo-q5_0",
            "selectedLlmModel": "qwen3-4b-q4_k_m",
            "enableAiCleanup": true,
            "gpuBackend": "cuda",
            "microphoneName": null,
            "autoPaste": true,
            "restoreClipboard": true,
            "showPill": true,
            "launchAtLogin": false,
            "theme": "dark"
        }"#;
        let cfg: OndaConfig = serde_json::from_str(legacy_json).expect("legacy config must load");
        assert_eq!(cfg.stt_provider, SttProvider::Local);
        assert_eq!(cfg.cleanup_provider, CleanupProvider::Instant);
        assert_eq!(cfg.openrouter_model, "google/gemini-2.5-flash-lite");
        assert_eq!(cfg.idle_unload_minutes, 5);
        assert!(cfg.streaming_enabled);
        assert_eq!(cfg.command_hotkey, "Control+Shift+Space");
        assert!(cfg.command_mode_enabled);
        assert!(!cfg.whisper_mode);
        assert!(cfg.app_aware_styles);
        assert_eq!(cfg.app_style_rules.len(), 3);
    }

    #[test]
    fn legacy_history_entry_deserializes_with_defaults() {
        let legacy_json = r#"{
            "id": "abc",
            "createdAt": "2026-01-01T00:00:00Z",
            "rawText": "hallo",
            "cleanedText": "Hallo.",
            "appliedText": "Hallo.",
            "cleanupLevel": "light",
            "language": "de",
            "durationMs": 1200,
            "sttMs": 140,
            "llmMs": 0,
            "totalMs": 140,
            "sttModel": "whisper-large-v3-turbo-q5_0",
            "llmModel": null,
            "usedAiCleanup": false,
            "revertedToRaw": false,
            "isSandbox": false
        }"#;
        let entry: DictationEntry =
            serde_json::from_str(legacy_json).expect("legacy history must load");
        assert_eq!(entry.stt_provider_label, "");
        assert_eq!(entry.cleanup_provider_label, "");
        assert_eq!(entry.active_app, None);
        assert_eq!(entry.applied_tone, AppTone::Default);
        assert!(!entry.is_command_mode);
        assert_eq!(entry.wpm, 0);
    }

    #[test]
    fn calculates_wpm_accurately_and_ignores_short_clips() {
        // 15 words in 6_000 ms (0.1 min) => 150 WPM
        let text = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen";
        assert_eq!(calculate_wpm(text, 6_000), 150);

        // Under 500 ms => 0
        assert_eq!(calculate_wpm("hello world", 499), 0);

        // Empty text => 0
        assert_eq!(calculate_wpm("   ", 5_000), 0);
    }

    #[test]
    fn cleanup_system_prompt_injects_tone_and_custom_instruction() {
        let prompt = build_cleanup_system_prompt(
            CleanupLevel::Light,
            &[],
            AppTone::Technical,
            Some("Prefer Rust idioms"),
            Some("cursor"),
            Some("Wir arbeiten am Swarm UI"),
        );
        assert!(prompt.contains("camelCase"));
        assert!(prompt.contains("snake_case"));
        assert!(prompt.contains("Prefer Rust idioms"));
        assert!(prompt.contains("<context>"));
        assert!(prompt.contains("Active app: cursor"));
        assert!(prompt.contains("Wir arbeiten am Swarm UI"));
        assert!(prompt.contains("NEVER translate English terms into German"));
        assert!(prompt.contains("Pool Request"));
    }

    #[test]
    fn stt_prompt_builder_uses_denglisch_seed_budget_and_tail_last() {
        let terms: Vec<DictionaryTerm> = (0..40)
            .map(|i| DictionaryTerm {
                id: format!("{}", i),
                term: format!("CustomTerm{:02}", i),
                hint: String::new(),
                created_at: String::new(),
            })
            .collect();
        let long_ctx = "Das ist ein sehr langer vorheriger Satz mit vielen Wörtern über das Backend, \
            damit wir testen können, dass wirklich nur das rechte Ende der letzten zweihundert Zeichen \
            am Ende des Prompts landet und die wichtigsten Begriffe wie Pull Request und In-Place-Update bleiben.";

        let prompt = build_stt_prompt(
            DictationLanguage::DeEn,
            AppTone::Technical,
            &terms,
            Some(long_ctx),
        )
        .expect("DeEn prompt must be built");

        assert!(prompt.chars().count() <= STT_PROMPT_MAX_CHARS);
        assert!(prompt.starts_with(DENGLISCH_SEED_TECHNICAL));
        assert!(prompt.contains("Begriffe: CustomTerm00, CustomTerm01"));
        assert!(prompt.ends_with("Pull Request und In-Place-Update bleiben."));

        // General tone uses non-technical seed
        let general_prompt = build_stt_prompt(
            DictationLanguage::DeEn,
            AppTone::Casual,
            &[],
            None,
        )
        .expect("General DeEn prompt must be built");
        assert_eq!(general_prompt, DENGLISCH_SEED_GENERAL);

        // Pure English without dictionary or context emits no Denglisch seed
        assert_eq!(
            build_stt_prompt(DictationLanguage::En, AppTone::Technical, &[], None),
            None
        );

        // Auto mode includes seed only when prior_context is empty
        let auto_no_ctx = build_stt_prompt(DictationLanguage::Auto, AppTone::Default, &[], None);
        assert_eq!(auto_no_ctx.as_deref(), Some(DENGLISCH_SEED_GENERAL));
        let auto_with_ctx = build_stt_prompt(
            DictationLanguage::Auto,
            AppTone::Default,
            &[],
            Some("Already talking in English"),
        );
        assert_eq!(auto_with_ctx.as_deref(), Some("Already talking in English"));
    }

    #[test]
    fn language_and_beam_mapping_for_de_en_and_backends() {
        assert_eq!(local_whisper_language(DictationLanguage::DeEn), "de");
        assert_eq!(local_whisper_language(DictationLanguage::De), "de");
        assert_eq!(local_whisper_language(DictationLanguage::En), "en");
        assert_eq!(local_whisper_language(DictationLanguage::Auto), "auto");

        assert_eq!(groq_whisper_language(DictationLanguage::DeEn), Some("de"));
        assert_eq!(groq_whisper_language(DictationLanguage::De), Some("de"));
        assert_eq!(groq_whisper_language(DictationLanguage::En), Some("en"));
        assert_eq!(groq_whisper_language(DictationLanguage::Auto), None);

        assert_eq!(local_whisper_beam_params(GpuBackend::Cuda, false), ("5", "5"));
        assert_eq!(local_whisper_beam_params(GpuBackend::Metal, true), ("3", "3"));
        assert_eq!(local_whisper_beam_params(GpuBackend::Vulkan, false), ("5", "5"));
        assert_eq!(local_whisper_beam_params(GpuBackend::Cpu, false), ("2", "2"));
        assert_eq!(local_whisper_beam_params(GpuBackend::Cpu, true), ("2", "2"));
    }

    #[test]
    fn sanitize_whisper_strips_german_hallucinations_and_seed_echoes() {
        assert_eq!(
            sanitize_whisper_text("[Applaus] Vielen Dank fürs Zuschauen! (Lachen)"),
            ""
        );
        assert_eq!(
            sanitize_whisper_text("Untertitel der Amara.org-Community"),
            ""
        );
        assert_eq!(sanitize_whisper_text(DENGLISCH_SEED_TECHNICAL), "");
        assert_eq!(
            sanitize_whisper_text("Lass uns das UI in Figma designen."),
            ""
        );
        assert_eq!(
            sanitize_whisper_text(&format!("{} Hallo Welt.", DENGLISCH_SEED_GENERAL)),
            "Hallo Welt."
        );
        // Short legitimate dictations must NOT be discarded
        assert_eq!(sanitize_whisper_text("Pull Request"), "Pull Request");
        assert_eq!(sanitize_whisper_text("das Update"), "das Update");
        assert_eq!(
            sanitize_whisper_text("Hey, lass uns das UI noch mal in Figma reviewen."),
            "Hey, lass uns das UI noch mal in Figma reviewen."
        );
    }

    #[test]
    fn instant_cleanup_preserves_camelcase_and_normalizes_denglisch_terms() {
        let res = instant_cleanup_rust(
            "ähhh macos und typescript sind gut. useEffect läuft in vscode! \
             wir machen ein in place update per pull request auf github in figma und whisper.cpp.",
            &[],
        );
        assert_eq!(
            res,
            "macOS und TypeScript sind gut. useEffect läuft in VS Code! \
             Wir machen ein In-Place-Update per Pull Request auf GitHub in Figma und whisper.cpp."
        );

        let mixed = instant_cleanup_rust(
            "iOS und iPhone laufen. gRPC über eBay. https://nyxta.dev/docs ist live. öhmm halt quasi gut.",
            &[],
        );
        assert_eq!(
            mixed,
            "iOS und iPhone laufen. gRPC über eBay. https://nyxta.dev/docs ist live. Halt quasi gut."
        );
    }

    #[test]
    fn instant_cleanup_applies_phonetic_aliases_from_dictionary_hint() {
        let dictionary = vec![
            DictionaryTerm {
                id: "1".into(),
                term: "Wispr Flow".into(),
                hint: "statt: Wisper Flow, Flüster Flow".into(),
                created_at: String::new(),
            },
            DictionaryTerm {
                id: "2".into(),
                term: "Swarm".into(),
                hint: "= Schwarm".into(),
                created_at: String::new(),
            },
            DictionaryTerm {
                id: "3".into(),
                term: "Onda".into(),
                hint: "Name dieser App".into(),
                created_at: String::new(),
            },
        ];

        let res = instant_cleanup_rust(
            "wisper flow und flüster flow starten in den schwarm mit onda. Name dieser App bleibt unberührt.",
            &dictionary,
        );
        assert_eq!(
            res,
            "Wispr Flow und Wispr Flow starten in den Swarm mit Onda. Name dieser App bleibt unberührt."
        );
    }

    #[test]
    fn encode_base64_matches_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn llama_asr_context_and_sanitization_handle_qwen3_asr_output() {
        let d = dict(&["Onda", "RTX 5080", "onda"]);
        assert_eq!(
            build_llama_asr_context(&d, Some("Vorheriger Satz.")),
            "Onda, RTX 5080\nVorheriger Satz."
        );
        assert_eq!(build_llama_asr_context(&[], None), "");

        assert_eq!(
            sanitize_llama_asr_text("language German<asr_text>Wir testen Onda auf der 5080."),
            "Wir testen Onda auf der 5080."
        );
        assert_eq!(sanitize_llama_asr_text("language None"), "");
        assert_eq!(sanitize_llama_asr_text("language German"), "");
        assert_eq!(
            sanitize_llama_asr_text("<think>language German</think>Hallo Welt."),
            "Hallo Welt."
        );
    }

    #[test]
    fn strip_think_tags_handles_qwen_and_gemma4_channels() {
        assert_eq!(
            strip_think_tags_only("<think>\nkurzer gedanke\n</think>\nHallo Welt."),
            "Hallo Welt."
        );
        assert_eq!(
            strip_think_tags_only("<|channel>thought\nprüfe grammatik\n<channel|>Hallo Welt."),
            "Hallo Welt."
        );
        assert_eq!(
            strip_think_tags("<|channel>thought\n<channel|>\"Bereinigter Text.\""),
            "Bereinigter Text."
        );
    }

    #[test]
    fn provider_labels_reflect_qwen3_asr_and_local_llm_families() {
        let mut cfg = OndaConfig::default();
        cfg.stt_provider = SttProvider::Local;
        cfg.gpu_backend = GpuBackend::Cuda;
        cfg.selected_stt_model = "qwen3-asr-1.7b-q8_0".to_string();
        assert_eq!(stt_provider_label(&cfg), "Qwen3-ASR CUDA");

        cfg.selected_stt_model = "whisper-large-v3-fp16".to_string();
        assert_eq!(stt_provider_label(&cfg), "Whisper CUDA");

        assert_eq!(
            local_llm_provider_label("gemma-4-12b-it-q4_k_m"),
            "Gemma 4 Lokal"
        );
        assert_eq!(
            local_llm_provider_label("qwen3.5-9b-q6_k"),
            "Qwen3.5 Lokal"
        );
        assert_eq!(local_llm_provider_label("qwen3-14b-q4_k_m"), "Qwen3 Lokal");
    }
}
