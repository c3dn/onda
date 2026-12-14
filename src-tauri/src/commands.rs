use crate::audio::AudioManager;
use crate::context::{detect_active_app, resolve_app_tone};
use crate::engine::EngineManager;
use crate::hardware::detect_hardware;
use crate::hotkey::HotkeyManager;
use crate::models::{
    delete_model, download_model, find_catalog_entry, is_llama_asr_model, list_models,
};
use crate::paste::{capture_selected_text, copy_text_to_clipboard, paste_into_active_app};
use crate::pipeline::{
    apply_snippets, build_entry, cleanup_transcript, join_streaming_segments,
    run_command_transform, shared_http_client, transcribe_wav_with_context,
};
use crate::sound::{play_cue, SoundCue};
use crate::store::AppStore;
use crate::types::{
    AppTone, CleanupLevel, CleanupProvider, DictationEntry, DictionaryTerm, EngineStatus,
    HardwareInfo, ModelRuntime, ModelSpec, OndaConfig, PillMode, PillPayload, PillStatus,
    SnippetItem, SttProvider,
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State};
use tauri_plugin_autostart::ManagerExt;

const RECENT_CONTEXT_WINDOW_SECS: i64 = 120;

fn recent_same_app_context(
    history: &[DictationEntry],
    active_app: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
    max_entries: usize,
) -> Option<String> {
    let target_app = active_app
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    let mut matched: Vec<&str> = Vec::new();
    for entry in history {
        if entry.is_sandbox || entry.is_command_mode {
            continue;
        }
        let text = entry.applied_text.trim();
        if text.is_empty() {
            continue;
        }
        let Ok(ts) = chrono::DateTime::parse_from_rfc3339(&entry.created_at) else {
            continue;
        };
        let age_secs = now
            .signed_duration_since(ts.with_timezone(&chrono::Utc))
            .num_seconds();
        if !(0..=RECENT_CONTEXT_WINDOW_SECS).contains(&age_secs) {
            continue;
        }
        let entry_app = entry
            .active_app
            .as_deref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        if entry_app != target_app {
            continue;
        }
        matched.push(text);
        if matched.len() >= max_entries {
            break;
        }
    }

    if matched.is_empty() {
        return None;
    }
    matched.reverse();
    Some(matched.join(" "))
}

pub struct StreamingResult {
    pub committed_offset: usize,
    pub segments: Vec<String>,
}

pub struct StreamingSession {
    pub stop_flag: Arc<AtomicBool>,
    pub handle: tauri::async_runtime::JoinHandle<StreamingResult>,
}

pub struct AppState {
    pub store: Arc<AppStore>,
    pub audio: Arc<AudioManager>,
    pub engine: Arc<EngineManager>,
    pub hotkey_manager: Arc<HotkeyManager>,
    pub hotkeys_paused: Arc<AtomicBool>,
    pub is_recording: Arc<AtomicBool>,
    pub is_processing: Arc<AtomicBool>,
    pub sandbox_mode: Arc<AtomicBool>,
    pub hands_free_locked: Arc<AtomicBool>,
    pub active_command_mode: Arc<AtomicBool>,
    pub active_app_at_start: Mutex<Option<String>>,
    pub press_started_at: Mutex<Option<Instant>>,
    pub last_tap_released_at: Mutex<Option<Instant>>,
    pub streaming: Mutex<Option<StreamingSession>>,
}

pub fn position_and_show_pill(app: &AppHandle, show: bool) {
    let Some(pill) = app.get_webview_window("pill") else {
        return;
    };
    if !show {
        let _ = pill.hide();
        return;
    }

    if let Ok(Some(monitor)) = pill.primary_monitor() {
        let size = monitor.size();
        let pos = monitor.position();
        let scale = monitor.scale_factor();
        let pill_w = (292.0 * scale) as i32;
        let pill_h = (68.0 * scale) as i32;
        let margin_bottom = (44.0 * scale) as i32;

        let x = pos.x + ((size.width as i32 - pill_w) / 2);
        let y = pos.y + (size.height as i32 - pill_h - margin_bottom);
        let _ = pill.set_position(PhysicalPosition::new(x, y));
    }

    let _ = pill.show();
}

