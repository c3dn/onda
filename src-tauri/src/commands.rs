use crate::audio::AudioManager;
use crate::dictation::{self, Dictation};
use crate::engine::EngineManager;
use crate::hardware::detect_hardware;
use crate::hotkey::HotkeyManager;
use crate::meeting::{self, Meeting, MeetingInfo, Meetings};
use crate::llm::{self, Backend, ChatRequest};
use crate::models::{
    delete_model, download_model, find_catalog_entry, is_llama_asr_model, list_models,
};
use crate::paste::copy_text_to_clipboard;
use crate::pill::{self, HotRect, Pill};
use crate::pipeline::shared_http_client;
use crate::store::AppStore;
use crate::types::{
    CleanupProvider, DictationEntry, DictionaryTerm, EngineStatus, HardwareInfo, ModelRuntime,
    ModelSpec, OndaConfig, PillAction, PillPayload, SnippetItem, SttProvider,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;

pub struct AppState {
    pub store: Arc<AppStore>,
    pub audio: Arc<AudioManager>,
    pub engine: Arc<EngineManager>,
    pub hotkey_manager: Arc<HotkeyManager>,
    pub hotkeys_paused: Arc<AtomicBool>,
    /// Shared with the hotkey listener, which lets Esc cancel only while this is set.
    pub is_recording: Arc<AtomicBool>,
    pub is_processing: AtomicBool,
    pub sandbox_mode: AtomicBool,
    pub hands_free_locked: AtomicBool,
    pub active_command_mode: AtomicBool,
    pub press_started_at: Mutex<Option<Instant>>,
    pub last_tap_released_at: Mutex<Option<Instant>>,
    pub dictation: Dictation,
    pub pill: Pill,
    pub meetings: Meetings,
}

// ============================================================
// Tauri IPC Commands
// ============================================================

// Commands marked `(async)` ask the system or the disk. On the main thread they would freeze both
// windows for as long as that takes.

#[tauri::command(async)]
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
    let mut config = config;
    // The bar is moved with the mouse, not in the settings: a settings page that was opened before
    // must not move it back.
    config.pill_position = prev.pill_position;

    if prev.hotkey != config.hotkey
        || prev.command_hotkey != config.command_hotkey
        || prev.command_mode_enabled != config.command_mode_enabled
        || prev.paste_last_hotkey != config.paste_last_hotkey
    {
        if let Err(e) = state.hotkey_manager.update_bindings(&app, &config) {
            // Better the old keys than none.
            let _ = state.hotkey_manager.update_bindings(&app, &prev);
            return Err(e);
        }
    }
    state.store.save_config(config.clone())?;
    let _ = app.emit("onda://config-changed", &config);
    if prev.show_pill != config.show_pill
        || prev.pill_always_visible != config.pill_always_visible
        || prev.onboarding_completed != config.onboarding_completed
        || prev.hotkey != config.hotkey
    {
        pill::refresh(&app, state.inner());
    }

    // A debug build would register itself in place of the installed app.
    if prev.launch_at_login != config.launch_at_login && !cfg!(debug_assertions) {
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

#[tauri::command(async)]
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
                Some(&model_id),
            )
            .await?;
    }
    download_model(&app, state.store.data_dir(), &model_id).await?;
    let cfg = state.store.get_config();
    let status = state.engine.status(&app, &cfg);
    let _ = app.emit("onda://engine-status", status);
    Ok(list_models(state.store.data_dir(), &cfg))
}

#[tauri::command(async)]
pub fn remove_model_by_id(
    state: State<'_, Arc<AppState>>,
    model_id: String,
) -> Result<Vec<ModelSpec>, String> {
    delete_model(state.store.data_dir(), &model_id)?;
    let cfg = state.store.get_config();
    Ok(list_models(state.store.data_dir(), &cfg))
}

#[tauri::command(async)]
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
                need_local_stt.then_some(stt_model_id.as_str()),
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

/// Checks a provider the way it will be used later: with a real, tiny request.
#[tauri::command]
pub async fn test_provider_connection(
    state: State<'_, Arc<AppState>>,
    provider: String,
    api_key: Option<String>,
    model: Option<String>,
) -> Result<String, String> {
    let key = api_key.unwrap_or_default().trim().to_string();
    let provider = provider.trim().to_lowercase();
    if key.is_empty() && matches!(provider.as_str(), "openrouter" | "groq") {
        return Err("Bitte gib zuerst einen API-Key ein.".to_string());
    }

    if provider == "groq" {
        let started = Instant::now();
        let resp = shared_http_client()
            .get("https://api.groq.com/openai/v1/models")
            .bearer_auth(key)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| format!("Groq nicht erreichbar: {}", e))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(llm::http_error("Groq", status.as_u16(), &body));
        }
        return Ok(format!("Verbunden · {} ms", started.elapsed().as_millis()));
    }

    let mut cfg = state.store.get_config();
    let kind = match provider.as_str() {
        "openrouter" => {
            cfg.openrouter_api_key = key;
            // Loads what the models accept, so the test request is built like a real one.
            llm::prewarm_openrouter().await;
            CleanupProvider::Openrouter
        }
        "claude" => CleanupProvider::Claude,
        "codex" => CleanupProvider::Codex,
        other => return Err(format!("Unbekannter Provider: {}", other)),
    };
    let model = model.unwrap_or_else(|| match kind {
        CleanupProvider::Claude => cfg.claude_model.clone(),
        CleanupProvider::Codex => cfg.codex_model.clone(),
        _ => cfg.openrouter_model.clone(),
    });
    let backend = Backend::for_provider(kind, &model, &cfg)
        .ok_or_else(|| "Es ist kein Modell eingetragen.".to_string())?;
    let reply = llm::chat(
        &backend,
        &ChatRequest {
            system: "Answer with the single word OK.",
            user: "Ready?",
            max_tokens: 32,
            timeout: Duration::from_secs(40),
        },
    )
    .await?;
    Ok(format!("Verbunden · {} ms", reply.ms))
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

