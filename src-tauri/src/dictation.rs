//! What happens between pressing the hotkey and the text arriving in the other program.
//!
//! Two workers keep things in order. The first one owns the microphone and handles start, stop and
//! cancel strictly one after another, so a quick release can never overtake the press. The second
//! one turns finished recordings into text, so the next dictation can start while the previous one
//! is still being written.

use crate::audio::RecordedAudio;
use crate::commands::AppState;
use crate::context::{detect_active_app, resolve_app_tone};
use crate::hotkey::{HotkeyEdge, HotkeyKind};
use crate::llm::{self, Backend};
use crate::paste::{capture_selected_text, copy_text_to_clipboard, paste_into_active_app};
use crate::pill::{self, Message};
use crate::pipeline::{
    apply_snippets, build_entry, cleanup_enabled, cleanup_prompt_for, cleanup_transcript,
    join_streaming_segments, run_command_transform, transcribe_wav_with_context,
    worth_asking_a_model,
};
use crate::sound::{play_cue, SoundCue};
use crate::types::{
    AppTone, CleanupProvider, DictationEntry, DictionaryTerm, GpuBackend, HotkeyMode, OndaConfig,
    PillAction, PillStatus, SttProvider,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, oneshot};

/// The last sound often arrives after the key is already up.
const TAIL: Duration = Duration::from_millis(120);
/// Anything shorter is an accidental tap.
const MIN_RECORDING_MS: u64 = 220;
/// A recording of this length is kept after cancelling, so it can be brought back.
const KEEP_CANCELLED_MS: u64 = 2_000;
const TAP: Duration = Duration::from_millis(260);
const DOUBLE_TAP: Duration = Duration::from_millis(420);
const MAX_MINUTES: u64 = 20;
/// A leftover shorter than this is transcribed together with the piece before it: speech models
/// guess badly when they only hear one or two words.
const SHORT_TAIL_S: f32 = 2.5;
const RECENT_CONTEXT_WINDOW_SECS: i64 = 120;
/// A computer that takes longer than this is too busy for drafts: one that turns out to be useless
/// would hold up the real transcript.
const DRAFT_BUDGET_MS: u64 = 900;

type Reply<T> = Option<oneshot::Sender<Result<T, String>>>;

pub enum Command {
    Begin {
        command_mode: bool,
        reply: Reply<()>,
    },
    Finish {
        /// Set by the time limit, so it cannot stop a later recording.
        only_session: Option<u64>,
        reply: Reply<Option<DictationEntry>>,
    },
    Cancel,
}

/// Everything about a dictation that is decided when it starts.
struct Session {
    id: u64,
    config: OndaConfig,
    command_mode: bool,
    sandbox: bool,
    app: Option<String>,
    tone: AppTone,
    instruction: Option<String>,
    dictionary: Vec<DictionaryTerm>,
    /// What was dictated into the same app just before.
    recent: Option<String>,
    live: Option<LiveTranscript>,
}

struct Segment {
    start: usize,
    text: String,
}

#[derive(Default)]
struct Progress {
    committed: usize,
    segments: Vec<Segment>,
    draft: Option<Draft>,
}

/// The text of everything after the last finished piece, made during a pause. When nothing more is
/// said, it is the result, and the user does not have to wait for it.
struct Draft {
    start: usize,
    end: usize,
    text: String,
}

/// What the live transcript works on next.
enum Snapshot {
    Piece(Vec<u8>, usize),
    Draft(Vec<u8>, usize),
}

/// Transcribes a dictation while it is still being spoken.
struct LiveTranscript {
    stop: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    task: tauri::async_runtime::JoinHandle<()>,
}

struct Job {
    session: Session,
    audio: RecordedAudio,
    progress: Progress,
    reply: Reply<Option<DictationEntry>>,
}

#[derive(Default)]
pub struct Dictation {
    commands: OnceLock<mpsc::UnboundedSender<Command>>,
    jobs: OnceLock<mpsc::UnboundedSender<Job>>,
    sessions: AtomicU64,
    /// A recording that was cancelled or could not be transcribed.
    kept: Mutex<Option<Job>>,
    /// A text that could not be pasted.
    unpasted: Mutex<Option<String>>,
}