pub fn emit_pill(app: &AppHandle, state: &AppState, status: PillStatus, message: impl Into<String>) {
    let cfg = state.store.get_config();
    let is_cmd = state.active_command_mode.load(Ordering::SeqCst);
    let payload = PillPayload {
        status,
        message: message.into(),
        elapsed_ms: 0,
        cleanup_level: cfg.cleanup_level,
        hotkey: if is_cmd {
            cfg.command_hotkey.clone()
        } else {
            cfg.hotkey.clone()
        },
        mode: if is_cmd {
            PillMode::Command
        } else {
            PillMode::Dictation
        },
    };
    let _ = app.emit("onda://pill-state", payload);
    if cfg.show_pill {
        match status {
            PillStatus::Hidden => position_and_show_pill(app, false),
            _ => position_and_show_pill(app, true),
        }
    }
}

pub async fn begin_dictation_flow(app: AppHandle, state: Arc<AppState>) -> Result<(), String> {
    begin_session_flow_with_cue(app, state, "Hört zu…", Some(SoundCue::Start), false).await
}

pub async fn begin_session_flow_with_cue(
    app: AppHandle,
    state: Arc<AppState>,
    pill_label: &str,
    cue: Option<SoundCue>,
    is_command: bool,
) -> Result<(), String> {
    if state.is_processing.load(Ordering::SeqCst) {
        return Ok(());
    }
    if state.is_recording.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    state.active_command_mode.store(is_command, Ordering::SeqCst);
    let detected_app = detect_active_app();
    *state.active_app_at_start.lock().unwrap() = detected_app.clone();

    // Abort any stale streaming worker if one lingered
    if let Some(stale) = state.streaming.lock().unwrap().take() {
        stale.stop_flag.store(true, Ordering::SeqCst);
        stale.handle.abort();
    }

    state.engine.touch_activity();
    let cfg = state.store.get_config();
    if let Some(c) = cue {
        play_cue(c, cfg.sound_feedback);
    }
    if let Err(e) = state
        .audio
        .start_recording(cfg.microphone_name.clone(), app.clone())
        .await
    {
        state.is_recording.store(false, Ordering::SeqCst);
        state.active_command_mode.store(false, Ordering::SeqCst);
        *state.active_app_at_start.lock().unwrap() = None;
        emit_pill(&app, &state, PillStatus::Error, e.clone());
        schedule_pill_hide(app.clone(), state.clone(), 2200);
        return Err(e);
    }

    // Spawn background chunked streaming transcription when enabled, not in Command Mode,
    // and STT backend is warm/ready.
    if cfg.streaming_enabled && !is_command {
        let stt_ready = match cfg.stt_provider {
            SttProvider::Local => state.engine.is_whisper_running(),
            SttProvider::Groq => !cfg.groq_api_key.trim().is_empty(),
        };

        if stt_ready {
            let stop_flag = Arc::new(AtomicBool::new(false));
            let stop_clone = stop_flag.clone();
            let audio = state.audio.clone();
            let cfg_clone = cfg.clone();
            let dictionary = state.store.get_dictionary();
            let (stream_tone, _) = resolve_app_tone(detected_app.as_deref(), &cfg);
            let history = state.store.get_history();
            let initial_recent_ctx = recent_same_app_context(
                &history,
                detected_app.as_deref(),
                chrono::Utc::now(),
                1,
            );

            let handle = tauri::async_runtime::spawn(async move {
                let mut committed_offset: usize = 0;
                let mut segments: Vec<String> = Vec::new();
                let mut tick = tokio::time::interval(Duration::from_millis(250));
                tick.tick().await; // skip immediate first tick

                while !stop_clone.load(Ordering::SeqCst) {
                    tick.tick().await;
                    if stop_clone.load(Ordering::SeqCst) {
                        break;
                    }

                    if let Some((wav_bytes, next_offset)) =
                        audio.snapshot_wav_since(committed_offset, cfg_clone.whisper_mode)
                    {
                        if wav_bytes.is_empty() {
                            // Pure silence chunk — advance cursor without calling STT
                            committed_offset = next_offset;
                            continue;
                        }

                        let prior_ctx = if segments.is_empty() {
                            initial_recent_ctx.clone().unwrap_or_default()
                        } else {
                            join_streaming_segments(&segments)
                        };
                        let ctx_opt = if prior_ctx.is_empty() {
                            None
                        } else {
                            Some(prior_ctx.as_str())
                        };

                        match transcribe_wav_with_context(
                            wav_bytes,
                            &cfg_clone,
                            &dictionary,
                            stream_tone,
                            ctx_opt,
                            true,
                        )
                        .await
                        {
                            Ok((text, _ms)) => {
                                if !text.trim().is_empty() {
                                    segments.push(text);
                                }
                                committed_offset = next_offset;
                            }
                            Err(_) => {
                                // Leave committed_offset untouched so the final pass covers it cleanly
                                break;
                            }
                        }
                    }
                }

                StreamingResult {
                    committed_offset,
                    segments,
                }
            });

            *state.streaming.lock().unwrap() = Some(StreamingSession { stop_flag, handle });
        }
    }

    emit_pill(&app, &state, PillStatus::Listening, pill_label);
    Ok(())
}

