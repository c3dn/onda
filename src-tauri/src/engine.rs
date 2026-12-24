use crate::children;
use crate::models::{
    asr_family, companion_model_path, download_file_with_progress, find_catalog_entry,
    is_installed, is_llama_asr_model, model_path, AsrFamily,
};
use crate::pipeline::encode_base64;
use crate::types::{
    CleanupProvider, DownloadProgress, EngineStatus, GpuBackend, OndaConfig, SttProvider,
};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Creation flags of a model server. While somebody waits for a dictation, it goes before other
/// programs: with a graphics card it needs the processor only for moments, but when a build or a
/// game keeps every core busy, waiting for those moments takes longer than the recognition.
/// Without a graphics card it would take all cores for itself, so there it queues like the rest.
#[cfg(target_os = "windows")]
fn server_flags(config: &OndaConfig, for_dictation: bool) -> u32 {
    if for_dictation && config.gpu_backend != GpuBackend::Cpu {
        CREATE_NO_WINDOW | children::ABOVE_NORMAL_PRIORITY
    } else {
        CREATE_NO_WINDOW
    }
}

// Debug builds use their own ports, so developing never talks to the installed app's servers.
pub const WHISPER_PORT: u16 = if cfg!(debug_assertions) { 48220 } else { 48120 };
pub const LLAMA_PORT: u16 = if cfg!(debug_assertions) { 48221 } else { 48121 };

/// The llama.cpp release Onda was tested with. Newer ones appear several times a day, so the
/// newest one is only used when this one is gone.
const LLAMA_TESTED_TAG: &str = "b13669";
/// First builds with Cohere Transcribe 2 (llama.cpp pull request 34034, 2026-12-11).
const LLAMA_MIN_BUILD_COHERE: u32 = 13350;

static HEALTH_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static GITHUB_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn health_client() -> &'static reqwest::Client {
    HEALTH_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .pool_max_idle_per_host(4)
            .tcp_nodelay(true)
            .build()
            .expect("Failed to create health reqwest client")
    })
}

fn github_client() -> &'static reqwest::Client {
    GITHUB_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Onda/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(4)
            .tcp_nodelay(true)
            .build()
            .expect("Failed to create GitHub reqwest client")
    })
}

/// Port of the second text model process that summarizes meetings.
const SIDE_PORT: u16 = LLAMA_PORT + 2;

/// A text model for one long job. It ends when this is dropped.
pub struct SideServer {
    child: Child,
    pub port: u16,
}

impl Drop for SideServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct EngineManager {
    data_dir: PathBuf,
    whisper_child: Mutex<Option<Child>>,
    llama_child: Mutex<Option<Child>>,
    active_whisper_model: Mutex<Option<String>>,
    active_llama_model: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
    last_activity: Mutex<Instant>,
    /// Only one start sequence per server at a time, otherwise two of them fight for the same port.
    starting_stt: tokio::sync::Mutex<()>,
    starting_llm: tokio::sync::Mutex<()>,
    /// Build number of the installed llama-server, keyed by path and modification time.
    llama_build: Mutex<Option<(PathBuf, std::time::SystemTime, u32)>>,
    /// Servers an earlier Onda left behind are ended once, before the first new one starts.
    swept: tokio::sync::OnceCell<()>,
}

