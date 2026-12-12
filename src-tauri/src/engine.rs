use crate::models::{download_file_with_progress, model_path};
use crate::types::{DownloadProgress, EngineStatus, GpuBackend, OndaConfig};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub const WHISPER_PORT: u16 = 48120;
pub const LLAMA_PORT: u16 = 48121;

pub struct EngineManager {
    data_dir: PathBuf,
    whisper_child: Mutex<Option<Child>>,
    llama_child: Mutex<Option<Child>>,
    active_whisper_model: Mutex<Option<String>>,
    active_llama_model: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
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
        }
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

        // 1. Bundled inside installer resources
        if let Ok(res_dir) = app.path().resource_dir() {
            for candidate in [
                res_dir.join("binaries").join("whisper").join(exe_name),
                res_dir.join("binaries").join(exe_name),
                res_dir.join(exe_name),
            ] {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        // 2. Downloaded into app data dir
        if let Some(found) = find_file_recursive(&self.whisper_dir(), exe_name) {
            return Some(found);
        }

        // 3. System PATH (e.g. Homebrew whisper-cpp on macOS)
        find_in_path(exe_name)
    }

    pub fn find_llama_binary(&self, app: &AppHandle) -> Option<PathBuf> {
        let exe_name = if cfg!(target_os = "windows") {
            "llama-server.exe"
        } else {
            "llama-server"
        };

        // 1. Bundled inside installer resources
        if let Ok(res_dir) = app.path().resource_dir() {
            for candidate in [
                res_dir.join("binaries").join("llama").join(exe_name),
                res_dir.join("binaries").join(exe_name),
                res_dir.join(exe_name),
            ] {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        // 2. Downloaded into app data dir
        if let Some(found) = find_file_recursive(&self.llama_dir(), exe_name) {
            return Some(found);
        }

        // 3. System PATH
        find_in_path(exe_name)
    }

    pub fn status(&self, app: &AppHandle, config: &OndaConfig) -> EngineStatus {
        let whisper_running = is_child_alive(&self.whisper_child);
        let llama_running = is_child_alive(&self.llama_child);

        EngineStatus {
            whisper_installed: self.find_whisper_binary(app).is_some(),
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

    pub async fn install_engines(
        &self,
        app: &AppHandle,
        backend: GpuBackend,
        cuda_version: Option<&str>,
    ) -> Result<(), String> {
        // Install Whisper engine if missing
        if self.find_whisper_binary(app).is_none() {
            install_whisper_engine(app, &self.whisper_dir(), backend).await?;
        }

        // Install Llama engine if missing
        if self.find_llama_binary(app).is_none() {
            install_llama_engine(app, &self.llama_dir(), backend, cuda_version).await?;
        }

        Ok(())
    }

    pub async fn ensure_started(
        &self,
        app: &AppHandle,
        config: &OndaConfig,
    ) -> Result<EngineStatus, String> {
        *self.last_error.lock().unwrap() = None;

        // 1. Start Whisper server if binary + model exist
        if let (Some(bin), Some(m_path)) = (
            self.find_whisper_binary(app),
            model_path(&self.data_dir, &config.selected_stt_model),
        ) {
            if m_path.is_file() {
                let needs_restart = !is_child_alive(&self.whisper_child)
                    || self.active_whisper_model.lock().unwrap().as_deref()
                        != Some(&config.selected_stt_model);

                if needs_restart {
                    self.stop_whisper();
                    self.spawn_whisper(&bin, &m_path, config)?;
                    wait_for_health(WHISPER_PORT, Duration::from_secs(20)).await?;
                    *self.active_whisper_model.lock().unwrap() =
                        Some(config.selected_stt_model.clone());
                }
            }
        }

        // 2. Start Llama server if AI cleanup is enabled and binary + model exist
        if config.enable_ai_cleanup {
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
                        wait_for_health(LLAMA_PORT, Duration::from_secs(30)).await?;
                        *self.active_llama_model.lock().unwrap() =
                            Some(config.selected_llm_model.clone());
                    }
                }
            }
        } else {
            self.stop_llama();
        }

        Ok(self.status(app, config))
    }

    fn spawn_whisper(&self, bin: &Path, model: &Path, config: &OndaConfig) -> Result<(), String> {
        let mut cmd = Command::new(bin);
        cmd.arg("--model")
            .arg(model)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(WHISPER_PORT.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
        }

        if config.gpu_backend == GpuBackend::Cpu {
            cmd.arg("--no-gpu");
        }

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| format!("whisper-server konnte nicht gestartet werden: {}", e))?;
        *self.whisper_child.lock().unwrap() = Some(child);
        Ok(())
    }

    fn spawn_llama(&self, bin: &Path, model: &Path, config: &OndaConfig) -> Result<(), String> {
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
            .arg(LLAMA_PORT.to_string())
            .arg("-ngl")
            .arg(ngl)
            .arg("-c")
            .arg("4096")
            .arg("--reasoning-budget")
            .arg("0")
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
        }

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| format!("llama-server konnte nicht gestartet werden: {}", e))?;
        *self.llama_child.lock().unwrap() = Some(child);
        Ok(())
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