pub fn cancel_dictation_silent(app: &AppHandle, state: &AppState) {
    state.is_recording.store(false, Ordering::SeqCst);
    state.hands_free_locked.store(false, Ordering::SeqCst);
    state.active_command_mode.store(false, Ordering::SeqCst);
    *state.active_app_at_start.lock().unwrap() = None;
    if let Some(session) = state.streaming.lock().unwrap().take() {
        session.stop_flag.store(true, Ordering::SeqCst);
        session.handle.abort();
    }
    state.audio.cancel_recording();
    emit_pill(app, state, PillStatus::Hidden, "");
}

pub async fn finish_dictation_flow(
    app: AppHandle,
    state: Arc<AppState>,
) -> Result<Option<DictationEntry>, String> {
    if !state.is_recording.swap(false, Ordering::SeqCst) {
        return Ok(None);
    }

    state.hands_free_locked.store(false, Ordering::SeqCst);
    state.is_processing.store(true, Ordering::SeqCst);
    state.engine.touch_activity();

    let cfg = state.store.get_config();
    let is_command = state.active_command_mode.load(Ordering::SeqCst);
    play_cue(SoundCue::Stop, cfg.sound_feedback);

    // Signal streaming worker not to launch new chunks (any in-flight chunk finishes cleanly)
    let streaming_session = state.streaming.lock().unwrap().take();
    if let Some(ref session) = streaming_session {
        session.stop_flag.store(true, Ordering::SeqCst);
    }

    let recorded = match state.audio.stop_recording(cfg.whisper_mode).await {
        Ok(audio) => audio,
        Err(e) => {
            if let Some(session) = streaming_session {
                session.handle.abort();
            }
            state.active_command_mode.store(false, Ordering::SeqCst);
            *state.active_app_at_start.lock().unwrap() = None;
            state.is_processing.store(false, Ordering::SeqCst);
            emit_pill(&app, &state, PillStatus::Hidden, "");
            return Err(e);
        }
    };

    // Ignore accidental ultra-short taps (< 220 ms)
    if recorded.duration_ms < 220 {
        if let Some(session) = streaming_session {
            session.handle.abort();
        }
        state.active_command_mode.store(false, Ordering::SeqCst);
        *state.active_app_at_start.lock().unwrap() = None;
        state.is_processing.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Hidden, "");
        return Ok(None);
    }

    let dictionary = state.store.get_dictionary();
    let snippets = state.store.get_snippets();
    let is_sandbox = state.sandbox_mode.load(Ordering::SeqCst);
    let active_app = state
        .active_app_at_start
        .lock()
        .unwrap()
        .take()
        .or_else(detect_active_app);
    let (applied_tone, custom_instruction) = resolve_app_tone(active_app.as_deref(), &cfg);
    let history = state.store.get_history();
    let now = chrono::Utc::now();
    let recent_stt_ctx = recent_same_app_context(&history, active_app.as_deref(), now, 1);
    let recent_llm_ctx = recent_same_app_context(&history, active_app.as_deref(), now, 2);

    emit_pill(&app, &state, PillStatus::Transcribing, "Transkribiert…");

    // Ensure local servers are running ONLY if needed by the selected providers
    if let Err(e) = state.engine.ensure_started(&app, &cfg).await {
        if let Some(session) = streaming_session {
            session.handle.abort();
        }
        state.active_command_mode.store(false, Ordering::SeqCst);
        state.is_processing.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Error, e.clone());
        schedule_pill_hide(app.clone(), state.clone(), 2800);
        return Err(e);
    }

    // Collect any already-transcribed streaming prefix
    let stream_res = if let Some(session) = streaming_session {
        match tokio::time::timeout(Duration::from_secs(10), session.handle).await {
            Ok(Ok(res)) => res,
            _ => StreamingResult {
                committed_offset: 0,
                segments: Vec::new(),
            },
        }
    } else {
        StreamingResult {
            committed_offset: 0,
            segments: Vec::new(),
        }
    };

    let (raw_text, stt_ms) = if stream_res.committed_offset > 0 {
        let mut segments = stream_res.segments;
        match recorded.wav_since(stream_res.committed_offset, 150, cfg.whisper_mode) {
            Ok(Some((tail_wav, _tail_ms))) => {
                let prior = join_streaming_segments(&segments);
                let ctx_opt = if !prior.is_empty() {
                    Some(prior.as_str())
                } else {
                    recent_stt_ctx.as_deref()
                };
                match transcribe_wav_with_context(
                    tail_wav,
                    &cfg,
                    &dictionary,
                    applied_tone,
                    ctx_opt,
                    false,
                )
                .await
                {
                    Ok((tail_text, ms)) => {
                        if !tail_text.trim().is_empty() {
                            segments.push(tail_text);
                        }
                        (join_streaming_segments(&segments), ms)
                    }
                    Err(e) => {
                        state.active_command_mode.store(false, Ordering::SeqCst);
                        state.is_processing.store(false, Ordering::SeqCst);
                        emit_pill(&app, &state, PillStatus::Error, e.clone());
                        schedule_pill_hide(app.clone(), state.clone(), 2800);
                        return Err(e);
                    }
                }
            }
            Ok(None) => {
                // Everything was already transcribed in the background before key release!
                (join_streaming_segments(&segments), 0)
            }
            Err(_) => {
                // Safe fallback: transcribe complete WAV
                match transcribe_wav_with_context(
                    recorded.wav_bytes.clone(),
                    &cfg,
                    &dictionary,
                    applied_tone,
                    recent_stt_ctx.as_deref(),
                    false,
                )
                .await
                {
                    Ok(res) => res,
                    Err(e) => {
                        state.active_command_mode.store(false, Ordering::SeqCst);
                        state.is_processing.store(false, Ordering::SeqCst);
                        emit_pill(&app, &state, PillStatus::Error, e.clone());
                        schedule_pill_hide(app.clone(), state.clone(), 2800);
                        return Err(e);
                    }
                }
            }
        }
    } else {
        match transcribe_wav_with_context(
            recorded.wav_bytes.clone(),
            &cfg,
            &dictionary,
            applied_tone,
            recent_stt_ctx.as_deref(),
            false,
        )
        .await
        {
            Ok(res) => res,
            Err(e) => {
                state.active_command_mode.store(false, Ordering::SeqCst);
                state.is_processing.store(false, Ordering::SeqCst);
                emit_pill(&app, &state, PillStatus::Error, e.clone());
                schedule_pill_hide(app.clone(), state.clone(), 2800);
                return Err(e);
            }
        }
    };

    if raw_text.trim().is_empty() {
        state.active_command_mode.store(false, Ordering::SeqCst);
        state.is_processing.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Hidden, "");
        return Ok(None);
    }

    // Command Mode branch: capture selected text and transform it via LLM
    if is_command && !is_sandbox {
        let (selected_opt, _prev_clipboard) = tokio::task::spawn_blocking(capture_selected_text)
            .await
            .unwrap_or((None, None));

        if let Some(selected_text) = selected_opt {
            emit_pill(&app, &state, PillStatus::Cleaning, "Bearbeitet…");
            let cleanup =
                run_command_transform(&selected_text, &raw_text, &cfg, &dictionary).await;

            if !cleanup.used_ai_cleanup {
                state.active_command_mode.store(false, Ordering::SeqCst);
                state.is_processing.store(false, Ordering::SeqCst);
                emit_pill(
                    &app,
                    &state,
                    PillStatus::Error,
                    "Kein KI-Modell für Command Mode",
                );
                schedule_pill_hide(app.clone(), state.clone(), 2600);
                return Ok(None);
            }

            let final_text = cleanup.text.clone();
            let entry = build_entry(
                &recorded,
                raw_text,
                cleanup,
                stt_ms,
                &cfg,
                false,
                active_app,
                AppTone::Default,
                true,
            );

            let _ = state.store.push_history(entry.clone());
            let _ = app.emit("onda://dictation-complete", entry.clone());

            if cfg.auto_paste {
                let text_to_paste = final_text;
                let restore = cfg.restore_clipboard;
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = paste_into_active_app(&text_to_paste, restore);
                })
                .await;
            }

            state.engine.touch_activity();
            state.is_processing.store(false, Ordering::SeqCst);
            play_cue(SoundCue::Done, cfg.sound_feedback);
            emit_pill(
                &app,
                &state,
                PillStatus::Done,
                format!("{} ms", entry.total_ms),
            );
            state.active_command_mode.store(false, Ordering::SeqCst);
            schedule_pill_hide(app.clone(), state.clone(), 1200);
            return Ok(Some(entry));
        }

        // Graceful fallback when no text was selected: treat as normal dictation
        state.active_command_mode.store(false, Ordering::SeqCst);
    }

    let with_snippets = apply_snippets(&raw_text, &snippets);

    let llama_running = state.engine.is_llama_running();
    let will_call_llm = cfg.enable_ai_cleanup
        && cfg.cleanup_level != CleanupLevel::Raw
        && match cfg.cleanup_provider {
            CleanupProvider::Openrouter => !cfg.openrouter_api_key.trim().is_empty(),
            CleanupProvider::Local => llama_running,
            CleanupProvider::Instant => false,
        };

    if will_call_llm {
        emit_pill(&app, &state, PillStatus::Cleaning, "Bereinigt…");
    }

    let cleanup = cleanup_transcript(
        &with_snippets,
        &cfg,
        &dictionary,
        llama_running,
        applied_tone,
        custom_instruction.as_deref(),
        active_app.as_deref(),
        recent_llm_ctx.as_deref(),
    )
    .await;
    let final_text = cleanup.text.clone();

    let entry = build_entry(
        &recorded,
        raw_text,
        cleanup,
        stt_ms,
        &cfg,
        is_sandbox,
        active_app,
        applied_tone,
        false,
    );

    let _ = state.store.push_history(entry.clone());
    let _ = app.emit("onda://dictation-complete", entry.clone());

    if !is_sandbox && cfg.auto_paste {
        let text_to_paste = final_text;
        let restore = cfg.restore_clipboard;
        let _ = tokio::task::spawn_blocking(move || {
            let _ = paste_into_active_app(&text_to_paste, restore);
        })
        .await;
    }

    state.engine.touch_activity();
    state.active_command_mode.store(false, Ordering::SeqCst);
    state.is_processing.store(false, Ordering::SeqCst);
    play_cue(SoundCue::Done, cfg.sound_feedback);
    emit_pill(
        &app,
        &state,
        PillStatus::Done,
        format!("{} ms", entry.total_ms),
    );
    schedule_pill_hide(app.clone(), state.clone(), 1200);

    Ok(Some(entry))
}

