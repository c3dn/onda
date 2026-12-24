mod audio;
mod children;
mod commands;
mod context;
mod dictation;
mod dsp;
mod engine;
mod hardware;
mod hotkey;
mod llm;
mod meeting;
mod models;
mod paste;
mod pill;
mod pipeline;
mod sound;
mod store;
mod subscription;
mod types;
mod updater;

use audio::AudioManager;
use commands::{
    start_meeting, stop_meeting, active_meeting, list_meetings, get_meeting, rename_meeting,
    set_meeting_notes, set_meeting_step_done, summarize_meeting, transcribe_meeting_again,
    ask_meeting, copy_meeting, delete_meeting, delete_meeting_audio,
    add_dictionary_term, add_snippet, cancel_dictation, check_accessibility_permission,
    check_for_updates, clear_history, copy_text, delete_dictionary_term, delete_history_entry,
    delete_snippet, dismiss_pill, download_model_by_id, drag_pill, get_config, get_dictionary,
    get_engine_status, get_hardware_info, get_history, get_pill_state, get_snippets,
    install_online_update, list_available_models, list_microphones, pause_hotkeys,
    remove_model_by_id, request_accessibility_permission, restart_engines, run_all_in_one_setup,
    run_pill_action, set_pill_hot_rect, set_sandbox_mode, start_dictation, start_mic_test,
    stop_dictation, stop_mic_test, test_provider_connection, toggle_dictation,
    toggle_undo_ai_edit, update_config, AppState,
};
use engine::EngineManager;
#[cfg(not(target_os = "windows"))]
use hotkey::HotkeyEdge;
use hotkey::HotkeyManager;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::AppStore;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;
#[cfg(not(target_os = "windows"))]
use tauri_plugin_global_shortcut::ShortcutState;

/// Debug builds keep their own data, so developing never touches real dictations or settings.
const DATA_FOLDER: &str = if cfg!(debug_assertions) {
    "dev.c3dn.onda.dev"
} else {
    "dev.c3dn.onda"
};

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn resolve_app_data_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("ONDA_DATA_DIR").filter(|d| !d.is_empty()) {
        return dir.into();
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return std::path::PathBuf::from(appdata).join(DATA_FOLDER);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(DATA_FOLDER);
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return std::path::PathBuf::from(xdg).join(DATA_FOLDER);
        }
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home)
                .join(".local")
                .join("share")
                .join(DATA_FOLDER);
        }
    }
    std::env::temp_dir().join("onda")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    children::put_app_first();

    // Initialize and register AppState BEFORE creating any WebView windows so
    // frontend IPC calls on initial mount can NEVER race with `.manage()`.
    let data_dir = resolve_app_data_dir();
    let meetings = meeting::Meetings::new(&data_dir);
    let store = Arc::new(AppStore::load(data_dir.clone()));
    let audio = Arc::new(AudioManager::new());
    let engine = Arc::new(EngineManager::new(data_dir));
    let hotkeys_paused = Arc::new(AtomicBool::new(false));
    let is_recording = Arc::new(AtomicBool::new(false));
    let hotkey_manager = Arc::new(HotkeyManager::new(
        hotkeys_paused.clone(),
        is_recording.clone(),
    ));

    let state = Arc::new(AppState {
        store,
        audio,
        engine,
        hotkey_manager,
        hotkeys_paused,
        is_recording,
        is_processing: AtomicBool::new(false),
        sandbox_mode: AtomicBool::new(false),
        hands_free_locked: AtomicBool::new(false),
        active_command_mode: AtomicBool::new(false),
        press_started_at: Mutex::new(None),
        last_tap_released_at: Mutex::new(None),
        dictation: Default::default(),
        pill: Default::default(),
        meetings,
    });

    let setup_state = state.clone();

    let builder = tauri::Builder::default();
    // Two copies of Onda would both listen to the hotkey and paste everything twice. This has to
    // be the first plugin.
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        show_main_window(app);
    }));

    builder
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
                        dictation::on_hotkey(app.clone(), state, kind, edge);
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

            dictation::start_workers(app.handle().clone(), state.clone());
            pill::start_watcher(app.handle().clone(), state.clone());
            pill::refresh(app.handle(), &state);

            // Register saved global hotkeys and start native listener (Windows)
            let cfg = store.get_config();
            let _ = hotkey_manager.update_bindings(app.handle(), &cfg);
            {
                let app_for_hk = app.handle().clone();
                let state_for_hk = state.clone();
                hotkey_manager.start_listener(move |kind, edge| {
                    dictation::on_hotkey(app_for_hk.clone(), state_for_hk.clone(), kind, edge);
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
            let meeting_i = MenuItem::with_id(
                app,
                "meeting",
                "Meeting aufnehmen / beenden",
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Onda beenden", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &toggle_i, &meeting_i, &sep, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Onda")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main_window(app),
                    "toggle" => dictation::toggle(app.state::<Arc<AppState>>().inner()),
                    "meeting" => {
                        let state = app.state::<Arc<AppState>>().inner().clone();
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if state.meetings.active_id().is_some() {
                                state.meetings.stop();
                                return;
                            }
                            if let Err(e) = meeting::start(app.clone(), state.clone()).await {
                                pill::notice(&app, &state, types::PillStatus::Error, e.into());
                            }
                        });
                    }
                    "quit" => {
                        let state = app.state::<Arc<AppState>>();
                        if state.meetings.active_id().is_some() {
                            // The recording is complete on disk after this. Onda offers to finish
                            // the meeting the next time it is opened.
                            state.meetings.stop();
                            std::thread::sleep(Duration::from_millis(400));
                        }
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
                        show_main_window(tray.app_handle());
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
            toggle_dictation,
            cancel_dictation,
            get_pill_state,
            set_pill_hot_rect,
            drag_pill,
            run_pill_action,
            dismiss_pill,
            start_meeting,
            stop_meeting,
            active_meeting,
            list_meetings,
            get_meeting,
            rename_meeting,
            set_meeting_notes,
            set_meeting_step_done,
            summarize_meeting,
            transcribe_meeting_again,
            ask_meeting,
            copy_meeting,
            delete_meeting,
            delete_meeting_audio,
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