#[tauri::command(async)]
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

/// Starts a recording that runs until it is stopped. Used by buttons, where no key is held.
#[tauri::command]
pub async fn start_dictation(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    if !state.is_recording.load(Ordering::SeqCst) {
        state.hands_free_locked.store(true, Ordering::SeqCst);
    }
    state.dictation.begin(false).await
}

#[tauri::command]
pub async fn stop_dictation(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<DictationEntry>, String> {
    state.dictation.finish().await
}

#[tauri::command]
pub fn toggle_dictation(state: State<'_, Arc<AppState>>) {
    dictation::toggle(&state);
}

#[tauri::command]
pub fn cancel_dictation(state: State<'_, Arc<AppState>>) {
    dictation::cancel_from_ui(&state);
}

#[tauri::command]
pub fn get_pill_state(state: State<'_, Arc<AppState>>) -> Option<PillPayload> {
    state.pill.current()
}

#[tauri::command]
pub fn set_pill_hot_rect(state: State<'_, Arc<AppState>>, rect: HotRect) {
    state.pill.set_hot_rect(rect);
}

#[tauri::command]
pub fn drag_pill(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    phase: String,
) -> Result<(), String> {
    pill::drag(&app, &state, &phase)
}

#[tauri::command]
pub fn run_pill_action(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: PillAction,
) -> Result<(), String> {
    dictation::run_action(&app, state.inner(), action)
}

/// Closes the message in the bar.
#[tauri::command]
pub fn dismiss_pill(app: AppHandle, state: State<'_, Arc<AppState>>) {
    pill::settle(&app, state.inner());
}

#[tauri::command]
pub async fn start_meeting(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Meeting, String> {
    meeting::start(app, state.inner().clone()).await
}

#[tauri::command]
pub fn stop_meeting(state: State<'_, Arc<AppState>>) {
    state.meetings.stop();
}

#[tauri::command]
pub fn active_meeting(state: State<'_, Arc<AppState>>) -> Option<String> {
    state.meetings.active_id()
}

#[tauri::command]
pub async fn list_meetings(state: State<'_, Arc<AppState>>) -> Result<Vec<MeetingInfo>, String> {
    Ok(state.meetings.list())
}

#[tauri::command]
pub async fn get_meeting(state: State<'_, Arc<AppState>>, id: String) -> Result<Meeting, String> {
    state.meetings.get(&id)
}

#[tauri::command]
pub async fn rename_meeting(
    state: State<'_, Arc<AppState>>,
    id: String,
    title: String,
) -> Result<Meeting, String> {
    state.meetings.rename(&id, &title)
}

#[tauri::command]
pub async fn set_meeting_notes(
    state: State<'_, Arc<AppState>>,
    id: String,
    notes: String,
) -> Result<(), String> {
    state.meetings.set_notes(&id, notes)
}

#[tauri::command]
pub async fn set_meeting_step_done(
    state: State<'_, Arc<AppState>>,
    id: String,
    index: usize,
    done: bool,
) -> Result<Meeting, String> {
    state.meetings.set_step_done(&id, index, done)
}

#[tauri::command]
pub async fn summarize_meeting(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    meeting::summarize(app, state.inner().clone(), id).await
}

#[tauri::command]
pub async fn transcribe_meeting_again(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    meeting::transcribe_again(app, state.inner().clone(), id).await
}

#[tauri::command]
pub async fn ask_meeting(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    question: String,
) -> Result<Meeting, String> {
    meeting::ask_meeting(app, state.inner().clone(), id, question).await
}

#[tauri::command]
pub async fn copy_meeting(
    state: State<'_, Arc<AppState>>,
    id: String,
    with_transcript: bool,
) -> Result<(), String> {
    let meeting = state.meetings.get(&id)?;
    copy_text_to_clipboard(&meeting::markdown(&meeting, with_transcript))
}

#[tauri::command]
pub async fn delete_meeting(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.meetings.delete(&id)
}

#[tauri::command]
pub async fn delete_meeting_audio(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Meeting, String> {
    state.meetings.delete_audio(&id)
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

#[tauri::command(async)]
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