fn schedule_pill_hide(app: AppHandle, state: Arc<AppState>, delay_ms: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        if !state.is_recording.load(Ordering::SeqCst) && !state.is_processing.load(Ordering::SeqCst) {
            emit_pill(&app, &state, PillStatus::Hidden, "");
        }
    });
}

// ============================================================
// Tauri IPC Commands
// ============================================================

#[tauri::command]
pub fn get_hardware_info() -> HardwareInfo {
    detect_hardware()
}

#[tauri::command]
pub fn get_config(state: State<'_, Arc<AppState>>) -> OndaConfig {
    state.store.get_config()
}

#[tauri::command]
pub async fn update_config(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    config: OndaConfig,
) -> Result<OndaConfig, String> {
    let prev = state.store.get_config();
    state.store.save_config(config.clone())?;

    if prev.hotkey != config.hotkey
        || prev.command_hotkey != config.command_hotkey
        || prev.command_mode_enabled != config.command_mode_enabled
    {
        state.hotkey_manager.update_bindings(&app, &config)?;
    }

    if prev.launch_at_login != config.launch_at_login {
        let autostart = app.autolaunch();
        if config.launch_at_login {
            let _ = autostart.enable();
        } else {
            let _ = autostart.disable();
        }
    }

    let model_or_engine_changed = prev.selected_stt_model != config.selected_stt_model
        || prev.selected_llm_model != config.selected_llm_model
        || prev.gpu_backend != config.gpu_backend
        || prev.enable_ai_cleanup != config.enable_ai_cleanup
        || prev.stt_provider != config.stt_provider
        || prev.cleanup_provider != config.cleanup_provider;

    if model_or_engine_changed {
        let st = state.inner().clone();
        let app_clone = app.clone();
        let cfg_clone = config.clone();
        tauri::async_runtime::spawn(async move {
            if prev.gpu_backend != cfg_clone.gpu_backend {
                st.engine.stop_all();
            }
            let _ = st.engine.ensure_started(&app_clone, &cfg_clone).await;
            let status = st.engine.status(&app_clone, &cfg_clone);
            let _ = app_clone.emit("onda://engine-status", status);
        });
    }

    Ok(config)
}