impl Dictation {
    pub fn send(&self, command: Command) {
        if let Some(tx) = self.commands.get() {
            let _ = tx.send(command);
        }
    }

    pub async fn begin(&self, command_mode: bool) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send(Command::Begin {
            command_mode,
            reply: Some(tx),
        });
        rx.await.map_err(|_| "Aufnahme abgebrochen".to_string())?
    }

    pub async fn finish(&self) -> Result<Option<DictationEntry>, String> {
        let (tx, rx) = oneshot::channel();
        self.send(Command::Finish {
            only_session: None,
            reply: Some(tx),
        });
        rx.await.unwrap_or(Ok(None))
    }
}

/// Starts the two workers. Called once, when the app handle exists.
pub fn start_workers(app: AppHandle, state: Arc<AppState>) {
    let (commands_tx, mut commands_rx) = mpsc::unbounded_channel();
    let (jobs_tx, mut jobs_rx) = mpsc::unbounded_channel::<Job>();
    let _ = state.dictation.commands.set(commands_tx);
    let _ = state.dictation.jobs.set(jobs_tx);

    {
        let (app, state) = (app.clone(), state.clone());
        tauri::async_runtime::spawn(async move {
            let mut session: Option<Session> = None;
            while let Some(command) = commands_rx.recv().await {
                match command {
                    Command::Begin {
                        command_mode,
                        reply,
                    } => {
                        let result = if session.is_some() {
                            Ok(())
                        } else {
                            begin(&app, &state, command_mode).await.map(|s| {
                                session = Some(s);
                            })
                        };
                        if let Some(reply) = reply {
                            let _ = reply.send(result);
                        }
                    }
                    Command::Finish {
                        only_session,
                        reply,
                    } => {
                        let stale = only_session
                            .is_some_and(|id| session.as_ref().map(|s| s.id) != Some(id));
                        match (stale, session.is_some()) {
                            (false, true) => {
                                let s = session.take().expect("checked");
                                finish(&app, &state, s, reply).await;
                            }
                            _ => {
                                if let Some(reply) = reply {
                                    let _ = reply.send(Ok(None));
                                }
                            }
                        }
                    }
                    Command::Cancel => {
                        if let Some(s) = session.take() {
                            cancel(&app, &state, s).await;
                        }
                    }
                }
            }
        });
    }

    tauri::async_runtime::spawn(async move {
        while let Some(mut job) = jobs_rx.recv().await {
            state.is_processing.store(true, Ordering::SeqCst);
            let reply = job.reply.take();
            let result = process(&app, &state, job).await;
            state.is_processing.store(false, Ordering::SeqCst);
            state.engine.touch_activity();
            if let Some(reply) = reply {
                let _ = reply.send(result);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Hotkeys
// ---------------------------------------------------------------------------

pub fn on_hotkey(app: AppHandle, state: Arc<AppState>, kind: HotkeyKind, edge: HotkeyEdge) {
    if state.hotkeys_paused.load(Ordering::SeqCst) {
        return;
    }
    if kind == HotkeyKind::PasteLast {
        if edge == HotkeyEdge::Pressed {
            tauri::async_runtime::spawn(async move { paste_last(&app, &state).await });
        }
        return;
    }
    let cfg = state.store.get_config();
    let command_mode = kind == HotkeyKind::Command;
    if command_mode && (!cfg.command_mode_enabled || state.sandbox_mode.load(Ordering::SeqCst)) {
        return;
    }
    let begin = || {
        state.dictation.send(Command::Begin {
            command_mode,
            reply: None,
        })
    };
    let finish = || {
        state.dictation.send(Command::Finish {
            only_session: None,
            reply: None,
        })
    };

    match edge {
        HotkeyEdge::Cancelled => {
            *state.press_started_at.lock().unwrap() = None;
            *state.last_tap_released_at.lock().unwrap() = None;
            state.hands_free_locked.store(false, Ordering::SeqCst);
            state.dictation.send(Command::Cancel);
        }
        HotkeyEdge::Pressed => {
            // While recording hands-free, one press of any of the keys ends it.
            if state.hands_free_locked.swap(false, Ordering::SeqCst) {
                *state.last_tap_released_at.lock().unwrap() = None;
                finish();
                return;
            }
            {
                // macOS repeats the event while the key is held.
                let mut pressed = state.press_started_at.lock().unwrap();
                if pressed.is_some() {
                    return;
                }
                *pressed = Some(Instant::now());
            }
            let double_tap = state
                .last_tap_released_at
                .lock()
                .unwrap()
                .take()
                .is_some_and(|t| t.elapsed() <= DOUBLE_TAP);
            let lock = cfg.hotkey_mode == HotkeyMode::Toggle
                || (cfg.hotkey_mode == HotkeyMode::Smart && double_tap);
            state.hands_free_locked.store(lock, Ordering::SeqCst);
            begin();
        }
        HotkeyEdge::Released => {
            let Some(pressed_at) = state.press_started_at.lock().unwrap().take() else {
                return;
            };
            if state.hands_free_locked.load(Ordering::SeqCst) {
                return;
            }
            if cfg.hotkey_mode == HotkeyMode::Smart && pressed_at.elapsed() < TAP {
                *state.last_tap_released_at.lock().unwrap() = Some(Instant::now());
                state.dictation.send(Command::Cancel);
            } else {
                finish();
            }
        }
    }
}

/// Click on the bar or the tray entry: starts hands-free, or finishes what is running.
pub fn toggle(state: &AppState) {
    if state.is_recording.load(Ordering::SeqCst) {
        state.hands_free_locked.store(false, Ordering::SeqCst);
        state.dictation.send(Command::Finish {
            only_session: None,
            reply: None,
        });
    } else {
        state.hands_free_locked.store(true, Ordering::SeqCst);
        state.dictation.send(Command::Begin {
            command_mode: false,
            reply: None,
        });
    }
}

pub fn cancel_from_ui(state: &AppState) {
    *state.press_started_at.lock().unwrap() = None;
    *state.last_tap_released_at.lock().unwrap() = None;
    state.hands_free_locked.store(false, Ordering::SeqCst);
    state.dictation.send(Command::Cancel);
}

// ---------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------

async fn begin(
    app: &AppHandle,
    state: &Arc<AppState>,
    command_mode: bool,
) -> Result<Session, String> {
    state.is_recording.store(true, Ordering::SeqCst);
    state.active_command_mode.store(command_mode, Ordering::SeqCst);
    let config = state.store.get_config();

    // The microphone comes first: every millisecond before it is a lost syllable.
    pill::show(app, state, PillStatus::Listening, "");
    if let Err(e) = state
        .audio
        .start_recording(config.microphone_name.clone(), app.clone())
        .await
    {
        end_recording_state(state);
        pill::notice(app, state, PillStatus::Error, e.clone().into());
        return Err(e);
    }
    let cue = if state.hands_free_locked.load(Ordering::SeqCst) {
        SoundCue::HandsFreeLock
    } else {
        SoundCue::Start
    };
    play_cue(cue, config.sound_feedback);

    let id = state.dictation.sessions.fetch_add(1, Ordering::SeqCst) + 1;
    let active_app = tokio::task::spawn_blocking(detect_active_app)
        .await
        .unwrap_or(None);
    let (tone, instruction) = resolve_app_tone(active_app.as_deref(), &config);
    let recent = recent_same_app_context(
        &state.store.get_history(),
        active_app.as_deref(),
        chrono::Utc::now(),
        2,
    );
    let mut session = Session {
        id,
        command_mode,
        sandbox: state.sandbox_mode.load(Ordering::SeqCst),
        app: active_app,
        tone,
        instruction,
        dictionary: state.store.get_dictionary(),
        recent,
        live: None,
        config,
    };

    warm_up(app, state, &session);
    if session.config.streaming_enabled && !command_mode {
        session.live = Some(start_live_transcript(state, &session));
    }
    watch_time_limit(app, state, id);
    Ok(session)
}

fn end_recording_state(state: &AppState) {
    state.is_recording.store(false, Ordering::SeqCst);
    state.hands_free_locked.store(false, Ordering::SeqCst);
}

/// Loads models and opens connections while the user is still speaking.
fn warm_up(app: &AppHandle, state: &Arc<AppState>, session: &Session) {
    let (app, state, cfg) = (app.clone(), state.clone(), session.config.clone());
    let uses_openrouter = cfg.stt_provider == SttProvider::Openrouter
        || (cleanup_enabled(&cfg) && cfg.cleanup_provider == CleanupProvider::Openrouter);
    if uses_openrouter {
        tauri::async_runtime::spawn(llm::prewarm_openrouter());
    }
    if cleanup_enabled(&cfg)
        && cfg.cleanup_provider == CleanupProvider::Claude
        && !session.command_mode
    {
        let system = cleanup_prompt(session);
        let model = cfg.claude_model.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::subscription::prewarm_claude(&model, &system)
        });
    }
    tauri::async_runtime::spawn(async move {
        let _ = state.engine.ensure_started(&app, &cfg).await;
    });
}

fn cleanup_prompt(session: &Session) -> String {
    cleanup_prompt_for(
        &session.config,
        &session.dictionary,
        session.tone,
        session.instruction.as_deref(),
        session.app.as_deref(),
        session.recent.as_deref(),
    )
}

fn start_live_transcript(state: &Arc<AppState>, session: &Session) -> LiveTranscript {
    let stop = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(Progress::default()));
    let (state, cfg) = (state.clone(), session.config.clone());
    let (dictionary, tone) = (session.dictionary.clone(), session.tone);
    let recent = session.recent.clone();
    let (stopped, shared) = (stop.clone(), progress.clone());

    let task = tauri::async_runtime::spawn(async move {
        let mut failures = 0;
        // Services bill every request, and without a graphics card a draft takes too long.
        let mut drafts =
            cfg.stt_provider == SttProvider::Local && cfg.gpu_backend != GpuBackend::Cpu;
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if stopped.load(Ordering::SeqCst) || failures >= 3 {
                return;
            }
            if !state.engine.is_stt_ready(&cfg) {
                continue;
            }
            let (start, said, heard_until) = {
                let p = shared.lock().unwrap();
                let heard_until = p.draft.as_ref().map_or(p.committed, |d| d.end);
                (p.committed, spoken(&p.segments), heard_until)
            };
            let audio = state.audio.clone();
            let whisper_mode = cfg.whisper_mode;
            // Cutting and resampling half a minute of audio is too much for an async worker.
            let snapshot = tokio::task::spawn_blocking(move || {
                if let Some((wav, next)) = audio.snapshot_wav_since(start, whisper_mode) {
                    return Some(Snapshot::Piece(wav, next));
                }
                let (wav, end) = drafts
                    .then(|| audio.snapshot_at_pause(start, heard_until, whisper_mode))
                    .flatten()?;
                Some(Snapshot::Draft(wav, end))
            })
            .await
            .unwrap_or(None);
            let (wav, next, is_draft) = match snapshot {
                None => continue,
                Some(Snapshot::Piece(wav, next)) => (wav, next, false),
                Some(Snapshot::Draft(wav, end)) => (wav, end, true),
            };
            if wav.is_empty() {
                shared.lock().unwrap().committed = next;
                continue;
            }
            let context = if said.is_empty() {
                recent.clone()
            } else {
                Some(said)
            };
            match transcribe_wav_with_context(
                wav,
                &cfg,
                &dictionary,
                tone,
                context.as_deref(),
                // A draft may become the final text, so it gets the same care.
                !is_draft,
            )
            .await
            {
                Ok((text, ms)) if is_draft => {
                    failures = 0;
                    drafts = ms <= DRAFT_BUDGET_MS;
                    shared.lock().unwrap().draft = Some(Draft {
                        start,
                        end: next,
                        text,
                    });
                }
                Ok((text, _)) => {
                    failures = 0;
                    let mut p = shared.lock().unwrap();
                    p.draft = None;
                    if !text.trim().is_empty() {
                        p.segments.push(Segment { start, text });
                    }
                    p.committed = next;
                }
                // The end of the recording covers whatever is missing here.
                Err(_) => {
                    failures += 1;
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    });
    LiveTranscript {
        stop,
        progress,
        task,
    }
}

impl LiveTranscript {
    /// Lets a running piece finish, but does not wait forever for it.
    async fn finish(self) -> Progress {
        self.stop.store(true, Ordering::SeqCst);
        let mut task = self.task;
        if tokio::time::timeout(Duration::from_secs(8), &mut task)
            .await
            .is_err()
        {
            task.abort();
        }
        std::mem::take(&mut *self.progress.lock().unwrap())
    }
}

fn spoken(segments: &[Segment]) -> String {
    let texts: Vec<String> = segments.iter().map(|s| s.text.clone()).collect();
    join_streaming_segments(&texts)
}

fn watch_time_limit(app: &AppHandle, state: &Arc<AppState>, id: u64) {
    let (app, state) = (app.clone(), state.clone());
    tauri::async_runtime::spawn(async move {
        let running = |state: &AppState| {
            state.is_recording.load(Ordering::SeqCst)
                && state.dictation.sessions.load(Ordering::SeqCst) == id
        };
        tokio::time::sleep(Duration::from_secs((MAX_MINUTES - 1) * 60)).await;
        if !running(&state) {
            return;
        }
        pill::show(&app, &state, PillStatus::Listening, "Noch 1 Minute");
        tokio::time::sleep(Duration::from_secs(60)).await;
        state.dictation.send(Command::Finish {
            only_session: Some(id),
            reply: None,
        });
    });
}

async fn stop_microphone(state: &AppState, tail: Duration) -> Result<RecordedAudio, String> {
    tokio::time::sleep(tail).await;
    let recorded = state.audio.stop_recording().await;
    end_recording_state(state);
    recorded
}

async fn finish(
    app: &AppHandle,
    state: &Arc<AppState>,
    mut session: Session,
    reply: Reply<Option<DictationEntry>>,
) {
    let live = session.live.take();
    if let Some(live) = &live {
        live.stop.store(true, Ordering::SeqCst);
    }
    let answer = |reply: Reply<Option<DictationEntry>>, value| {
        if let Some(reply) = reply {
            let _ = reply.send(value);
        }
    };
    let audio = match stop_microphone(state, TAIL).await {
        Ok(audio) => audio,
        Err(e) => {
            if let Some(live) = live {
                live.task.abort();
            }
            pill::notice(app, state, PillStatus::Error, e.clone().into());
            return answer(reply, Err(e));
        }
    };
    if audio.duration_ms < MIN_RECORDING_MS + TAIL.as_millis() as u64 {
        if let Some(live) = live {
            live.task.abort();
        }
        pill::settle(app, state);
        return answer(reply, Ok(None));
    }
    play_cue(SoundCue::Stop, session.config.sound_feedback);
    pill::show(app, state, PillStatus::Transcribing, "");

    // Waiting for the live transcript happens in the second worker's time, not here: the next
    // recording must be able to start right away.
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        let progress = match live {
            Some(live) => live.finish().await,
            None => Progress::default(),
        };
        if let Some(tx) = state.dictation.jobs.get() {
            let _ = tx.send(Job {
                session,
                audio,
                progress,
                reply,
            });
        }
    });
}

async fn cancel(app: &AppHandle, state: &Arc<AppState>, mut session: Session) {
    if let Some(live) = session.live.take() {
        live.stop.store(true, Ordering::SeqCst);
        live.task.abort();
    }
    let audio = stop_microphone(state, Duration::ZERO).await;
    match audio {
        Ok(audio) if audio.duration_ms >= KEEP_CANCELLED_MS => {
            keep(state, Job {
                session,
                audio,
                progress: Progress::default(),
                reply: None,
            });
            let message = Message::with("Verworfen", PillAction::Undo);
            pill::notice(app, state, PillStatus::Notice, message);
        }
        _ => pill::settle(app, state),
    }
}

/// Keeps a recording for a while. Sound of a private conversation should not stay in memory for
/// the rest of the day.
fn keep(state: &Arc<AppState>, job: Job) {
    let id = job.session.id;
    *state.dictation.kept.lock().unwrap() = Some(job);
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(600)).await;
        let mut kept = state.dictation.kept.lock().unwrap();
        if kept.as_ref().is_some_and(|j| j.session.id == id) {
            *kept = None;
        }
    });
}