impl EngineManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            whisper_child: Mutex::new(None),
            llama_child: Mutex::new(None),
            active_whisper_model: Mutex::new(None),
            active_llama_model: Mutex::new(None),
            last_error: Mutex::new(None),
            last_activity: Mutex::new(Instant::now()),
            starting_stt: tokio::sync::Mutex::new(()),
            starting_llm: tokio::sync::Mutex::new(()),
            llama_build: Mutex::new(None),
            swept: tokio::sync::OnceCell::new(),
        }
    }

    async fn sweep_orphans(&self, app: &AppHandle) {
        self.swept
            .get_or_init(|| async {
                let mut dirs = vec![self.engines_dir()];
                dirs.extend(app.path().resource_dir().ok());
                let ended = tokio::task::spawn_blocking(move || children::stop_orphans(&dirs))
                    .await
                    .unwrap_or(0);
                if ended > 0 {
                    eprintln!("[onda-engine] ended {ended} leftover servers");
                }
            })
            .await;
    }

    pub fn touch_activity(&self) {
        *self.last_activity.lock().unwrap() = Instant::now();
    }

    pub fn idle_duration(&self) -> Duration {
        self.last_activity.lock().unwrap().elapsed()
    }

    pub fn is_llama_running(&self) -> bool {
        is_child_alive(&self.llama_child)
    }

    fn engines_dir(&self) -> PathBuf {
        self.data_dir.join("engines")
    }

    pub fn whisper_dir(&self) -> PathBuf {
        self.engines_dir().join("whisper")
    }

    pub fn llama_dir(&self) -> PathBuf {
        self.engines_dir().join("llama")
    }

    pub fn find_whisper_binary(&self, app: &AppHandle) -> Option<PathBuf> {
        let exe_name = if cfg!(target_os = "windows") {
            "whisper-server.exe"
        } else {
            "whisper-server"
        };

        // 1. Hardware-matched engine downloaded into app data dir (preferred over fallback bundles)
        if let Some(found) = find_file_recursive(&self.whisper_dir(), exe_name) {
            return Some(found);
        }

        // 2. Bundled inside installer resources (e.g. macOS Apple Silicon Metal)
        // Note: Tauri v2 `"resources": ["resources/**/*"]` places files under `res_dir/resources/...`
        if let Ok(res_dir) = app.path().resource_dir() {
            if let Some(found) = find_in_resource_dir(&res_dir, "whisper", exe_name) {
                return Some(found);
            }
        }

        // 3. System PATH + macOS Homebrew / standard install directories
        find_in_path(exe_name)
    }

    pub fn find_llama_binary(&self, app: &AppHandle) -> Option<PathBuf> {
        let exe_name = if cfg!(target_os = "windows") {
            "llama-server.exe"
        } else {
            "llama-server"
        };

        // 1. Hardware-matched engine downloaded into app data dir (preferred over fallback bundles)
        if let Some(found) = find_file_recursive(&self.llama_dir(), exe_name) {
            return Some(found);
        }

        // 2. Bundled inside installer resources (e.g. macOS Apple Silicon Metal)
        if let Ok(res_dir) = app.path().resource_dir() {
            if let Some(found) = find_in_resource_dir(&res_dir, "llama", exe_name) {
                return Some(found);
            }
        }

        // 3. System PATH + macOS Homebrew / standard install directories
        find_in_path(exe_name)
    }

    pub fn find_stt_binary(&self, app: &AppHandle, stt_model_id: &str) -> Option<PathBuf> {
        if is_llama_asr_model(stt_model_id) {
            self.find_llama_binary(app)
        } else {
            self.find_whisper_binary(app)
        }
    }

    pub fn status(&self, app: &AppHandle, config: &OndaConfig) -> EngineStatus {
        let whisper_running = is_child_alive(&self.whisper_child);
        let llama_running = is_child_alive(&self.llama_child);

        EngineStatus {
            whisper_installed: self.find_stt_binary(app, &config.selected_stt_model).is_some(),
            whisper_running,
            whisper_model: self.active_whisper_model.lock().unwrap().clone(),
            llama_installed: self.find_llama_binary(app).is_some(),
            llama_running,
            llama_model: self.active_llama_model.lock().unwrap().clone(),
            gpu_backend: config.gpu_backend,
            whisper_port: WHISPER_PORT,
            llama_port: LLAMA_PORT,
            last_error: self.last_error.lock().unwrap().clone(),
        }
    }

    /// Build number of a llama-server binary, or 0 if it does not tell.
    fn llama_build_of(&self, bin: &Path) -> u32 {
        let Ok(modified) = std::fs::metadata(bin).and_then(|m| m.modified()) else {
            return 0;
        };
        if let Some((path, time, build)) = self.llama_build.lock().unwrap().as_ref() {
            if path == bin && *time == modified {
                return *build;
            }
        }
        let mut cmd = Command::new(bin);
        cmd.arg("--version").stdin(Stdio::null());
        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
            configure_macos_dyld_env(&mut cmd, parent);
        }
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let build = cmd
            .output()
            .map(|o| {
                let text = [o.stdout, o.stderr].concat();
                parse_llama_build(&String::from_utf8_lossy(&text))
            })
            .unwrap_or(0);
        *self.llama_build.lock().unwrap() = Some((bin.to_path_buf(), modified, build));
        build
    }

    fn llama_too_old_for(&self, bin: &Path, stt_model_id: &str) -> bool {
        asr_family(stt_model_id) == AsrFamily::Cohere
            && self.llama_build_of(bin) < LLAMA_MIN_BUILD_COHERE
    }

    pub async fn install_needed_engines(
        &self,
        app: &AppHandle,
        backend: GpuBackend,
        cuda_version: Option<&str>,
        need_whisper: bool,
        need_llama: bool,
        for_stt_model: Option<&str>,
    ) -> Result<(), String> {
        // Install Whisper engine if needed and missing
        if need_whisper {
            if self.find_whisper_binary(app).is_none() {
                install_whisper_engine(app, &self.whisper_dir(), &self.llama_dir(), backend)
                    .await?;
            } else {
                // Repair missing CUDA 12.4 runtime DLLs on existing Windows CUDA installs
                #[cfg(target_os = "windows")]
                if backend == GpuBackend::Cuda {
                    if let Some(bin) = find_file_recursive(&self.whisper_dir(), "whisper-server.exe")
                    {
                        if let Some(bin_dir) = bin.parent() {
                            let _ = ensure_windows_cuda12_dlls(app, bin_dir, &self.llama_dir()).await;
                        }
                    }
                }
            }
        }

        if need_llama {
            match self.find_llama_binary(app) {
                None => {
                    install_llama_engine(app, &self.llama_dir(), backend, cuda_version).await?;
                }
                Some(bin) if for_stt_model.is_some_and(|m| self.llama_too_old_for(&bin, m)) => {
                    self.replace_llama_engine(app, backend, cuda_version).await?;
                }
                Some(_) => {}
            }
        }

        Ok(())
    }

    /// Installs a current llama.cpp next to the old one and swaps them once it is complete, so a
    /// failed download leaves the working engine alone.
    async fn replace_llama_engine(
        &self,
        app: &AppHandle,
        backend: GpuBackend,
        cuda_version: Option<&str>,
    ) -> Result<(), String> {
        let _stt = self.starting_stt.lock().await;
        let _llm = self.starting_llm.lock().await;
        let target = self.llama_dir();
        let fresh = self.engines_dir().join("llama-new");
        let old = self.engines_dir().join("llama-old");
        let _ = std::fs::remove_dir_all(&fresh);
        let _ = std::fs::remove_dir_all(&old);
        if let Err(e) = install_llama_engine(app, &fresh, backend, cuda_version).await {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err(e);
        }
        // Windows cannot rename a folder with running programs in it.
        self.stop_all();
        if target.exists() {
            std::fs::rename(&target, &old)
                .map_err(|e| format!("Alte KI-Engine lässt sich nicht ersetzen: {e}"))?;
        }
        if let Err(e) = std::fs::rename(&fresh, &target) {
            let _ = std::fs::rename(&old, &target);
            return Err(format!("Neue KI-Engine lässt sich nicht einrichten: {e}"));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    }

    /// Starts what the settings need and stops what they do not need.
    ///
    /// Fails only when speech recognition is unavailable. A missing text model is recorded in
    /// `last_error`, because the dictation still works without it.
    pub async fn ensure_started(
        &self,
        app: &AppHandle,
        config: &OndaConfig,
    ) -> Result<EngineStatus, String> {
        *self.last_error.lock().unwrap() = None;
        self.touch_activity();

        // Both at once, so a slowly loading text model never holds up speech recognition.
        let (stt, llm) = tokio::join!(
            self.ensure_stt_started(app, config),
            self.ensure_llm_started(app, config)
        );
        if let Err(e) = llm {
            *self.last_error.lock().unwrap() = Some(e);
        }
        if let Err(e) = &stt {
            *self.last_error.lock().unwrap() = Some(e.clone());
        }
        stt?;
        Ok(self.status(app, config))
    }

    /// True once speech recognition can take a request without waiting.
    pub fn is_stt_ready(&self, config: &OndaConfig) -> bool {
        match config.stt_provider {
            SttProvider::Local => {
                is_child_alive(&self.whisper_child)
                    && self.active_whisper_model.lock().unwrap().as_deref()
                        == Some(config.selected_stt_model.as_str())
            }
            SttProvider::Groq => !config.groq_api_key.trim().is_empty(),
            SttProvider::Openrouter => !config.openrouter_api_key.trim().is_empty(),
        }
    }

    pub async fn ensure_stt_started(
        &self,
        app: &AppHandle,
        config: &OndaConfig,
    ) -> Result<(), String> {
        let _guard = self.starting_stt.lock().await;
        self.sweep_orphans(app).await;
        // Local speech recognition only runs when it is used; otherwise the VRAM is freed.
        if config.stt_provider == SttProvider::Local {
            let name = find_catalog_entry(&config.selected_stt_model)
                .map(|e| e.name)
                .unwrap_or(&config.selected_stt_model);
            if !is_installed(&self.data_dir, &config.selected_stt_model) {
                return Err(format!(
                    "Das Sprachmodell „{name}“ ist noch nicht heruntergeladen."
                ));
            }
            if is_llama_asr_model(&config.selected_stt_model) {
                let bin_opt = self.find_llama_binary(app);
                let model_opt = model_path(&self.data_dir, &config.selected_stt_model);
                let mmproj_opt = companion_model_path(&self.data_dir, &config.selected_stt_model);

                if let (Some(m_path), Some(mmproj_path)) = (model_opt, mmproj_opt) {
                    if m_path.is_file() && mmproj_path.is_file() {
                        if let Some(bin) = bin_opt {
                            if self.llama_too_old_for(&bin, &config.selected_stt_model) {
                                return Err(format!(
                                    "Für „{name}“ ist die KI-Engine zu alt. Lade das Modell in den Einstellungen noch einmal herunter, dann wird sie aktualisiert."
                                ));
                            }
                            let needs_restart = !is_child_alive(&self.whisper_child)
                                || self.active_whisper_model.lock().unwrap().as_deref()
                                    != Some(&config.selected_stt_model);

                            if needs_restart {
                                self.stop_whisper();
                                self.spawn_llama_asr(&bin, &m_path, &mmproj_path, config)?;
                                wait_for_server(&self.whisper_child, WHISPER_PORT, Duration::from_secs(60)).await?;
                                warmup_llama_asr(app).await;
                                *self.active_whisper_model.lock().unwrap() =
                                    Some(config.selected_stt_model.clone());
                            }
                        } else {
                            return Err(
                                "Die lokale KI-Engine fehlt. Lade das Sprachmodell noch einmal herunter."
                                    .to_string(),
                            );
                        }
                    }
                }
            } else if let (Some(bin), Some(m_path)) = (
                self.find_whisper_binary(app),
                model_path(&self.data_dir, &config.selected_stt_model),
            ) {
                if m_path.is_file() {
                    let needs_restart = !is_child_alive(&self.whisper_child)
                        || self.active_whisper_model.lock().unwrap().as_deref()
                            != Some(&config.selected_stt_model);

                    if needs_restart {
                        // Ensure CUDA 12.4 runtime DLLs sit alongside whisper-server.exe on Windows
                        #[cfg(target_os = "windows")]
                        if config.gpu_backend == GpuBackend::Cuda && bin.starts_with(self.whisper_dir())
                        {
                            if let Some(bin_dir) = bin.parent() {
                                let _ = ensure_windows_cuda12_dlls(app, bin_dir, &self.llama_dir())
                                    .await;
                            }
                        }

                        self.stop_whisper();
                        self.spawn_whisper(&bin, &m_path, config)?;
                        wait_for_server(&self.whisper_child, WHISPER_PORT, Duration::from_secs(45)).await?;
                        warmup_whisper(app).await;
                        *self.active_whisper_model.lock().unwrap() =
                            Some(config.selected_stt_model.clone());
                    }
                }
            }
        } else {
            self.stop_whisper();
        }
        Ok(())
    }

    pub async fn ensure_llm_started(
        &self,
        app: &AppHandle,
        config: &OndaConfig,
    ) -> Result<(), String> {
        let _guard = self.starting_llm.lock().await;
        self.sweep_orphans(app).await;
        // The local text model only runs while it is used for cleanup.
        if config.cleanup_provider == CleanupProvider::Local && config.enable_ai_cleanup {
            if let (Some(bin), Some(m_path)) = (
                self.find_llama_binary(app),
                model_path(&self.data_dir, &config.selected_llm_model),
            ) {
                if m_path.is_file() {
                    let needs_restart = !is_child_alive(&self.llama_child)
                        || self.active_llama_model.lock().unwrap().as_deref()
                            != Some(&config.selected_llm_model);

                    if needs_restart {
                        self.stop_llama();
                        self.spawn_llama(&bin, &m_path, config)?;
                        wait_for_server(&self.llama_child, LLAMA_PORT, Duration::from_secs(60)).await?;
                        warmup_llama().await;
                        *self.active_llama_model.lock().unwrap() =
                            Some(config.selected_llm_model.clone());
                    }
                }
            }
        } else {
            self.stop_llama();
        }
        Ok(())
    }

    fn spawn_whisper(&self, bin: &Path, model: &Path, config: &OndaConfig) -> Result<(), String> {
        let threads = (std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(8)
            / 2)
        .clamp(4, 8);

        let beam_size = whisper_default_beam_size(config.gpu_backend);

        let mut cmd = Command::new(bin);
        cmd.arg("--model")
            .arg(model)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(WHISPER_PORT.to_string())
            .arg("--threads")
            .arg(threads.to_string())
            .arg("--beam-size")
            .arg(beam_size)
            .arg("--no-timestamps")
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
            configure_macos_dyld_env(&mut cmd, parent);
        }

        ensure_unix_executable(bin);

        if config.gpu_backend == GpuBackend::Cpu {
            cmd.arg("--no-gpu");
        }

        #[cfg(target_os = "windows")]
        cmd.creation_flags(server_flags(config, true));

        let child = cmd
            .spawn()
            .map_err(|e| format!("whisper-server konnte nicht gestartet werden: {}", e))?;
        children::tie_to_app(&child);
        *self.whisper_child.lock().unwrap() = Some(child);
        Ok(())
    }

    fn spawn_llama_asr(
        &self,
        bin: &Path,
        model: &Path,
        mmproj: &Path,
        config: &OndaConfig,
    ) -> Result<(), String> {
        let mut cmd = Command::new(bin);
        let ngl = match config.gpu_backend {
            GpuBackend::Cpu => "0",
            _ => "99",
        };
        cmd.arg("--model")
            .arg(model)
            .arg("--mmproj")
            .arg(mmproj)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(WHISPER_PORT.to_string())
            .arg("-ngl")
            .arg(ngl)
            .arg("-c")
            .arg("4096")
            .arg("-b")
            .arg("1024")
            .arg("-np")
            .arg("1")
            .arg("--jinja")
            .arg("--flash-attn")
            .arg("auto")
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if config.gpu_backend == GpuBackend::Cpu {
            cmd.arg("--no-mmproj-offload");
        }

        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
            configure_macos_dyld_env(&mut cmd, parent);
        }

        ensure_unix_executable(bin);

        #[cfg(target_os = "windows")]
        cmd.creation_flags(server_flags(config, true));

        let child = cmd
            .spawn()
            .map_err(|e| format!("Spracherkennungs-Server konnte nicht gestartet werden: {}", e))?;
        children::tie_to_app(&child);
        *self.whisper_child.lock().unwrap() = Some(child);
        Ok(())
    }

    /// Starts the local text model with room for a long transcript. The one for dictations makes
    /// room for it, because two copies push a game or the speech model out of the video memory.
    /// The next dictation starts it again.
    pub async fn start_side_server(
        &self,
        app: &AppHandle,
        config: &OndaConfig,
    ) -> Result<SideServer, String> {
        let model = model_path(&self.data_dir, &config.selected_llm_model)
            .filter(|p| p.is_file())
            .ok_or_else(|| "Das lokale Textmodell ist noch nicht heruntergeladen.".to_string())?;
        let bin = self
            .find_llama_binary(app)
            .ok_or_else(|| "Die lokale KI-Engine fehlt.".to_string())?;
        self.stop_llama();
        let child = self.spawn_text_server(&bin, &model, config, SIDE_PORT, "16384")?;
        let server = SideServer {
            child,
            port: SIDE_PORT,
        };
        wait_for_health(SIDE_PORT, Duration::from_secs(90)).await?;
        Ok(server)
    }

    fn spawn_llama(&self, bin: &Path, model: &Path, config: &OndaConfig) -> Result<(), String> {
        let child = self.spawn_text_server(bin, model, config, LLAMA_PORT, "4096")?;
        *self.llama_child.lock().unwrap() = Some(child);
        Ok(())
    }

    fn spawn_text_server(
        &self,
        bin: &Path,
        model: &Path,
        config: &OndaConfig,
        port: u16,
        context: &str,
    ) -> Result<Child, String> {
        let mut cmd = Command::new(bin);
        let ngl = match config.gpu_backend {
            GpuBackend::Cpu => "0",
            _ => "99",
        };
        cmd.arg("--model")
            .arg(model)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-ngl")
            .arg(ngl)
            .arg("-c")
            .arg(context)
            .arg("-b")
            .arg("1024")
            .arg("-np")
            .arg("1")
            .arg("--jinja")
            .arg("--flash-attn")
            .arg("auto")
            .arg("--reasoning-budget")
            .arg("0")
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
            configure_macos_dyld_env(&mut cmd, parent);
        }

        ensure_unix_executable(bin);

        #[cfg(target_os = "windows")]
        cmd.creation_flags(server_flags(config, port == LLAMA_PORT));

        let child = cmd
            .spawn()
            .map_err(|e| format!("llama-server konnte nicht gestartet werden: {}", e))?;
        children::tie_to_app(&child);
        Ok(child)
    }

    pub fn stop_whisper(&self) {
        if let Some(mut c) = self.whisper_child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        *self.active_whisper_model.lock().unwrap() = None;
    }

    pub fn stop_llama(&self) {
        if let Some(mut c) = self.llama_child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        *self.active_llama_model.lock().unwrap() = None;
    }

    pub fn stop_all(&self) {
        self.stop_whisper();
        self.stop_llama();
    }
}