#[tauri::command]
pub fn list_available_models(state: State<'_, Arc<AppState>>) -> Vec<ModelSpec> {
    let cfg = state.store.get_config();
    list_models(state.store.data_dir(), &cfg)
}

#[tauri::command]
pub async fn download_model_by_id(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    model_id: String,
) -> Result<Vec<ModelSpec>, String> {
    let cfg = state.store.get_config();
    if let Some(entry) = find_catalog_entry(&model_id) {
        let need_whisper = entry.runtime == ModelRuntime::Whisper;
        let need_llama = matches!(entry.runtime, ModelRuntime::Llama | ModelRuntime::LlamaAsr);
        let hw = detect_hardware();
        state
            .engine
            .install_needed_engines(
                &app,
                cfg.gpu_backend,
                hw.cuda_version.as_deref(),
                need_whisper,
                need_llama,
            )
            .await?;
    }
    download_model(&app, state.store.data_dir(), &model_id).await?;
    let cfg = state.store.get_config();
    let status = state.engine.status(&app, &cfg);
    let _ = app.emit("onda://engine-status", status);
    Ok(list_models(state.store.data_dir(), &cfg))
}

#[tauri::command]
pub fn remove_model_by_id(
    state: State<'_, Arc<AppState>>,
    model_id: String,
) -> Result<Vec<ModelSpec>, String> {
    delete_model(state.store.data_dir(), &model_id)?;
    let cfg = state.store.get_config();
    Ok(list_models(state.store.data_dir(), &cfg))
}