// ---------------------------------------------------------------------------
// Turning a recording into text
// ---------------------------------------------------------------------------

async fn transcribe(session: &Session, audio: &RecordedAudio, progress: &Progress) -> Result<(String, u64), String> {
    let cfg = &session.config;
    let mut texts: Vec<String> = progress.segments.iter().map(|s| s.text.clone()).collect();
    let mut from = progress.committed;
    let short_rest = !texts.is_empty() && audio.seconds_since(from) < SHORT_TAIL_S;
    if let Some(draft) = progress.draft.as_ref().filter(|d| {
        !short_rest && !d.text.trim().is_empty() && audio.is_complete(from, d.end) && d.start == from
    }) {
        texts.push(draft.text.clone());
        return Ok((join_streaming_segments(&texts), 0));
    }
    let mut wavs = audio.wavs_since(from, cfg.whisper_mode)?;
    if !wavs.is_empty() && audio.seconds_since(from) < SHORT_TAIL_S {
        if let Some(last) = progress.segments.last() {
            from = last.start;
            texts.pop();
            wavs = audio.wavs_since(from, cfg.whisper_mode)?;
        }
    }
    let mut ms = 0;
    for wav in wavs {
        let said = join_streaming_segments(&texts);
        let context = if said.is_empty() {
            session.recent.clone()
        } else {
            Some(said)
        };
        let (text, took) = transcribe_wav_with_context(
            wav,
            cfg,
            &session.dictionary,
            session.tone,
            context.as_deref(),
            false,
        )
        .await?;
        ms += took;
        if !text.trim().is_empty() {
            texts.push(text);
        }
    }
    Ok((join_streaming_segments(&texts), ms))
}