impl Drop for EngineManager {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn whisper_default_beam_size(backend: GpuBackend) -> &'static str {
    match backend {
        GpuBackend::Cpu => "2",
        GpuBackend::Cuda | GpuBackend::Metal | GpuBackend::Vulkan => "5",
    }
}

fn is_child_alive(slot: &Mutex<Option<Child>>) -> bool {
    let mut guard = slot.lock().unwrap();
    if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(None) => true,
            _ => {
                *guard = None;
                false
            }
        }
    } else {
        false
    }
}

/// Waits until the server in `slot` answers. Gives up at once when that process has ended:
/// otherwise some other program on the port could pass for it.
async fn wait_for_server(
    slot: &Mutex<Option<Child>>,
    port: u16,
    timeout: Duration,
) -> Result<(), String> {
    tokio::select! {
        ready = wait_for_health(port, timeout) => ready,
        _ = async {
            while is_child_alive(slot) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        } => Err("Der lokale Server hat sich beim Start beendet. Reicht der Grafikspeicher?".to_string()),
    }
}

async fn wait_for_health(port: u16, timeout: Duration) -> Result<(), String> {
    let client = health_client();
    let url = format!("http://127.0.0.1:{}/health", port);
    let started = Instant::now();

    while started.elapsed() < timeout {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                return Ok(());
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    Err(format!(
        "Lokaler Server auf Port {} hat nicht rechtzeitig geantwortet",
        port
    ))
}

#[derive(Deserialize)]
struct GhRelease {
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Reads the number out of "version: 1.2.0-dev (build 13669, commit 1e448e405)" and out of the
/// older "version: 13669 (1e448e405)".
fn parse_llama_build(output: &str) -> u32 {
    let digits = |s: &str| {
        s.trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    };
    if let Some(pos) = output.find("build ") {
        if let Some(n) = digits(&output[pos + 6..]) {
            return n;
        }
    }
    output
        .find("version:")
        .and_then(|pos| digits(&output[pos + 8..]))
        .unwrap_or(0)
}

/// The assets of the llama.cpp release Onda was tested with, or of the newest one.
async fn fetch_llama_assets() -> Result<Vec<GhAsset>, String> {
    let url = format!(
        "https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/{LLAMA_TESTED_TAG}"
    );
    if let Ok(resp) = github_client().get(&url).send().await {
        if resp.status().is_success() {
            if let Ok(release) = resp.json::<GhRelease>().await {
                if !release.assets.is_empty() {
                    return Ok(release.assets);
                }
            }
        }
    }
    fetch_latest_assets("ggml-org/llama.cpp").await
}

async fn fetch_latest_assets(repo: &str) -> Result<Vec<GhAsset>, String> {
    let client = github_client();

    let url = format!("https://api.github.com/repos/{}/releases?per_page=10", repo);
    let releases: Vec<GhRelease> = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("GitHub API Fehler für {}: {}", repo, e))?
        .json()
        .await
        .map_err(|e| format!("GitHub JSON Fehler für {}: {}", repo, e))?;

    for rel in releases {
        if !rel.assets.is_empty() {
            return Ok(rel.assets);
        }
    }

    Err(format!("Keine vorkompilierten Binaries in {} gefunden", repo))
}

#[cfg(target_os = "windows")]
const CUDA_12_RUNTIME_DLLS: &[&str] = &["cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll"];

#[cfg(target_os = "windows")]
async fn ensure_windows_cuda12_dlls(
    app: &AppHandle,
    target_bin_dir: &Path,
    fallback_search_dir: &Path,
) -> Result<(), String> {
    let all_present = CUDA_12_RUNTIME_DLLS
        .iter()
        .all(|dll| target_bin_dir.join(dll).is_file());
    if all_present {
        return Ok(());
    }

    // Fast path: reuse CUDA 12.4 DLLs if already present in llama engine dir
    if fallback_search_dir.is_dir() {
        let mut copied_all = true;
        for dll in CUDA_12_RUNTIME_DLLS {
            let dest = target_bin_dir.join(dll);
            if !dest.is_file() {
                if let Some(existing) = find_file_recursive(fallback_search_dir, dll) {
                    if std::fs::copy(&existing, &dest).is_err() {
                        copied_all = false;
                    }
                } else {
                    copied_all = false;
                }
            }
        }
        if copied_all {
            return Ok(());
        }
    }

    // Download cudart-llama-bin-win-cuda-12.4-x64.zip from ggml-org/llama.cpp releases
    let llama_assets = fetch_llama_assets().await?;
    let rt_asset = find_matching_asset(
        &llama_assets,
        &[
            "cudart-llama-bin-win-cuda-12.4-x64.zip",
            "cudart-llama-bin-win-cuda-12",
        ],
    )
    .ok_or_else(|| "CUDA 12.4 Runtime-DLLs nicht in llama.cpp Releases gefunden".to_string())?;

    let rt_archive = target_bin_dir.join(&rt_asset.name);
    download_file_with_progress(
        app,
        "engine-whisper-cudart",
        "CUDA 12.4 Runtime DLLs (Whisper GPU)",
        &rt_asset.browser_download_url,
        &rt_archive,
    )
    .await?;

    emit_extracting(app, "engine-whisper-cudart", "CUDA-Dateien werden installiert");
    extract_dlls_flat(&rt_archive, target_bin_dir)?;
    let _ = std::fs::remove_file(&rt_archive);
    emit_done(app, "engine-whisper-cudart", "CUDA-Dateien");
    Ok(())
}

async fn install_whisper_engine(
    app: &AppHandle,
    dest_dir: &Path,
    llama_dir: &Path,
    backend: GpuBackend,
) -> Result<(), String> {
    let _ = tokio::fs::create_dir_all(dest_dir).await;

    #[cfg(target_os = "macos")]
    {
        // On macOS, our release DMG bundles whisper-server with Metal natively.
        // If missing (e.g. dev mode or stripped build), check standard Homebrew/system paths
        // and automatically run `brew install whisper-cpp` when Homebrew is available.
        let _ = (llama_dir, backend);
        if find_in_path("whisper-server").is_some() {
            emit_done(app, "engine-whisper", "Whisper");
            return Ok(());
        }

        if let Some(brew_bin) = find_in_path("brew") {
            emit_extracting(app, "engine-whisper", "Whisper wird mit Homebrew installiert");
            let status = tokio::task::spawn_blocking(move || {
                Command::new(brew_bin)
                    .args(["install", "whisper-cpp"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .output()
            })
            .await
            .map_err(|e| format!("Homebrew-Aufruf fehlgeschlagen: {}", e))?
            .map_err(|e| format!("Homebrew konnte nicht gestartet werden: {}", e))?;

            if status.status.success() && find_in_path("whisper-server").is_some() {
                emit_done(app, "engine-whisper", "Whisper");
                return Ok(());
            }

            let stderr = String::from_utf8_lossy(&status.stderr);
            let detail = stderr.lines().last().unwrap_or("").trim();
            return Err(format!(
                "Homebrew konnte whisper-cpp nicht installieren{}. Bitte führe im Terminal `brew install whisper-cpp` aus oder lade die neueste Onda .dmg.",
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", detail)
                }
            ));
        }

        Err(
            "Whisper Engine nicht gefunden. Bitte lade die neueste Onda .dmg (inkl. Metal-Engine) oder installiere Homebrew + `brew install whisper-cpp`."
                .to_string(),
        )
    }

    #[cfg(target_os = "windows")]
    {
        let assets = fetch_latest_assets("ggml-org/whisper.cpp").await?;
        let preferred_patterns: Vec<&str> = match backend {
            GpuBackend::Cuda => vec![
                "whisper-bin-win-cuda-12.4.0-x64.zip",
                "whisper-bin-win-cuda",
                "whisper-bin-x64.zip",
            ],
            _ => vec!["whisper-bin-x64.zip", "whisper-blas-bin-x64.zip"],
        };

        let asset = find_matching_asset(&assets, &preferred_patterns)
            .ok_or_else(|| "Passendes whisper.cpp Windows-Paket nicht gefunden".to_string())?;

        let archive_path = dest_dir.join(&asset.name);
        download_file_with_progress(
            app,
            "engine-whisper",
            "Whisper Engine (STT)",
            &asset.browser_download_url,
            &archive_path,
        )
        .await?;

        emit_extracting(app, "engine-whisper", "Whisper");
        extract_archive(&archive_path, dest_dir)?;
        let _ = std::fs::remove_file(&archive_path);

        // Critical Windows CUDA fix: whisper-bin-win-cuda-12.4.0-x64.zip requires CUDA 12.4 runtime DLLs
        // (cudart64_12.dll, cublas64_12.dll, cublasLt64_12.dll) in the same folder as whisper-server.exe
        if backend == GpuBackend::Cuda && asset.name.to_lowercase().contains("cuda") {
            let bin_dir = find_file_recursive(dest_dir, "whisper-server.exe")
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| dest_dir.to_path_buf());
            ensure_windows_cuda12_dlls(app, &bin_dir, llama_dir).await?;
        }

        emit_done(app, "engine-whisper", "Whisper");
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = (app, llama_dir, backend);
        Err("Automatischer Engine-Download unterstützt aktuell Windows und macOS.".to_string())
    }
}

async fn install_llama_engine(
    app: &AppHandle,
    dest_dir: &Path,
    backend: GpuBackend,
    cuda_version: Option<&str>,
) -> Result<(), String> {
    let _ = tokio::fs::create_dir_all(dest_dir).await;
    let assets = fetch_llama_assets().await?;

    #[cfg(target_os = "macos")]
    {
        let _ = (backend, cuda_version);
        let pattern = if std::env::consts::ARCH == "aarch64" {
            vec!["bin-macos-arm64.tar.gz", "bin-macos-arm64.zip"]
        } else {
            vec!["bin-macos-x64.tar.gz", "bin-macos-x64.zip"]
        };
        let asset = find_matching_asset(&assets, &pattern)
            .ok_or_else(|| "Passendes llama.cpp macOS-Paket nicht gefunden".to_string())?;
        let archive_path = dest_dir.join(&asset.name);
        download_file_with_progress(
            app,
            "engine-llama",
            "Lokale KI-Engine (Metal)",
            &asset.browser_download_url,
            &archive_path,
        )
        .await?;
        emit_extracting(app, "engine-llama", "KI-Engine");
        extract_archive(&archive_path, dest_dir)?;
        let _ = std::fs::remove_file(&archive_path);
        if let Some(bin) = find_file_recursive(dest_dir, "llama-server") {
            ensure_unix_executable(&bin);
        }
        emit_done(app, "engine-llama", "KI-Engine");
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let prefer_cuda_13 = cuda_version
            .and_then(|v| v.split('.').next())
            .and_then(|major| major.parse::<u32>().ok())
            .map(|major| major >= 13)
            .unwrap_or(false);

        let (main_patterns, cudart_patterns): (Vec<&str>, Vec<&str>) = match backend {
            GpuBackend::Cuda => {
                if prefer_cuda_13 {
                    (
                        vec![
                            "bin-win-cuda-13.5-x64.zip",
                            "bin-win-cuda-13",
                            "bin-win-cuda-12.4-x64.zip",
                            "bin-win-vulkan-x64.zip",
                        ],
                        vec![
                            "cudart-llama-bin-win-cuda-13.5-x64.zip",
                            "cudart-llama-bin-win-cuda-13",
                            "cudart-llama-bin-win-cuda-12.4-x64.zip",
                        ],
                    )
                } else {
                    (
                        vec!["bin-win-cuda-12.4-x64.zip", "bin-win-vulkan-x64.zip"],
                        vec!["cudart-llama-bin-win-cuda-12.4-x64.zip"],
                    )
                }
            }
            GpuBackend::Vulkan => (
                vec!["bin-win-vulkan-x64.zip", "bin-win-cpu-x64.zip"],
                vec![],
            ),
            _ => (vec!["bin-win-cpu-x64.zip"], vec![]),
        };

        let main_asset = find_matching_asset(&assets, &main_patterns)
            .ok_or_else(|| "Passendes llama.cpp Windows-Paket nicht gefunden".to_string())?;
        let main_archive = dest_dir.join(&main_asset.name);
        download_file_with_progress(
            app,
            "engine-llama",
            "Lokale KI-Engine (llama.cpp)",
            &main_asset.browser_download_url,
            &main_archive,
        )
        .await?;
        emit_extracting(app, "engine-llama", "KI-Engine");
        extract_archive(&main_archive, dest_dir)?;
        let _ = std::fs::remove_file(&main_archive);

        if !cudart_patterns.is_empty() && main_asset.name.contains("cuda") {
            let matching_rt = if main_asset.name.contains("cuda-13") {
                find_matching_asset(
                    &assets,
                    &[
                        "cudart-llama-bin-win-cuda-13.5-x64.zip",
                        "cudart-llama-bin-win-cuda-13",
                    ],
                )
            } else {
                find_matching_asset(&assets, &cudart_patterns)
            };
            if let Some(rt_asset) = matching_rt {
                let llama_bin_dir = find_file_recursive(dest_dir, "llama-server.exe")
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_else(|| dest_dir.to_path_buf());
                let rt_archive = llama_bin_dir.join(&rt_asset.name);
                download_file_with_progress(
                    app,
                    "engine-cudart",
                    "CUDA Runtime DLLs",
                    &rt_asset.browser_download_url,
                    &rt_archive,
                )
                .await?;
                extract_dlls_flat(&rt_archive, &llama_bin_dir)?;
                let _ = std::fs::remove_file(&rt_archive);
            }
        }

        emit_done(app, "engine-llama", "KI-Engine");
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = (app, backend, cuda_version, assets);
        Err("Automatischer Engine-Download unterstützt aktuell Windows und macOS.".to_string())
    }
}

fn find_matching_asset<'a>(assets: &'a [GhAsset], patterns: &[&str]) -> Option<&'a GhAsset> {
    for pat in patterns {
        let lower_pat = pat.to_lowercase();
        if lower_pat.starts_with("cudart-") {
            if let Some(found) = assets
                .iter()
                .find(|a| a.name.to_lowercase().contains(&lower_pat))
            {
                return Some(found);
            }
        } else if let Some(found) = assets.iter().find(|a| {
            let name = a.name.to_lowercase();
            name.contains(&lower_pat) && !name.starts_with("cudart-")
        }) {
            return Some(found);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn extract_dlls_flat(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let Some(file_name) = enclosed.file_name() else {
            continue;
        };
        let out_path = dest.join(file_name);
        let mut outfile = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut outfile).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn extract_archive(archive: &Path, dest: &Path) -> Result<(), String> {
    let name = archive
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_lowercase();

    if name.ends_with(".zip") {
        let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let out_path = dest.join(enclosed);
            if entry.is_dir() {
                std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            } else {
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut outfile = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut outfile).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
        let gz = flate2::read::GzDecoder::new(file);
        let mut tar = tar::Archive::new(gz);
        tar.unpack(dest).map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err(format!("Unbekanntes Archivformat: {}", name))
    }
}

fn find_file_recursive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if path.file_name().and_then(|n| n.to_str()) == Some(target_name) {
                return Some(path);
            }
        } else if path.is_dir() {
            if let Some(found) = find_file_recursive(&path, target_name) {
                return Some(found);
            }
        }
    }
    None
}