#[tauri::command]
pub fn get_engine_status(app: AppHandle, state: State<'_, Arc<AppState>>) -> EngineStatus {
    let cfg = state.store.get_config();
    state.engine.status(&app, &cfg)
}

#[tauri::command]
pub async fn run_all_in_one_setup(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    stt_model_id: String,
    llm_model_id: Option<String>,
) -> Result<EngineStatus, String> {
    let hw = detect_hardware();
    let mut cfg = state.store.get_config();
    cfg.selected_stt_model = stt_model_id.clone();

    if let Some(ref llm_id) = llm_model_id {
        cfg.selected_llm_model = llm_id.clone();
        cfg.enable_ai_cleanup = true;
    } else if cfg.cleanup_provider == CleanupProvider::Local {
        cfg.enable_ai_cleanup = false;
    }
    state.store.save_config(cfg.clone())?;

    let need_local_stt = cfg.stt_provider == SttProvider::Local;
    let need_local_llm =
        cfg.cleanup_provider == CleanupProvider::Local && cfg.enable_ai_cleanup && llm_model_id.is_some();
    let stt_uses_llama = is_llama_asr_model(&stt_model_id);
    let need_whisper_bin = need_local_stt && !stt_uses_llama;
    let need_llama_bin = need_local_llm || (need_local_stt && stt_uses_llama);

    // 1. Install only needed local engines (skip heavy downloads for Groq / OpenRouter / Instant)
    if need_whisper_bin || need_llama_bin {
        state
            .engine
            .install_needed_engines(
                &app,
                cfg.gpu_backend,
                hw.cuda_version.as_deref(),
                need_whisper_bin,
                need_llama_bin,
            )
            .await?;
    }

    // 2. Download Whisper STT model only when using local STT
    let models = list_models(state.store.data_dir(), &cfg);
    if need_local_stt
        && !models
            .iter()
            .any(|m| m.id == stt_model_id && m.is_installed)
    {
        download_model(&app, state.store.data_dir(), &stt_model_id).await?;
    }

    // 3. Download optional Qwen3 Cleanup model only when using local LLM cleanup
    if need_local_llm {
        if let Some(llm_id) = llm_model_id {
            if !models.iter().any(|m| m.id == llm_id && m.is_installed) {
                download_model(&app, state.store.data_dir(), &llm_id).await?;
            }
        }
    }

    // 4. Start needed local servers and stop any unneeded ones
    let status = state.engine.ensure_started(&app, &cfg).await?;
    let _ = app.emit("onda://engine-status", status.clone());
    Ok(status)
}

