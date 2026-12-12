mod audio;
mod commands;
mod context;
mod engine;
mod hardware;
mod hotkey;
mod models;
mod paste;
mod pipeline;
mod sound;
mod store;
mod types;
mod updater;

use audio::AudioManager;
use commands::{
    add_dictionary_term, add_snippet, begin_dictation_flow, begin_session_flow_with_cue,
    cancel_dictation, cancel_dictation_silent, check_accessibility_permission, check_for_updates,
    clear_history, copy_text, delete_dictionary_term, delete_history_entry, delete_snippet,
    download_model_by_id, finish_dictation_flow, get_config, get_dictionary, get_engine_status,
    get_hardware_info, get_history, get_snippets, install_online_update, list_available_models,
    list_microphones, pause_hotkeys, remove_model_by_id, request_accessibility_permission,
    restart_engines, run_all_in_one_setup, set_sandbox_mode, start_dictation, start_mic_test,
    stop_dictation, stop_mic_test, test_provider_connection, toggle_undo_ai_edit, update_config,
    AppState,
};
use engine::EngineManager;
use hotkey::{HotkeyEdge, HotkeyKind, HotkeyManager};
use sound::SoundCue;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::AppStore;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;
#[cfg(not(target_os = "windows"))]
use tauri_plugin_global_shortcut::ShortcutState;
use types::HotkeyMode;

fn handle_hotkey_event(
    app_handle: AppHandle,
    state: Arc<AppState>,
    kind: HotkeyKind,
    edge: HotkeyEdge,
) {
    if state.hotkeys_paused.load(Ordering::SeqCst) {
        return;
    }

    let cfg = state.store.get_config();
    let is_command = kind == HotkeyKind::Command;

    if is_command && (!cfg.command_mode_enabled || state.sandbox_mode.load(Ordering::SeqCst)) {
        return;
    }

    if edge == HotkeyEdge::Cancelled {
        *state.press_started_at.lock().unwrap() = None;
        *state.last_tap_released_at.lock().unwrap() = None;
        cancel_dictation_silent(&app_handle, &state);
        return;
    }

    let listen_label = if is_command { "Befehl…" } else { "Hört zu…" };
    let hands_free_label = if is_command {
        "Befehl · Hands-Free"
    } else {
        "Hands-Free"
    };

    match (cfg.hotkey_mode, edge) {
        (HotkeyMode::Smart, HotkeyEdge::Pressed) => {
            // Ignore OS key-repeat while key is already held down
            {
                let mut pressed = state.press_started_at.lock().unwrap();
                if pressed.is_some() {
                    return;
                }
                *pressed = Some(Instant::now());
            }

            // If Hands-Free is currently locked, a single tap stops & pastes!
            if state.hands_free_locked.swap(false, Ordering::SeqCst) {
                *state.last_tap_released_at.lock().unwrap() = None;
                tauri::async_runtime::spawn(async move {
                    let _ = finish_dictation_flow(app_handle, state).await;
                });
                return;
            }

            // Check if this is the 2nd tap of a quick double-tap (< 420ms)
            let is_double_tap = {
                let mut last_up = state.last_tap_released_at.lock().unwrap();
                let matched = last_up
                    .map(|t| t.elapsed() <= Duration::from_millis(420))
                    .unwrap_or(false);
                *last_up = None;
                matched
            };

            if is_double_tap {
                state.hands_free_locked.store(true, Ordering::SeqCst);
                tauri::async_runtime::spawn(async move {
                    let _ = begin_session_flow_with_cue(
                        app_handle,
                        state,
                        hands_free_label,
                        Some(SoundCue::HandsFreeLock),
                        is_command,
                    )
                    .await;
                });
            } else {
                tauri::async_runtime::spawn(async move {
                    let _ = begin_session_flow_with_cue(
                        app_handle,
                        state,
                        listen_label,
                        Some(SoundCue::Start),
                        is_command,
                    )
                    .await;
                });
            }
        }
        (HotkeyMode::Smart, HotkeyEdge::Released) => {
            let held_for = state
                .press_started_at
                .lock()
                .unwrap()
                .take()
                .map(|t| t.elapsed());

            // Stay recording when Hands-Free Lock is engaged
            if state.hands_free_locked.load(Ordering::SeqCst) {
                return;
            }

            // Quick tap (< 260ms) arms the double-tap window without transcribing noise
            if held_for
                .map(|d| d < Duration::from_millis(260))
                .unwrap_or(false)
            {
                *state.last_tap_released_at.lock().unwrap() = Some(Instant::now());
                cancel_dictation_silent(&app_handle, &state);
            } else {
                *state.last_tap_released_at.lock().unwrap() = None;
                tauri::async_runtime::spawn(async move {
                    let _ = finish_dictation_flow(app_handle, state).await;
                });
            }
        }
        (HotkeyMode::PushToTalk, HotkeyEdge::Pressed) => {
            {
                let mut pressed = state.press_started_at.lock().unwrap();
                if pressed.is_some() {
                    return;
                }
                *pressed = Some(Instant::now());
            }
            tauri::async_runtime::spawn(async move {
                let _ = begin_session_flow_with_cue(
                    app_handle,
                    state,
                    listen_label,
                    Some(SoundCue::Start),
                    is_command,
                )
                .await;
            });
        }
        (HotkeyMode::PushToTalk, HotkeyEdge::Released) => {
            *state.press_started_at.lock().unwrap() = None;
            tauri::async_runtime::spawn(async move {
                let _ = finish_dictation_flow(app_handle, state).await;
            });
        }
        (HotkeyMode::Toggle, HotkeyEdge::Pressed) => {
            let recording = state.is_recording.load(Ordering::SeqCst);
            tauri::async_runtime::spawn(async move {
                if recording {
                    let _ = finish_dictation_flow(app_handle, state).await;
                } else {
                    let _ = begin_session_flow_with_cue(
                        app_handle,
                        state,
                        listen_label,
                        Some(SoundCue::Start),
                        is_command,
                    )
                    .await;
                }
            });
        }
        _ => {}
    }
}