fn find_in_resource_dir(res_dir: &Path, subdir: &str, exe_name: &str) -> Option<PathBuf> {
    for candidate in [
        res_dir.join("resources").join("binaries").join(subdir).join(exe_name),
        res_dir.join("resources").join("binaries").join(exe_name),
        res_dir.join("binaries").join(subdir).join(exe_name),
        res_dir.join("binaries").join(exe_name),
        res_dir.join("resources").join(exe_name),
        res_dir.join(exe_name),
    ] {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    find_file_recursive(res_dir, exe_name)
}

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(paths) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&paths));
    }

    // macOS GUI `.app` bundles launched via Finder/Dock inherit a minimal PATH
    // without Homebrew or user-local directories, so check them explicitly.
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/opt/homebrew/opt/whisper-cpp/bin"));
        dirs.push(PathBuf::from("/opt/homebrew/opt/llama.cpp/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/local/opt/whisper-cpp/bin"));
        dirs.push(PathBuf::from("/usr/local/opt/llama.cpp/bin"));
        dirs.push(PathBuf::from("/opt/local/bin"));
        if let Some(home) = std::env::var_os("HOME") {
            let home_path = PathBuf::from(home);
            dirs.push(home_path.join(".local").join("bin"));
            dirs.push(home_path.join(".nix-profile").join("bin"));
        }
    }

    find_in_dirs(&dirs, exe_name)
}