#[tauri::command]
pub async fn test_provider_connection(
    provider: String,
    api_key: String,
    model: Option<String>,
) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Bitte gib zuerst einen API-Key ein.".to_string());
    }

    let client = shared_http_client();
    let started = Instant::now();

    match provider.trim().to_lowercase().as_str() {
        "openrouter" => {
            let target_model = model
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or("google/gemini-2.5-flash-lite");

            let payload = json!({
                "model": target_model,
                "max_tokens": 5,
                "temperature": 0.0,
                "messages": [
                    { "role": "user", "content": "OK" }
                ]
            });

            let resp = client
                .post("https://openrouter.ai/api/v1/chat/completions")
                .bearer_auth(key)
                .header("HTTP-Referer", "https://github.com/c3dn/onda")
                .header("X-Title", "Onda")
                .timeout(Duration::from_secs(12))
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("OpenRouter nicht erreichbar: {}", e))?;

            let status = resp.status();
            if !status.is_success() {
                return Err(match status.as_u16() {
                    401 => "Ungültiger OpenRouter API-Key (HTTP 401)".to_string(),
                    402 => "Kein OpenRouter-Guthaben verfügbar (HTTP 402)".to_string(),
                    404 => format!("Modell '{}' auf OpenRouter nicht gefunden (HTTP 404)", target_model),
                    429 => "OpenRouter Rate-Limit erreicht (HTTP 429)".to_string(),
                    _ => format!("OpenRouter Fehler (HTTP {})", status.as_u16()),
                });
            }

            Ok(format!("Verbunden · {} ms", started.elapsed().as_millis()))
        }
        "groq" => {
            let resp = client
                .get("https://api.groq.com/openai/v1/models")
                .bearer_auth(key)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| format!("Groq nicht erreichbar: {}", e))?;

            let status = resp.status();
            if !status.is_success() {
                return Err(match status.as_u16() {
                    401 => "Ungültiger Groq API-Key (HTTP 401)".to_string(),
                    429 => "Groq Rate-Limit erreicht (HTTP 429)".to_string(),
                    _ => format!("Groq Fehler (HTTP {})", status.as_u16()),
                });
            }

            Ok(format!("Verbunden · {} ms", started.elapsed().as_millis()))
        }
        other => Err(format!("Unbekannter Provider: {}", other)),
    }
}