fn resolve_app_data_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return std::path::PathBuf::from(appdata).join("dev.c3dn.onda");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("dev.c3dn.onda");
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return std::path::PathBuf::from(xdg).join("dev.c3dn.onda");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("dev.c3dn.onda");
        }
    }
    std::env::temp_dir().join("onda")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize and register AppState BEFORE creating any WebView windows so
    // frontend IPC calls on initial mount can NEVER race with `.manage()`.
    let data_dir = resolve_app_data_dir();
    let store = Arc::new(AppStore::load(data_dir.clone()));
    let audio = Arc::new(AudioManager::new());
    let engine = Arc::new(EngineManager::new(data_dir));
    let hotkeys_paused = Arc::new(AtomicBool::new(false));
    let hotkey_manager = Arc::new(HotkeyManager::new(hotkeys_paused.clone()));

    let state = Arc::new(AppState {
        store: store.clone(),
        audio,
        engine: engine.clone(),
        hotkey_manager: hotkey_manager.clone(),
        hotkeys_paused,
        is_recording: Arc::new(AtomicBool::new(false)),
        is_processing: Arc::new(AtomicBool::new(false)),
        sandbox_mode: Arc::new(AtomicBool::new(false)),
        hands_free_locked: Arc::new(AtomicBool::new(false)),
        active_command_mode: Arc::new(AtomicBool::new(false)),
        active_app_at_start: Mutex::new(None),
        press_started_at: Mutex::new(None),
        last_tap_released_at: Mutex::new(None),
        streaming: Mutex::new(None),
    });

    let setup_state = state.clone();

    tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    #[cfg(not(target_os = "windows"))]
                    {
                        let state = app.state::<Arc<AppState>>().inner().clone();
                        let Some(kind) = state.hotkey_manager.resolve_shortcut(shortcut) else {
                            return;
                        };
                        let edge = match event.state() {
                            ShortcutState::Pressed => HotkeyEdge::Pressed,
                            ShortcutState::Released => HotkeyEdge::Released,
                        };
                        handle_hotkey_event(app.clone(), state, kind, edge);
                    }
                    #[cfg(target_os = "windows")]
                    {
                        let _ = (app, shortcut, event);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let state = setup_state.clone();
            let store = state.store.clone();
            let hotkey_manager = state.hotkey_manager.clone();

            // Register saved global hotkeys and start native listener (Windows)
            let cfg = store.get_config();
            let _ = hotkey_manager.update_bindings(app.handle(), &cfg);
            {
                let app_for_hk = app.handle().clone();
                let state_for_hk = state.clone();
                hotkey_manager.start_listener(move |kind, edge| {
                    handle_hotkey_event(app_for_hk.clone(), state_for_hk.clone(), kind, edge);
                });
            }

            // Auto-warm local engines in background if onboarding was already completed
            if cfg.onboarding_completed {
                let app_handle = app.handle().clone();
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
                    let cfg = st.store.get_config();
                    if let Ok(status) = st.engine.ensure_started(&app_handle, &cfg).await {
                        let _ = app_handle.emit("onda://engine-status", status);
                    }
                });
            }

            // Idle VRAM Auto-Unload watchdog: checks every 60s and unloads local llama-server
            // after `idle_unload_minutes` of inactivity so GPU VRAM is freed for gaming.
            {
                let app_handle = app.handle().clone();
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
                    let mut interval = tokio::time::interval(Duration::from_secs(60));
                    interval.tick().await; // skip immediate first tick
                    loop {
                        interval.tick().await;
                        let cfg = st.store.get_config();
                        if cfg.idle_unload_minutes == 0 {
                            continue;
                        }
                        if st.is_recording.load(Ordering::SeqCst)
                            || st.is_processing.load(Ordering::SeqCst)
                        {
                            continue;
                        }
                        let threshold = Duration::from_secs(cfg.idle_unload_minutes as u64 * 60);
                        if st.engine.is_llama_running() && st.engine.idle_duration() >= threshold {
                            st.engine.stop_llama();
                            let status = st.engine.status(&app_handle, &cfg);
                            let _ = app_handle.emit("onda://engine-status", status);
                        }
                    }
                });
            }

            // Build native System Tray (Windows tray / macOS Menu Bar)
            let open_i = MenuItem::with_id(app, "open", "Onda öffnen", true, None::<&str>)?;
            let toggle_i = MenuItem::with_id(
                app,
                "toggle",
                "Diktat starten / stoppen",
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Onda beenden", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &toggle_i, &sep, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Onda — Local Voice Dictation")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                    "toggle" => {
                        let state = app.state::<Arc<AppState>>().inner().clone();
                        let app_handle = app.clone();
                        let recording = state.is_recording.load(Ordering::SeqCst);
                        tauri::async_runtime::spawn(async move {
                            if recording {
                                let _ = finish_dictation_flow(app_handle, state).await;
                            } else {
                                let _ = begin_dictation_flow(app_handle, state).await;
                            }
                        });
                    }
                    "quit" => {
                        let state = app.state::<Arc<AppState>>();
                        state.engine.stop_all();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            // Hide main window to tray on close instead of terminating background dictation
            if let Some(main_win) = app.get_webview_window("main") {
                let win_clone = main_win.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_hardware_info,
            get_config,
            update_config,
            list_available_models,
            download_model_by_id,
            remove_model_by_id,
            get_engine_status,
            run_all_in_one_setup,
            test_provider_connection,
            restart_engines,
            list_microphones,
            start_mic_test,
            stop_mic_test,
            start_dictation,
            stop_dictation,
            cancel_dictation,
            set_sandbox_mode,
            pause_hotkeys,
            get_history,
            toggle_undo_ai_edit,
            delete_history_entry,
            clear_history,
            copy_text,
            check_accessibility_permission,
            request_accessibility_permission,
            get_dictionary,
            add_dictionary_term,
            delete_dictionary_term,
            get_snippets,
            add_snippet,
            delete_snippet,
            check_for_updates,
            install_online_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Onda");
}