/// Shows what the second worker is doing, unless a new recording already uses the bar.
fn show_progress(app: &AppHandle, state: &AppState, status: PillStatus) {
    if !state.is_recording.load(Ordering::SeqCst) {
        pill::show(app, state, status, "");
    }
}

async fn process(
    app: &AppHandle,
    state: &Arc<AppState>,
    job: Job,
) -> Result<Option<DictationEntry>, String> {
    show_progress(app, state, PillStatus::Transcribing);
    let session = &job.session;
    let cfg = &session.config;

    let wants_selection = session.command_mode && !session.sandbox;
    let selection = async {
        if !wants_selection {
            return None;
        }
        tokio::task::spawn_blocking(capture_selected_text)
            .await
            .unwrap_or(None)
    };
    let speech = async {
        state.engine.ensure_stt_started(app, cfg).await?;
        transcribe(session, &job.audio, &job.progress).await
    };
    let (speech, selected) = tokio::join!(speech, selection);
    let (raw_text, stt_ms) = match speech {
        Ok(result) => result,
        Err(e) => {
            keep(state, job);
            let message = Message::with(e.clone(), PillAction::Retry);
            pill::notice(app, state, PillStatus::Error, message);
            return Err(e);
        }
    };
    if raw_text.trim().is_empty() {
        let message = "Nichts verstanden".into();
        pill::notice(app, state, PillStatus::Notice, message);
        return Ok(None);
    }

    let backend = Backend::for_cleanup(cfg);
    let mut llama_running = false;
    let will_ask = cleanup_enabled(cfg) && worth_asking_a_model(&raw_text) && backend.is_some();
    if will_ask || selected.is_some() {
        show_progress(app, state, PillStatus::Cleaning);
        // Normally loaded long ago. If not, the rule-based cleanup is better than a long wait.
        let _ = tokio::time::timeout(
            Duration::from_secs(5),
            state.engine.ensure_llm_started(app, cfg),
        )
        .await;
        llama_running = state.engine.is_llama_running();
    }

    let is_edit = selected.is_some();
    let outcome = match &selected {
        Some(text) => {
            match run_command_transform(text, &raw_text, cfg, &session.dictionary).await {
                Ok(outcome) => outcome,
                Err(e) => {
                    pill::notice(app, state, PillStatus::Error, e.clone().into());
                    return Err(e);
                }
            }
        }
        // Without a selection the command is taken as ordinary dictation.
        None => {
            let text = apply_snippets(&raw_text, &state.store.get_snippets());
            cleanup_transcript(
                &text,
                cfg,
                &session.dictionary,
                llama_running,
                session.tone,
                session.instruction.as_deref(),
                session.app.as_deref(),
                session.recent.as_deref(),
            )
            .await
        }
    };
    let final_text = outcome.text.clone();
    let cleanup_problem = outcome.note.clone();
    let entry = build_entry(
        &job.audio,
        raw_text,
        outcome,
        stt_ms,
        cfg,
        session.sandbox,
        session.app.clone(),
        if is_edit { AppTone::Default } else { session.tone },
        is_edit,
    );
    if let Err(e) = state.store.push_history(entry.clone()) {
        eprintln!("[onda] history: {e}");
    }
    let _ = app.emit("onda://dictation-complete", entry.clone());

    if !session.sandbox && cfg.auto_paste {
        if let Err(e) = paste(state, final_text, cfg.restore_clipboard).await {
            let message = Message::with(e, PillAction::Copy);
            pill::notice(app, state, PillStatus::Error, message);
            return Ok(Some(entry));
        }
    }
    play_cue(SoundCue::Done, cfg.sound_feedback);
    match cleanup_problem {
        Some(problem) => pill::notice(app, state, PillStatus::Notice, problem.into()),
        None if !state.is_recording.load(Ordering::SeqCst) => {
            let seq = pill::show(app, state, PillStatus::Done, "");
            pill::settle_after(app, state, seq, 700);
        }
        None => {}
    }
    Ok(Some(entry))
}