async fn wait_for_health(port: u16, timeout: Duration) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("http://127.0.0.1:{}/health", port);
    let started = std::time::Instant::now();

    while started.elapsed() < timeout {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                return Ok(());
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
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

async fn fetch_latest_assets(repo: &str) -> Result<Vec<GhAsset>, String> {
    let client = reqwest::Client::builder()
        .user_agent("Onda/0.1.0")
        .build()
        .map_err(|e| e.to_string())?;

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

async fn install_whisper_engine(
    app: &AppHandle,
    dest_dir: &Path,
    backend: GpuBackend,
) -> Result<(), String> {
    let _ = tokio::fs::create_dir_all(dest_dir).await;

    #[cfg(target_os = "macos")]
    {
        // On macOS, our release DMG bundles whisper-server with Metal natively.
        // In dev/source mode, guide the user or check brew whisper-cpp.
        let _ = (app, backend);
        if find_in_path("whisper-server").is_some() {
            return Ok(());
        }
        return Err(
            "macOS Dev-Modus: Bitte installiere die Onda .dmg (inkl. Metal-Engine) oder führe `brew install whisper-cpp` aus."
                .to_string(),
        );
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

        emit_extracting(app, "engine-whisper", "Entpacke Whisper Engine…");
        extract_archive(&archive_path, dest_dir)?;
        let _ = std::fs::remove_file(&archive_path);
        emit_done(app, "engine-whisper", "Whisper Engine bereit");
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = (app, backend);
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
    let assets = fetch_latest_assets("ggml-org/llama.cpp").await?;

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
            "Qwen3 Cleanup Engine (Metal)",
            &asset.browser_download_url,
            &archive_path,
        )
        .await?;
        emit_extracting(app, "engine-llama", "Entpacke Cleanup Engine…");
        extract_archive(&archive_path, dest_dir)?;
        let _ = std::fs::remove_file(&archive_path);
        emit_done(app, "engine-llama", "Cleanup Engine bereit");
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let prefer_cuda_13 = cuda_version
            .map(|v| v.starts_with("13."))
            .unwrap_or(false);

        let (main_patterns, cudart_patterns): (Vec<&str>, Vec<&str>) = match backend {
            GpuBackend::Cuda => {
                if prefer_cuda_13 {
                    (
                        vec![
                            "bin-win-cuda-13.5-x64.zip",
                            "bin-win-cuda-12.4-x64.zip",
                            "bin-win-vulkan-x64.zip",
                        ],
                        vec!["cudart-llama-bin-win-cuda-13.5-x64.zip", "cudart-llama-bin-win-cuda-12.4-x64.zip"],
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
            "Qwen3 Cleanup Engine",
            &main_asset.browser_download_url,
            &main_archive,
        )
        .await?;
        emit_extracting(app, "engine-llama", "Entpacke Cleanup Engine…");
        extract_archive(&main_archive, dest_dir)?;
        let _ = std::fs::remove_file(&main_archive);

        if !cudart_patterns.is_empty() && main_asset.name.contains("cuda") {
            let matching_rt = if main_asset.name.contains("13.5") {
                find_matching_asset(&assets, &["cudart-llama-bin-win-cuda-13.5-x64.zip"])
            } else {
                find_matching_asset(&assets, &cudart_patterns)
            };
            if let Some(rt_asset) = matching_rt {
                let rt_archive = dest_dir.join(&rt_asset.name);
                download_file_with_progress(
                    app,
                    "engine-cudart",
                    "CUDA Runtime DLLs",
                    &rt_asset.browser_download_url,
                    &rt_archive,
                )
                .await?;
                extract_archive(&rt_archive, dest_dir)?;
                let _ = std::fs::remove_file(&rt_archive);
            }
        }

        emit_done(app, "engine-llama", "Cleanup Engine bereit");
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
        if let Some(found) = assets
            .iter()
            .find(|a| a.name.to_lowercase().contains(&pat.to_lowercase()) && !a.name.starts_with("cudart-"))
        {
            return Some(found);
        }
        if pat.starts_with("cudart-") {
            if let Some(found) = assets
                .iter()
                .find(|a| a.name.to_lowercase().contains(&pat.to_lowercase()))
            {
                return Some(found);
            }
        }
    }
    None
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

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let full = dir.join(exe_name);
        if full.is_file() {
            return Some(full);
        }
    }
    None
}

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
