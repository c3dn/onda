use crate::audio::RecordedAudio;
use crate::engine::{LLAMA_PORT, WHISPER_PORT};
use crate::types::{
    CleanupLevel, DictationEntry, DictationLanguage, DictionaryTerm, OndaConfig, SnippetItem,
};
use chrono::Utc;
use reqwest::multipart;
use serde::Deserialize;
use serde_json::json;
use std::time::{Duration, Instant};
use uuid::Uuid;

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

pub async fn transcribe_wav(
    wav_bytes: Vec<u8>,
    config: &OndaConfig,
    dictionary: &[DictionaryTerm],
) -> Result<(String, u64), String> {
    let started = Instant::now();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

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

    if !dictionary.is_empty() {
        let prompt_terms: Vec<&str> = dictionary.iter().map(|d| d.term.as_str()).collect();
        form = form.text("prompt", prompt_terms.join(", "));
    }

    let url = format!("http://127.0.0.1:{}/inference", WHISPER_PORT);
    let resp = client
        .post(&url)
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

pub async fn cleanup_transcript(
    raw_text: &str,
    level: CleanupLevel,
    dictionary: &[DictionaryTerm],
) -> Result<(String, u64), String> {
    if level == CleanupLevel::Raw || raw_text.trim().is_empty() {
        return Ok((raw_text.to_string(), 0));
    }

    let started = Instant::now();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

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

    let system_prompt = match level {
        CleanupLevel::Light => format!(
            "You are Onda, an ultra-accurate local dictation cleanup assistant for German and English (including mixed Denglisch). \
Clean up the user's raw speech transcript with LIGHT editing:\n\
- Remove filler words (äh, ähm, halt, quasi, um, uh, like when used as filler).\n\
- Resolve obvious spoken self-corrections (e.g. 'Dienstag, ne warte, Mittwoch' -> 'Mittwoch').\n\
- Fix capitalization, punctuation, and German compound words.\n\
- Preserve the speaker's exact wording, language, tone, and English technical terms.\n\
- Never translate, never answer questions inside the dictation, never add commentary or quotes.\n\
- Output ONLY the cleaned text.{}",
            glossary_block
        ),
        CleanupLevel::Polished => format!(
            "You are Onda, an ultra-accurate local dictation editor for German and English (including mixed Denglisch). \
Clean up the user's raw speech transcript into crisp, publication-ready text:\n\
- Remove all filler words, false starts, stutters, and repetitions.\n\
- Resolve self-corrections cleanly.\n\
- Smooth awkward spoken phrasing into clear, natural written prose while preserving 100% of the speaker's meaning and language.\n\
- Format clear lists or paragraphs if the speaker naturally listed points.\n\
- Never translate, never answer questions inside the dictation, never add commentary or quotes.\n\
- Output ONLY the polished text.{}",
            glossary_block
        ),
        CleanupLevel::Raw => unreachable!(),
    };

    let payload = json!({
        "model": "local-cleanup",
        "temperature": 0.0,
        "max_tokens": 1024,
        "chat_template_kwargs": { "enable_thinking": false },
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": raw_text }
        ]
    });

    let url = format!("http://127.0.0.1:{}/v1/chat/completions", LLAMA_PORT);
    let resp = client
        .post(&url)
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
        .map(|c| strip_think_tags(&c.message.content))
        .unwrap_or_else(|| raw_text.to_string());

    let final_text = if content.is_empty() {
        raw_text.to_string()
    } else {
        content
    };

    Ok((final_text, started.elapsed().as_millis() as u64))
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
        if trig.len() >= 4 {
            let lower_result = result.to_lowercase();
            let lower_trig = trig.to_lowercase();
            if let Some(idx) = lower_result.find(&lower_trig) {
                let end = idx + lower_trig.len();
                let before_ok = idx == 0
                    || !result[..idx]
                        .chars()
                        .next_back()
                        .map(|c| c.is_alphanumeric())
                        .unwrap_or(false);
                let after_ok = end == result.len()
                    || !result[end..]
                        .chars()
                        .next()
                        .map(|c| c.is_alphanumeric())
                        .unwrap_or(false);
                if before_ok && after_ok {
                    result.replace_range(idx..end, &snippet.replacement);
                }
            }
        }
    }

    result
}

pub fn build_entry(
    audio: &RecordedAudio,
    raw_text: String,
    cleaned_text: String,
    stt_ms: u64,
    llm_ms: u64,
    used_ai_cleanup: bool,
    config: &OndaConfig,
    is_sandbox: bool,
) -> DictationEntry {
    DictationEntry {
        id: Uuid::new_v4().to_string(),
        created_at: Utc::now().to_rfc3339(),
        raw_text,
        cleaned_text: cleaned_text.clone(),
        applied_text: cleaned_text,
        cleanup_level: config.cleanup_level,
        language: config.language,
        duration_ms: audio.duration_ms,
        stt_ms,
        llm_ms,
        total_ms: stt_ms + llm_ms,
        stt_model: config.selected_stt_model.clone(),
        llm_model: if used_ai_cleanup {
            Some(config.selected_llm_model.clone())
        } else {
            None
        },
        used_ai_cleanup,
        reverted_to_raw: false,
        is_sandbox,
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

fn strip_think_tags(text: &str) -> String {
    let mut s = text.trim().to_string();
    while let (Some(start), Some(end)) = (s.find("<think>"), s.find("</think>")) {
        if end > start {
            s.replace_range(start..end + "</think>".len(), "");
        } else {
            break;
        }
    }
    s.trim().trim_matches('"').trim().to_string()
}
