use crate::audio::RecordedAudio;
use crate::engine::{LLAMA_PORT, WHISPER_PORT};
use crate::types::{
    AppTone, CleanupLevel, CleanupProvider, DictationEntry, DictationLanguage, DictionaryTerm,
    GpuBackend, OndaConfig, SnippetItem, SttProvider,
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

pub fn stt_provider_label(config: &OndaConfig) -> String {
    match config.stt_provider {
        SttProvider::Groq => "Groq Turbo".to_string(),
        SttProvider::Local => match config.gpu_backend {
            GpuBackend::Cuda => "Whisper CUDA".to_string(),
            GpuBackend::Metal => "Whisper Metal".to_string(),
            GpuBackend::Vulkan => "Whisper Vulkan".to_string(),
            GpuBackend::Cpu => "Whisper CPU".to_string(),
        },
    }
}

pub async fn transcribe_wav(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
) -> Result<(String, u64), String> {
    transcribe_wav_with_context(wav_bytes, config, dictionary, None).await
}

pub async fn transcribe_wav_with_context(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    prior_context: Option<&str>,
) -> Result<(String, u64), String> {
    match config.stt_provider {
        SttProvider::Local => {
            transcribe_local_whisper(wav_bytes, config, dictionary, prior_context).await
        }
        SttProvider::Groq => {
            transcribe_groq_whisper(wav_bytes, config, dictionary, prior_context).await
        }
    }
}

fn build_stt_prompt(dictionary: &[DictionaryTerm], prior_context: Option<&str>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if !dictionary.is_empty() {
        let terms: Vec<&str> = dictionary
            .iter()
            .map(|d| d.term.trim())
            .filter(|t| !t.is_empty())
            .collect();
        if !terms.is_empty() {
            parts.push(terms.join(", "));
        }
    }
    if let Some(ctx) = prior_context {
        let trimmed = ctx.trim();
        if !trimmed.is_empty() {
            // Keep at most the last ~200 characters (UTF-8 safe) for smooth continuation
            let tail: String = trimmed
                .chars()
                .rev()
                .take(200)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            parts.push(tail);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(". "))
    }
}

async fn transcribe_local_whisper(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    prior_context: Option<&str>,
) -> Result<(String, u64), String> {
    let started = Instant::now();
    let client = shared_http_client();

    let lang = match config.language {
        DictationLanguage::Auto => "auto",
        DictationLanguage::De => "de",
        DictationLanguage::En => "en",
    };

    let mut form = multipart::Form::new()
        .part(
            "file",
            multipart::Part::bytes(wav_bytes)
                .file_name("dictation.wav")
                .mime_str("audio/wav")
                .map_err(|e| e.to_string())?,
        )
        .text("temperature", "0.0")
        .text("response_format", "json")
        .text("language", lang.to_string());

    if let Some(prompt) = build_stt_prompt(dictionary, prior_context) {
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

async fn transcribe_groq_whisper(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    prior_context: Option<&str>,
) -> Result<(String, u64), String> {
    let api_key = config.groq_api_key.trim();
    if api_key.is_empty() {
        return Err("Groq API-Key fehlt. Bitte in den Einstellungen hinterlegen.".to_string());
    }

    let started = Instant::now();
    let client = shared_http_client();

    let mut form = multipart::Form::new()
        .part(
            "file",
            multipart::Part::bytes(wav_bytes)
                .file_name("dictation.wav")
                .mime_str("audio/wav")
                .map_err(|e| e.to_string())?,
        )
        .text("model", "whisper-large-v3-turbo")
        .text("response_format", "json")
        .text("temperature", "0");

    match config.language {
        DictationLanguage::Auto => {}
        DictationLanguage::De => {
            form = form.text("language", "de");
        }
        DictationLanguage::En => {
            form = form.text("language", "en");
        }
    }

    if let Some(prompt) = build_stt_prompt(dictionary, prior_context) {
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

pub async fn cleanup_transcript(
    raw_text: &str,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    llama_running: bool,
    tone: AppTone,
    custom_instruction: Option<&str>,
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
            match cleanup_via_openrouter(raw_text, config, dictionary, tone, custom_instruction)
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
            )
            .await
            {
                Ok((text, ms)) => CleanupOutcome {
                    text,
                    ms,
                    used_ai_cleanup: true,
                    provider_label: "Qwen3 Lokal".to_string(),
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
                provider_label: "Qwen3 Lokal".to_string(),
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
                provider_label: "Qwen3 Lokal".to_string(),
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
        glossary_block.push_str("\n\n<glossary>\n");
        for item in dictionary {
            if item.hint.is_empty() {
                glossary_block.push_str(&format!("- {}\n", item.term));
            } else {
                glossary_block.push_str(&format!("- {} ({})\n", item.term, item.hint));
            }
        }
        glossary_block.push_str("</glossary>");
    }
    glossary_block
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

fn build_cleanup_system_prompt(
    level: CleanupLevel,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    custom_instruction: Option<&str>,
) -> String {
    let glossary_block = build_glossary_block(dictionary);
    let tone_block = tone_guidance(tone, custom_instruction);

    match level {
        CleanupLevel::Light => format!(
            "You are Onda, an ultra-accurate dictation cleanup assistant for German and English (including mixed Denglisch). \
Clean up the user's raw speech transcript with LIGHT editing:\n\
- Remove filler words (äh, ähm, halt, quasi, um, uh, like when used as filler).\n\
- Resolve obvious spoken self-corrections (e.g. 'Dienstag, ne warte, Mittwoch' -> 'Mittwoch').\n\
- Fix capitalization, punctuation, and German compound words.\n\
- Preserve the speaker's exact wording, language, tone, and English technical terms.{}\n\
- Never translate, never answer questions inside the dictation, never add commentary or quotes.\n\
- Output ONLY the cleaned text.{}",
            tone_block, glossary_block
        ),
        CleanupLevel::Polished => format!(
            "You are Onda, an ultra-accurate dictation editor for German and English (including mixed Denglisch). \
Clean up the user's raw speech transcript into crisp, publication-ready text:\n\
- Remove all filler words, false starts, stutters, and repetitions.\n\
- Resolve self-corrections cleanly.\n\
- Smooth awkward spoken phrasing into clear, natural written prose while preserving 100% of the speaker's meaning and language.\n\
- Format clear lists or paragraphs if the speaker naturally listed points.{}\n\
- Never translate, never answer questions inside the dictation, never add commentary or quotes.\n\
- Output ONLY the polished text.{}",
            tone_block, glossary_block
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

async fn cleanup_via_openrouter(
    raw_text: &str,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    custom_instruction: Option<&str>,
) -> Result<(String, u64, String), String> {
    let system_prompt =
        build_cleanup_system_prompt(config.cleanup_level, dictionary, tone, custom_instruction);
    chat_via_openrouter(&system_prompt, raw_text, config, 512, true).await
}

async fn cleanup_via_local_llama(
    raw_text: &str,
    level: CleanupLevel,
    dictionary: &[DictionaryTerm],
    tone: AppTone,
    custom_instruction: Option<&str>,
) -> Result<(String, u64), String> {
    let system_prompt = build_cleanup_system_prompt(level, dictionary, tone, custom_instruction);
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
    let capitalized = capitalize_sentences(&punct_fixed);
    apply_dictionary_casing(&capitalized, dictionary)
}

fn is_spoken_filler(lower_word: &str) -> bool {
    matches!(
        lower_word,
        "äh" | "ähm"
            | "ähem"
            | "öhm"
            | "öh"
            | "hm"
            | "hmm"
            | "hmmm"
            | "mhm"
            | "uhm"
            | "um"
            | "umm"
            | "uh"
            | "uhh"
            | "erm"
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

fn capitalize_sentences(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = true;
    let mut saw_sentence_end = false;

    for ch in input.chars() {
        if capitalize_next && ch.is_alphabetic() {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            capitalize_next = false;
            saw_sentence_end = false;
        } else if matches!(ch, '.' | '!' | '?') {
            out.push(ch);
            saw_sentence_end = true;
        } else if ch.is_whitespace() {
            out.push(ch);
            if saw_sentence_end {
                capitalize_next = true;
                saw_sentence_end = false;
            }
        } else {
            out.push(ch);
            if !matches!(ch, '"' | '\'' | ')' | '»' | '”') {
                saw_sentence_end = false;
            }
        }
    }

    out
}

fn apply_dictionary_casing(input: &str, dictionary: &[DictionaryTerm]) -> String {
    if dictionary.is_empty() || input.is_empty() {
        return input.to_string();
    }

    // Apply longer terms first so multi-word glossary entries take priority
    let mut terms: Vec<&str> = dictionary
        .iter()
        .map(|d| d.term.trim())
        .filter(|t| !t.is_empty())
        .collect();
    terms.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));

    let mut current = input.to_string();
    for term in terms {
        current = replace_whole_term_case_insensitive(&current, term);
    }
    current
}

fn replace_whole_term_case_insensitive(text: &str, term: &str) -> String {
    let text_chars: Vec<char> = text.chars().collect();
    let term_lower: Vec<char> = term.to_lowercase().chars().collect();
    let term_len = term_lower.len();
    if term_len == 0 || text_chars.len() < term_len {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    let mut i = 0;

    while i < text_chars.len() {
        if i + term_len <= text_chars.len() {
            let before_ok = i == 0 || !text_chars[i - 1].is_alphanumeric();
            let after_ok =
                i + term_len == text_chars.len() || !text_chars[i + term_len].is_alphanumeric();

            if before_ok && after_ok {
                let matches = text_chars[i..i + term_len]
                    .iter()
                    .zip(term_lower.iter())
                    .all(|(tc, lc)| {
                        let mut lower_it = tc.to_lowercase();
                        lower_it.next() == Some(*lc) && lower_it.next().is_none()
                    });
                if matches {
                    out.push_str(term);
                    i += term_len;
                    continue;
                }
            }
        }
        out.push(text_chars[i]);
        i += 1;
    }

    out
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
        SttProvider::Groq => "whisper-large-v3-turbo".to_string(),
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
    ] {
        s = s.replace(artifact, "");
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_think_tags_only(text: &str) -> String {
    let mut s = text.trim().to_string();
    while let (Some(start), Some(end)) = (s.find("<think>"), s.find("</think>")) {
        if end > start {
            s.replace_range(start..end + "</think>".len(), "");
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
        );
        assert!(prompt.contains("camelCase"));
        assert!(prompt.contains("snake_case"));
        assert!(prompt.contains("Prefer Rust idioms"));
    }
}