#[tauri::command]
pub async fn restart_engines(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<EngineStatus, String> {
    state.engine.stop_all();
    let cfg = state.store.get_config();
    let status = state.engine.ensure_started(&app, &cfg).await?;
    let _ = app.emit("onda://engine-status", status.clone());
    Ok(status)
}

#[tauri::command]
pub fn list_microphones() -> Vec<String> {
    AudioManager::list_microphones()
}

#[tauri::command]
pub async fn start_mic_test(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    device_name: Option<String>,
) -> Result<(), String> {
    state.audio.start_mic_test(device_name, app).await
}

#[tauri::command]
pub fn stop_mic_test(state: State<'_, Arc<AppState>>) {
    state.audio.stop_mic_test();
}

#[tauri::command]
pub async fn start_dictation(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    begin_dictation_flow(app, state.inner().clone()).await
}

#[tauri::command]
pub async fn stop_dictation(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<DictationEntry>, String> {
    finish_dictation_flow(app, state.inner().clone()).await
}

#[tauri::command]
pub fn cancel_dictation(app: AppHandle, state: State<'_, Arc<AppState>>) {
    *state.press_started_at.lock().unwrap() = None;
    *state.last_tap_released_at.lock().unwrap() = None;
    cancel_dictation_silent(&app, &state);
}

#[tauri::command]
pub fn set_sandbox_mode(state: State<'_, Arc<AppState>>, active: bool) {
    state.sandbox_mode.store(active, Ordering::SeqCst);
}

#[tauri::command]
pub fn pause_hotkeys(state: State<'_, Arc<AppState>>, paused: bool) {
    state.hotkeys_paused.store(paused, Ordering::SeqCst);
}

#[tauri::command]
pub fn get_history(state: State<'_, Arc<AppState>>) -> Vec<DictationEntry> {
    state.store.get_history()
}

#[tauri::command]
pub fn toggle_undo_ai_edit(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<DictationEntry>, String> {
    state.store.toggle_history_revert(&id)
}

#[tauri::command]
pub fn delete_history_entry(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.store.delete_history_entry(&id)
}

#[tauri::command]
pub fn clear_history(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.store.clear_history()
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    copy_text_to_clipboard(&text)
}

#[tauri::command]
pub fn check_accessibility_permission() -> bool {
    crate::paste::check_accessibility_permission()
}

#[tauri::command]
pub fn request_accessibility_permission(open_settings: Option<bool>) -> bool {
    crate::paste::request_accessibility_permission(open_settings.unwrap_or(true))
}

#[tauri::command]
pub fn get_dictionary(state: State<'_, Arc<AppState>>) -> Vec<DictionaryTerm> {
    state.store.get_dictionary()
}

#[tauri::command]
pub fn add_dictionary_term(
    state: State<'_, Arc<AppState>>,
    term: String,
    hint: String,
) -> Result<DictionaryTerm, String> {
    state.store.add_dictionary_term(term, hint)
}

#[tauri::command]
pub fn delete_dictionary_term(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.store.delete_dictionary_term(&id)
}

#[tauri::command]
pub fn get_snippets(state: State<'_, Arc<AppState>>) -> Vec<SnippetItem> {
    state.store.get_snippets()
}

#[tauri::command]
pub fn add_snippet(
    state: State<'_, Arc<AppState>>,
    trigger: String,
    replacement: String,
) -> Result<SnippetItem, String> {
    state.store.add_snippet(trigger, replacement)
}

#[tauri::command]
pub fn delete_snippet(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.store.delete_snippet(&id)
}

#[tauri::command]
pub async fn check_for_updates() -> Result<crate::updater::UpdateInfo, String> {
    crate::updater::check_for_updates().await
}

#[tauri::command]
pub async fn install_online_update(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    download_url: String,
    asset_name: String,
) -> Result<(), String> {
    crate::updater::download_and_launch_update(&app, &download_url, &asset_name).await?;

    // Stop local servers and exit so the silent in-place updater can replace & relaunch cleanly
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let should_exit = cfg!(target_os = "windows")
            || std::path::Path::new("/Applications/Onda.app").exists();
        if should_exit {
            state.engine.stop_all();
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(450)).await;
                app_clone.exit(0);
            });
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = state;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DictationLanguage;

    fn make_entry(
        created_at: chrono::DateTime<chrono::Utc>,
        app: Option<&str>,
        text: &str,
        is_sandbox: bool,
    ) -> DictationEntry {
        DictationEntry {
            id: "1".into(),
            created_at: created_at.to_rfc3339(),
            raw_text: text.into(),
            cleaned_text: text.into(),
            applied_text: text.into(),
            cleanup_level: CleanupLevel::Light,
            language: DictationLanguage::DeEn,
            duration_ms: 1500,
            stt_ms: 100,
            llm_ms: 0,
            total_ms: 100,
            stt_model: "whisper-large-v3-turbo-q5_0".into(),
            llm_model: None,
            used_ai_cleanup: false,
            reverted_to_raw: false,
            is_sandbox,
            stt_provider_label: "Whisper CUDA".into(),
            cleanup_provider_label: "Rust Instant".into(),
            active_app: app.map(|s| s.to_string()),
            applied_tone: AppTone::Technical,
            is_command_mode: false,
            wpm: 120,
        }
    }

    #[test]
    fn recent_same_app_context_filters_by_app_and_120s_window() {
        let now = chrono::Utc::now();
        let history = vec![
            // Newest first (as stored in AppStore)
            make_entry(
                now - chrono::Duration::seconds(20),
                Some("Slack"),
                "Ignore other app.",
                false,
            ),
            make_entry(
                now - chrono::Duration::seconds(30),
                Some("Cursor"),
                "Zweiter Satz im Swarm.",
                false,
            ),
            make_entry(
                now - chrono::Duration::seconds(90),
                Some("cursor"),
                "Erster Satz im Backend.",
                false,
            ),
            make_entry(
                now - chrono::Duration::seconds(180),
                Some("cursor"),
                "Zu alt für Kontext.",
                false,
            ),
        ];

        assert_eq!(
            recent_same_app_context(&history, Some("cursor"), now, 1).as_deref(),
            Some("Zweiter Satz im Swarm.")
        );
        assert_eq!(
            recent_same_app_context(&history, Some("cursor"), now, 2).as_deref(),
            Some("Erster Satz im Backend. Zweiter Satz im Swarm.")
        );
        assert_eq!(
            recent_same_app_context(&history, Some("figma"), now, 2),
            None
        );
    }
}