fn find_in_dirs(dirs: &[PathBuf], exe_name: &str) -> Option<PathBuf> {
    for dir in dirs {
        let full = dir.join(exe_name);
        if full.is_file() {
            return Some(full);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn configure_macos_dyld_env(cmd: &mut Command, bin_dir: &Path) {
    let dir_str = bin_dir.to_string_lossy();
    for var in ["DYLD_LIBRARY_PATH", "DYLD_FALLBACK_LIBRARY_PATH"] {
        let combined = match std::env::var(var) {
            Ok(existing) if !existing.is_empty() => format!("{}:{}", dir_str, existing),
            _ => dir_str.to_string(),
        };
        cmd.env(var, combined);
    }
}

#[cfg(not(target_os = "macos"))]
fn configure_macos_dyld_env(_cmd: &mut Command, _bin_dir: &Path) {}

#[cfg(unix)]
fn ensure_unix_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.mode() & 0o111 == 0 {
            perms.set_mode(perms.mode() | 0o755);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

#[cfg(not(unix))]
fn ensure_unix_executable(_path: &Path) {}

fn emit_extracting(app: &AppHandle, id: &str, label: &str) {
    let _ = app.emit(
        "onda://download-progress",
        DownloadProgress {
            id: id.to_string(),
            label: label.to_string(),
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_mb_s: 0.0,
            percent: 99.0,
            status: "extracting".to_string(),
            error: None,
        },
    );
}

fn emit_done(app: &AppHandle, id: &str, label: &str) {
    let _ = app.emit(
        "onda://download-progress",
        DownloadProgress {
            id: id.to_string(),
            label: label.to_string(),
            downloaded_bytes: 1,
            total_bytes: 1,
            speed_mb_s: 0.0,
            percent: 100.0,
            status: "done".to_string(),
            error: None,
        },
    );
}

fn silent_warmup_wav() -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::<u8>::new());
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    if let Ok(mut writer) = hound::WavWriter::new(&mut cursor, spec) {
        for _ in 0..6400 {
            let _ = writer.write_sample(0i16);
        }
        let _ = writer.finalize();
    }
    cursor.into_inner()
}

/// Runs a tiny 0.4s silent inference immediately after starting `whisper-server`
/// so one-time GPU shader/PTX JIT compilation (e.g. NVIDIA Blackwell sm_120 or Apple Metal)
/// finishes during setup instead of slowing down the user's very first dictation.
async fn warmup_whisper(app: &AppHandle) {
    emit_extracting(app, "engine-warmup", "Grafikkarte wird vorbereitet");

    let wav_bytes = silent_warmup_wav();
    if wav_bytes.is_empty() {
        return;
    }

    if let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
    {
        if let Ok(part) = reqwest::multipart::Part::bytes(wav_bytes)
            .file_name("warmup.wav")
            .mime_str("audio/wav")
        {
            let form = reqwest::multipart::Form::new()
                .part("file", part)
                .text("response_format", "json")
                .text("temperature", "0.0")
                .text("language", "en");

            let _ = client
                .post(format!("http://127.0.0.1:{}/inference", WHISPER_PORT))
                .multipart(form)
                .send()
                .await;
        }
    }

    emit_done(app, "engine-warmup", "Grafikkarte");
}

/// Warms up `llama-server` running a multimodal ASR model (e.g. Qwen3-ASR) on `WHISPER_PORT`.
async fn warmup_llama_asr(app: &AppHandle) {
    emit_extracting(app, "engine-warmup", "Grafikkarte wird vorbereitet");

    let wav_bytes = silent_warmup_wav();
    if wav_bytes.is_empty() {
        return;
    }

    let b64 = encode_base64(&wav_bytes);
    let payload = serde_json::json!({
        "model": "local-asr",
        "temperature": 0.0,
        "max_tokens": 4,
        "messages": [
            { "role": "system", "content": "" },
            {
                "role": "user",
                "content": [
                    {
                        "type": "input_audio",
                        "input_audio": {
                            "data": b64,
                            "format": "wav"
                        }
                    }
                ]
            }
        ]
    });

    if let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
    {
        let _ = client
            .post(format!(
                "http://127.0.0.1:{}/v1/chat/completions",
                WHISPER_PORT
            ))
            .json(&payload)
            .send()
            .await;
    }

    emit_done(app, "engine-warmup", "Grafikkarte");
}

async fn warmup_llama() {
    let payload = serde_json::json!({
        "model": "local-cleanup",
        "temperature": 0.0,
        "max_tokens": 1,
        "chat_template_kwargs": { "enable_thinking": false },
        "messages": [{ "role": "user", "content": "ok" }]
    });
    if let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
    {
        let _ = client
            .post(format!("http://127.0.0.1:{}/v1/chat/completions", LLAMA_PORT))
            .json(&payload)
            .send()
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_bundled_binary_under_tauri_v2_nested_resources_dir() {
        let base = std::env::temp_dir().join(format!(
            "onda-engine-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let nested = base
            .join("resources")
            .join("binaries")
            .join("whisper");
        std::fs::create_dir_all(&nested).unwrap();
        let bin = nested.join("whisper-server");
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();

        let found = find_in_resource_dir(&base, "whisper", "whisper-server");
        assert_eq!(found.as_deref(), Some(bin.as_path()));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn finds_binary_in_extra_dirs_when_first_dir_is_empty() {
        let base = std::env::temp_dir().join(format!(
            "onda-dirs-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let empty_dir = base.join("usr-bin");
        let brew_dir = base.join("opt-homebrew-bin");
        std::fs::create_dir_all(&empty_dir).unwrap();
        std::fs::create_dir_all(&brew_dir).unwrap();
        let bin = brew_dir.join("whisper-server");
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();

        let found = find_in_dirs(&[empty_dir, brew_dir], "whisper-server");
        assert_eq!(found.as_deref(), Some(bin.as_path()));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn llama_build_number_is_read_from_both_version_formats() {
        let new = "version: 1.2.0-dev (build 13669, commit 1e448e405)\nbuilt with Clang";
        assert_eq!(parse_llama_build(new), 13669);
        assert_eq!(parse_llama_build("version: 7213 (abc)\nbuilt with MSVC"), 7213);
        assert_eq!(parse_llama_build("unknown option"), 0);
    }

    #[test]
    fn whisper_beam_size_scales_with_gpu_backend() {
        assert_eq!(whisper_default_beam_size(GpuBackend::Cuda), "5");
        assert_eq!(whisper_default_beam_size(GpuBackend::Metal), "5");
        assert_eq!(whisper_default_beam_size(GpuBackend::Vulkan), "5");
        assert_eq!(whisper_default_beam_size(GpuBackend::Cpu), "2");
    }
}
