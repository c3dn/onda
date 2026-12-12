use crate::audio::AudioManager;
use crate::engine::EngineManager;
use crate::hardware::detect_hardware;
use crate::models::{delete_model, download_model, list_models};
use crate::paste::{copy_text_to_clipboard, paste_into_active_app};
use crate::pipeline::{apply_snippets, build_entry, cleanup_transcript, transcribe_wav};
use crate::store::AppStore;
use crate::types::{
    CleanupLevel, DictationEntry, DictionaryTerm, EngineStatus, HardwareInfo, ModelSpec,
    OndaConfig, PillPayload, PillStatus, SnippetItem,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

pub struct AppState {
    pub store: Arc<AppStore>,
    pub audio: Arc<AudioManager>,
    pub engine: Arc<EngineManager>,
    pub is_recording: Arc<AtomicBool>,
    pub is_processing: Arc<AtomicBool>,
    pub sandbox_mode: Arc<AtomicBool>,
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
    let payload = PillPayload {
        status,
        message: message.into(),
        elapsed_ms: 0,
        cleanup_level: cfg.cleanup_level,
        hotkey: cfg.hotkey.clone(),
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
    if state.is_processing.load(Ordering::SeqCst) {
        return Ok(());
    }
    if state.is_recording.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    let cfg = state.store.get_config();
    if let Err(e) = state
        .audio
        .start_recording(cfg.microphone_name.clone(), app.clone())
        .await
    {
        state.is_recording.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Error, e.clone());
        schedule_pill_hide(app.clone(), state.clone(), 2200);
        return Err(e);
    }

    emit_pill(&app, &state, PillStatus::Listening, "Hört zu…");
    Ok(())
}

pub async fn finish_dictation_flow(
    app: AppHandle,
    state: Arc<AppState>,
) -> Result<Option<DictationEntry>, String> {
    if !state.is_recording.swap(false, Ordering::SeqCst) {
        return Ok(None);
    }

    state.is_processing.store(true, Ordering::SeqCst);
    let recorded = match state.audio.stop_recording().await {
        Ok(audio) => audio,
        Err(e) => {
            state.is_processing.store(false, Ordering::SeqCst);
            emit_pill(&app, &state, PillStatus::Hidden, "");
            return Err(e);
        }
    };

    // Ignore accidental ultra-short taps (< 220 ms)
    if recorded.duration_ms < 220 {
        state.is_processing.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Hidden, "");
        return Ok(None);
    }

    let cfg = state.store.get_config();
    let dictionary = state.store.get_dictionary();
    let snippets = state.store.get_snippets();
    let is_sandbox = state.sandbox_mode.load(Ordering::SeqCst);

    emit_pill(&app, &state, PillStatus::Transcribing, "Transkribiert…");

    // Ensure local whisper-server (and llama-server if enabled) are running
    if let Err(e) = state.engine.ensure_started(&app, &cfg).await {
        state.is_processing.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Error, e.clone());
        schedule_pill_hide(app.clone(), state.clone(), 2800);
        return Err(e);
    }

    let (raw_text, stt_ms) = match transcribe_wav(recorded.wav_bytes.clone(), &cfg, &dictionary).await {
        Ok(res) => res,
        Err(e) => {
            state.is_processing.store(false, Ordering::SeqCst);
            emit_pill(&app, &state, PillStatus::Error, e.clone());
            schedule_pill_hide(app.clone(), state.clone(), 2800);
            return Err(e);
        }
    };

    if raw_text.trim().is_empty() {
        state.is_processing.store(false, Ordering::SeqCst);
        emit_pill(&app, &state, PillStatus::Hidden, "");
        return Ok(None);
    }

    let with_snippets = apply_snippets(&raw_text, &snippets);

    let engine_status = state.engine.status(&app, &cfg);
    let should_clean = cfg.enable_ai_cleanup
        && cfg.cleanup_level != CleanupLevel::Raw
        && engine_status.llama_running;

    let (cleaned_text, llm_ms, used_ai) = if should_clean {
        emit_pill(&app, &state, PillStatus::Cleaning, "Bereinigt…");
        match cleanup_transcript(&with_snippets, cfg.cleanup_level, &dictionary).await {
            Ok((text, ms)) => (text, ms, true),
            Err(_) => (with_snippets.clone(), 0, false),
        }
    } else {
        (with_snippets.clone(), 0, false)
    };

    let entry = build_entry(
        &recorded,
        raw_text,
        cleaned_text.clone(),
        stt_ms,
        llm_ms,
        used_ai,
        &cfg,
        is_sandbox,
    );

    let _ = state.store.push_history(entry.clone());
    let _ = app.emit("onda://dictation-complete", entry.clone());

    if !is_sandbox && cfg.auto_paste {
        let text_to_paste = cleaned_text.clone();
        let restore = cfg.restore_clipboard;
        let _ = tokio::task::spawn_blocking(move || {
            let _ = paste_into_active_app(&text_to_paste, restore);
        })
        .await;
    }

    state.is_processing.store(false, Ordering::SeqCst);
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

pub fn register_active_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if hotkey.trim().is_empty() {
        return Ok(());
    }
    gs.register(hotkey)
        .map_err(|e| format!("Hotkey '{}' konnte nicht registriert werden: {}", hotkey, e))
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

    if prev.hotkey != config.hotkey {
        register_active_hotkey(&app, &config.hotkey)?;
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
        || prev.enable_ai_cleanup != config.enable_ai_cleanup;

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
    download_model(&app, state.store.data_dir(), &model_id).await?;
    let cfg = state.store.get_config();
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
    } else {
        cfg.enable_ai_cleanup = false;
    }
    state.store.save_config(cfg.clone())?;

    // 1. Install local engines if missing
    state
        .engine
        .install_engines(&app, cfg.gpu_backend, hw.cuda_version.as_deref())
        .await?;

    // 2. Download Whisper STT model if missing
    let models = list_models(state.store.data_dir(), &cfg);
    if !models
        .iter()
        .any(|m| m.id == stt_model_id && m.is_installed)
    {
        download_model(&app, state.store.data_dir(), &stt_model_id).await?;
    }

    // 3. Download optional Qwen3 Cleanup model if missing
    if let Some(llm_id) = llm_model_id {
        if !models.iter().any(|m| m.id == llm_id && m.is_installed) {
            download_model(&app, state.store.data_dir(), &llm_id).await?;
        }
    }

    // 4. Start local servers
    let status = state.engine.ensure_started(&app, &cfg).await?;
    let _ = app.emit("onda://engine-status", status.clone());
    Ok(status)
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
    state.is_recording.store(false, Ordering::SeqCst);
    state.audio.cancel_recording();
    emit_pill(&app, &state, PillStatus::Hidden, "");
}

#[tauri::command]
pub fn set_sandbox_mode(state: State<'_, Arc<AppState>>, active: bool) {
    state.sandbox_mode.store(active, Ordering::SeqCst);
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