/// Pastes a text. While the user holds the hotkey for the next dictation, Ctrl+V would turn into
/// another shortcut, so it waits for the release.
async fn paste(state: &Arc<AppState>, text: String, restore: bool) -> Result<(), String> {
    while state.is_recording.load(Ordering::SeqCst)
        && !state.hands_free_locked.load(Ordering::SeqCst)
    {
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let to_paste = text.clone();
    let result = tokio::task::spawn_blocking(move || paste_into_active_app(&to_paste, restore))
        .await
        .unwrap_or_else(|_| Err("Einfügen ist fehlgeschlagen.".to_string()));
    *state.dictation.unpasted.lock().unwrap() = result.is_err().then_some(text);
    result
}

async fn paste_last(app: &AppHandle, state: &Arc<AppState>) {
    let Some(text) = state.store.last_dictation() else {
        pill::notice(app, state, PillStatus::Notice, "Noch kein Diktat vorhanden".into());
        return;
    };
    let restore = state.store.get_config().restore_clipboard;
    if let Err(e) = paste(state, text, restore).await {
        pill::notice(app, state, PillStatus::Error, Message::with(e, PillAction::Copy));
    }
}

/// The button in the bar.
pub fn run_action(app: &AppHandle, state: &Arc<AppState>, action: PillAction) -> Result<(), String> {
    match action {
        PillAction::Copy => {
            let text = state.dictation.unpasted.lock().unwrap().clone();
            let text = text.or_else(|| state.store.last_dictation());
            if let Some(text) = text {
                copy_text_to_clipboard(&text)?;
                pill::notice(app, state, PillStatus::Notice, "Kopiert".into());
            }
        }
        PillAction::Retry | PillAction::Undo => {
            let job = state.dictation.kept.lock().unwrap().take();
            match (job, state.dictation.jobs.get()) {
                (Some(mut job), Some(tx)) => {
                    // The settings may be what was wrong: a missing key, or a model that is not
                    // installed.
                    job.session.config = state.store.get_config();
                    let _ = tx.send(job);
                }
                _ => pill::settle(app, state),
            }
        }
    }
    Ok(())
}

fn recent_same_app_context(
    history: &[DictationEntry],
    active_app: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
    max_entries: usize,
) -> Option<String> {
    let normalized = |s: Option<&str>| {
        s.map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
    };
    let target = normalized(active_app);
    let mut matched: Vec<&str> = history
        .iter()
        .filter(|e| !e.is_sandbox && !e.is_command_mode && !e.applied_text.trim().is_empty())
        .filter(|e| normalized(e.active_app.as_deref()) == target)
        .filter(|e| {
            chrono::DateTime::parse_from_rfc3339(&e.created_at).is_ok_and(|ts| {
                let age = now.signed_duration_since(ts.with_timezone(&chrono::Utc));
                (0..=RECENT_CONTEXT_WINDOW_SECS).contains(&age.num_seconds())
            })
        })
        .map(|e| e.applied_text.trim())
        .take(max_entries)
        .collect();
    if matched.is_empty() {
        return None;
    }
    matched.reverse();
    Some(matched.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CleanupLevel, DictationLanguage};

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
            cleanup_provider_label: "Regeln".into(),
            active_app: app.map(|s| s.to_string()),
            applied_tone: AppTone::Technical,
            is_command_mode: false,
            wpm: 120,
            note: None,
            mic_ready_ms: 0,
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
