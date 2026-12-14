use crate::types::{DownloadProgress, ModelKind, ModelRuntime, ModelSpec, OndaConfig};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

const MIN_VALID_MODEL_BYTES: u64 = 1_000_000;

pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ModelKind,
    pub runtime: ModelRuntime,
    pub tagline: &'static str,
    pub description: &'static str,
    pub size_mb: u64,
    pub min_vram_gb: f64,
    pub filename: &'static str,
    pub download_url: &'static str,
    pub companion_filename: Option<&'static str>,
    pub companion_download_url: Option<&'static str>,
}

pub const MODEL_CATALOG: &[CatalogEntry] = &[
    // ============================================================
    // Speech-to-Text (STT) — ordered from Flagship to Ultra-Light
    // ============================================================
    CatalogEntry {
        id: "qwen3-asr-1.7b-q8_0",
        name: "Qwen3-ASR 1.7B (Q8 · Next-Gen Denglisch)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::LlamaAsr,
        tagline: "Next-Gen · RTX & Apple Silicon",
        description: "LLM-gestützte Spracherkennung (Audio-Encoder + Qwen3 1.7B). Versteht Kontext, Denglisch und moderne Fachbegriffe spürbar besser als klassisches Whisper — nativ auf CUDA 13 & Metal.",
        size_mb: 2404,
        min_vram_gb: 4.5,
        filename: "Qwen3-ASR-1.7B-Q8_0.gguf",
        download_url: "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/main/Qwen3-ASR-1.7B-Q8_0.gguf",
        companion_filename: Some("mmproj-Qwen3-ASR-1.7B-Q8_0.gguf"),
        companion_download_url: Some("https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/main/mmproj-Qwen3-ASR-1.7B-Q8_0.gguf"),
    },
    CatalogEntry {
        id: "qwen3-asr-1.7b-bf16",
        name: "Qwen3-ASR 1.7B (BF16 · Unquantisiert)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::LlamaAsr,
        tagline: "Flaggschiff · 0 % Quantisierung",
        description: "Unquantisierte BF16-Originalgewichte von Qwen3-ASR 1.7B für maximale Erkennungsgenauigkeit ohne Qualitätsverlust. Gebaut für RTX 5080/4090/5090 und Macs ab 24 GB.",
        size_mb: 4493,
        min_vram_gb: 6.5,
        filename: "Qwen3-ASR-1.7B-BF16.gguf",
        download_url: "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/main/Qwen3-ASR-1.7B-BF16.gguf",
        companion_filename: Some("mmproj-Qwen3-ASR-1.7B-BF16.gguf"),
        companion_download_url: Some("https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/main/mmproj-Qwen3-ASR-1.7B-BF16.gguf"),
    },
    CatalogEntry {
        id: "whisper-large-v3-fp16",
        name: "Whisper Large v3 Full (FP16 · Unquantisiert)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "32-Layer · Volle 16-Bit-Präzision",
        description: "Volles 32-Layer Whisper Large v3 komplett unquantisiert in FP16. Maximale Präzision bei Denglisch, Dialekten, Fachbegriffen und 99 Sprachen auf starken GPUs (RTX 5080/4080/4090).",
        size_mb: 2952,
        min_vram_gb: 5.0,
        filename: "ggml-large-v3.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "whisper-large-v3-turbo-fp16",
        name: "Whisper Large v3 Turbo (FP16 · Studio)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "Ultra-Schnell · Verlustfrei",
        description: "Unquantisiertes FP16 Whisper Large v3 Turbo — blitzschnelle Transkription auf RTX Tensor Cores & Apple Metal ohne Quantisierungsverluste.",
        size_mb: 1549,
        min_vram_gb: 4.0,
        filename: "ggml-large-v3-turbo.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "whisper-large-v3-turbo-german-fp16",
        name: "Whisper Large v3 Turbo Deutsch (FP16 · primeLine)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "Spezialist · Reines Deutsch",
        description: "Auf Deutsch feinjustiertes FP16-Modell (primeLine, deutlich geringere Fehlerrate bei Hochdeutsch & Zeichensetzung). Ideal für rein deutsche Texte; für starkes Denglisch lieber Qwen3-ASR oder Large v3 Full wählen.",
        size_mb: 1549,
        min_vram_gb: 4.0,
        filename: "ggml-large-v3-turbo-german.bin",
        download_url: "https://huggingface.co/cstr/whisper-large-v3-turbo-german-ggml/resolve/main/ggml-model.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "whisper-large-v3-q5_0",
        name: "Whisper Large v3 Full (Q5 · Denglisch Pro)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "32-Layer · Kompakt",
        description: "Volles 32-Layer Whisper Large v3 in 5-Bit-Quantisierung für hohe Präzision bei Deutsch/Englisch-Mischsätzen und moderatem VRAM-Bedarf.",
        size_mb: 1031,
        min_vram_gb: 3.5,
        filename: "ggml-large-v3-q5_0.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-q5_0.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "whisper-large-v3-turbo-q8_0",
        name: "Whisper Large v3 Turbo (Q8 Studio)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "8-Bit · DE & EN",
        description: "Nahezu verlustfreie 8-Bit-Quantisierung für 8-GB-GPUs und Macs mit 16 GB RAM. Hohe Geschwindigkeit und solide Fachbegriffe.",
        size_mb: 834,
        min_vram_gb: 3.0,
        filename: "ggml-large-v3-turbo-q8_0.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q8_0.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "whisper-large-v3-turbo-q5_0",
        name: "Whisper Large v3 Turbo (Q5)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "Sparsam · DE & EN",
        description: "Gute Balance aus Geschwindigkeit, geringem VRAM-Verbrauch und Genauigkeit für Laptops, kleinere GPUs oder paralleles Gaming.",
        size_mb: 547,
        min_vram_gb: 2.0,
        filename: "ggml-large-v3-turbo-q5_0.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "whisper-small-q5_1",
        name: "Whisper Small (Q5 Ultra-Light)",
        kind: ModelKind::Stt,
        runtime: ModelRuntime::Whisper,
        tagline: "Extrem kompakt",
        description: "Sehr kleines Modell für ältere Laptops oder reine CPU-Nutzung mit minimalem RAM-Verbrauch.",
        size_mb: 181,
        min_vram_gb: 1.0,
        filename: "ggml-small-q5_1.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
        companion_filename: None,
        companion_download_url: None,
    },
    // ============================================================
    // Local Cleanup & Command Mode LLMs — ordered from Flagship to Ultra-Light
    // ============================================================
    CatalogEntry {
        id: "gemma-4-26b-a4b-it-ud-q4_k_xl",
        name: "Gemma 4 26B-A4B MoE (UD-Q4_K_XL · Workstation)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "26B Intelligenz · 4B Speed",
        description: "Mixture-of-Experts-Flaggschiff mit 26B Parametern, von denen nur 4B pro Token aktiv sind — rasend schnell und sprachlich auf Top-Niveau. Für RTX 4090/5090 (24–32 GB) und Macs ab 32 GB.",
        size_mb: 16223,
        min_vram_gb: 20.0,
        filename: "gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf",
        download_url: "https://huggingface.co/unsloth/gemma-4-26B-A4B-it-GGUF/resolve/main/gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "gemma-4-12b-it-q6_k",
        name: "Gemma 4 12B Ultra (Q6_K · 16-GB-GPU)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "Max. Präzision · 6-Bit",
        description: "Nahezu verlustfreie 6-Bit-Version von Gemma 4 12B. Exzellentes natürliches Deutsch, Denglisch und Command-Mode-Editing — passt auf einer RTX 5080 (16 GB) parallel zum STT-Modell ins VRAM.",
        size_mb: 9333,
        min_vram_gb: 13.0,
        filename: "gemma-4-12b-it-Q6_K.gguf",
        download_url: "https://huggingface.co/unsloth/gemma-4-12b-it-GGUF/resolve/main/gemma-4-12b-it-Q6_K.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "qwen3-14b-q4_k_m",
        name: "Qwen3 14B Pro (Q4_K_M · Tech & Denglisch)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "14B Dense · Fachbegriffe & Code",
        description: "Großes 14B-Modell mit hoher Regel- und Fachbegriffstreue für komplexe technische Diktate, Code-Bezeichner und präzise Command-Mode-Umformulierungen auf 16-GB-GPUs (RTX 5080).",
        size_mb: 8585,
        min_vram_gb: 12.0,
        filename: "Qwen3-14B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3-14B-GGUF/resolve/main/Qwen3-14B-Q4_K_M.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "gemma-4-12b-it-q4_k_m",
        name: "Gemma 4 12B Studio (Q4_K_M)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "Sweetspot 16 GB · Natürliches Deutsch",
        description: "Sehr flüssiger, natürlicher Schreibstil für Deutsch & Denglisch mit starkem Kontextverständnis und schnellen Antwortzeiten. Perfekter Allrounder für RTX 5080/4080 (16 GB) und Macs ab 24 GB.",
        size_mb: 6792,
        min_vram_gb: 10.0,
        filename: "gemma-4-12b-it-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/gemma-4-12b-it-GGUF/resolve/main/gemma-4-12b-it-Q4_K_M.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "qwen3.5-9b-q6_k",
        name: "Qwen3.5 9B High-Precision (Q6_K)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "6-Bit · Strikte Grammatik",
        description: "Qwen3.5 9B in hoher 6-Bit-Präzision. Sehr zuverlässig bei deutscher Zeichensetzung, Komposita, Denglisch-Orthografie und Command Mode mit viel VRAM-Reserve auf 16-GB-GPUs.",
        size_mb: 7113,
        min_vram_gb: 10.0,
        filename: "Qwen3.5-9B-Q6_K.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q6_K.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "qwen3.5-9b-q4_k_m",
        name: "Qwen3.5 9B Studio (Q4_K_M)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "Schnell & Stark · 12–16 GB",
        description: "Neueste Qwen3.5-Architektur mit starkem Sprach- und Denglisch-Verständnis bei extrem niedriger Latenz. Ideal für RTX 4070 Ti/5070/5080 und 16–24-GB-Macs.",
        size_mb: 5417,
        min_vram_gb: 8.0,
        filename: "Qwen3.5-9B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "qwen3.5-4b-q4_k_m",
        name: "Qwen3.5 4B Cleanup (Q4_K_M)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "Kompakt · Next-Gen 4B",
        description: "Nachfolger von Qwen3 4B mit besserer deutscher Grammatik, Interpunktion und Selbstkorrekturen bei kompaktem Speicherbedarf (8-GB-GPUs & 16-GB-Macs).",
        size_mb: 2614,
        min_vram_gb: 4.5,
        filename: "Qwen3.5-4B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "qwen3-4b-q4_k_m",
        name: "Qwen3 4B Cleanup (Q4_K_M)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "Bewährt · Kompakt",
        description: "Versteht deutsche Grammatik, Komposita und Selbstkorrekturen zuverlässig. Sub-Sekunden-Cleanup auf RTX & Apple Silicon.",
        size_mb: 2381,
        min_vram_gb: 4.0,
        filename: "Qwen3-4B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3-4B-GGUF/resolve/main/Qwen3-4B-Q4_K_M.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
    CatalogEntry {
        id: "qwen3-1.7b-q4_k_m",
        name: "Qwen3 1.7B Cleanup (Q4_K_M)",
        kind: ModelKind::Llm,
        runtime: ModelRuntime::Llama,
        tagline: "Ultra-Schnell · Leicht",
        description: "Extrem flottes Cleanup-Modell für 8-GB-Macs oder wenn kaum VRAM belegt werden soll (z. B. parallel beim Gaming).",
        size_mb: 1056,
        min_vram_gb: 2.0,
        filename: "Qwen3-1.7B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf",
        companion_filename: None,
        companion_download_url: None,
    },
];

pub fn models_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("models")
}

pub fn find_catalog_entry(id: &str) -> Option<&'static CatalogEntry> {
    MODEL_CATALOG.iter().find(|m| m.id == id)
}

pub fn model_path(app_data_dir: &Path, id: &str) -> Option<PathBuf> {
    let entry = find_catalog_entry(id)?;
    Some(models_dir(app_data_dir).join(entry.filename))
}

pub fn companion_model_path(app_data_dir: &Path, id: &str) -> Option<PathBuf> {
    let entry = find_catalog_entry(id)?;
    entry
        .companion_filename
        .map(|f| models_dir(app_data_dir).join(f))
}

pub fn model_runtime(id: &str) -> Option<ModelRuntime> {
    find_catalog_entry(id).map(|e| e.runtime)
}

pub fn is_llama_asr_model(id: &str) -> bool {
    model_runtime(id) == Some(ModelRuntime::LlamaAsr)
}

fn file_bytes_if_valid(path: &Path) -> (bool, u64) {
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    (bytes > MIN_VALID_MODEL_BYTES, bytes)
}

pub fn list_models(app_data_dir: &Path, config: &OndaConfig) -> Vec<ModelSpec> {
    let dir = models_dir(app_data_dir);
    MODEL_CATALOG
        .iter()
        .map(|entry| {
            let (main_ok, main_bytes) = file_bytes_if_valid(&dir.join(entry.filename));
            let (comp_ok, comp_bytes) = match entry.companion_filename {
                Some(cf) => file_bytes_if_valid(&dir.join(cf)),
                None => (true, 0),
            };
            let is_installed = main_ok && comp_ok;
            let installed_bytes = main_bytes.saturating_add(comp_bytes);
            let is_active = match entry.kind {
                ModelKind::Stt => config.selected_stt_model == entry.id,
                ModelKind::Llm => config.selected_llm_model == entry.id,
            };
            ModelSpec {
                id: entry.id.to_string(),
                name: entry.name.to_string(),
                kind: entry.kind,
                runtime: entry.runtime,
                tagline: entry.tagline.to_string(),
                description: entry.description.to_string(),
                size_mb: entry.size_mb,
                min_vram_gb: entry.min_vram_gb,
                filename: entry.filename.to_string(),
                download_url: entry.download_url.to_string(),
                is_installed,
                is_active,
                installed_bytes,
            }
        })
        .collect()
}

pub async fn download_file_with_progress(
    app: &AppHandle,
    id: &str,
    label: &str,
    url: &str,
    dest: &Path,
) -> Result<PathBuf, String> {
    download_file_with_progress_window(app, id, label, url, dest, 0.0, 100.0, true).await
}

#[allow(clippy::too_many_arguments)]
async fn download_file_with_progress_window(
    app: &AppHandle,
    id: &str,
    label: &str,
    url: &str,
    dest: &Path,
    pct_start: f64,
    pct_end: f64,
    emit_final_done: bool,
) -> Result<PathBuf, String> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create directory: {}", e))?;
    }

    let part_path = dest.with_extension("part");

    let client = reqwest::Client::builder()
        .user_agent("Onda/0.2.8")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| format!("Failed to create temp file: {}", e))?;

    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut stream = resp.bytes_stream();
    let span = (pct_end - pct_start).max(0.0);

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Stream error: {}", e))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("Write error: {}", e))?;
        downloaded += bytes.len() as u64;

        if last_emit.elapsed().as_millis() >= 120 {
            let elapsed_s = started.elapsed().as_secs_f64().max(0.05);
            let speed_mb_s = (downloaded as f64 / (1024.0 * 1024.0)) / elapsed_s;
            let raw_ratio = if total_bytes > 0 {
                (downloaded as f64 / total_bytes as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let percent = pct_start + raw_ratio * span;
            let _ = app.emit(
                "onda://download-progress",
                DownloadProgress {
                    id: id.to_string(),
                    label: label.to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    speed_mb_s: (speed_mb_s * 10.0).round() / 10.0,
                    percent: (percent * 10.0).round() / 10.0,
                    status: "downloading".to_string(),
                    error: None,
                },
            );
            last_emit = Instant::now();
        }
    }

    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    if dest.exists() {
        let _ = tokio::fs::remove_file(dest).await;
    }
    tokio::fs::rename(&part_path, dest)
        .await
        .map_err(|e| format!("Failed to finalize file: {}", e))?;

    if emit_final_done {
        let _ = app.emit(
            "onda://download-progress",
            DownloadProgress {
                id: id.to_string(),
                label: label.to_string(),
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.max(downloaded),
                speed_mb_s: 0.0,
                percent: 100.0,
                status: "done".to_string(),
                error: None,
            },
        );
    }

    Ok(dest.to_path_buf())
}

pub async fn download_model(
    app: &AppHandle,
    app_data_dir: &Path,
    model_id: &str,
) -> Result<PathBuf, String> {
    let entry = find_catalog_entry(model_id)
        .ok_or_else(|| format!("Unknown model id: {}", model_id))?;
    let dir = models_dir(app_data_dir);
    let dest = dir.join(entry.filename);

    if let (Some(comp_name), Some(comp_url)) =
        (entry.companion_filename, entry.companion_download_url)
    {
        let comp_dest = dir.join(comp_name);
        let (main_ready, _) = file_bytes_if_valid(&dest);
        if !main_ready {
            download_file_with_progress_window(
                app,
                entry.id,
                entry.name,
                entry.download_url,
                &dest,
                0.0,
                84.0,
                false,
            )
            .await?;
        }
        let comp_label = format!("{} (Audio-Encoder)", entry.name);
        download_file_with_progress_window(
            app,
            entry.id,
            &comp_label,
            comp_url,
            &comp_dest,
            84.0,
            100.0,
            true,
        )
        .await?;
        Ok(dest)
    } else {
        download_file_with_progress(app, entry.id, entry.name, entry.download_url, &dest).await
    }
}

pub fn delete_model(app_data_dir: &Path, model_id: &str) -> Result<(), String> {
    let entry = find_catalog_entry(model_id)
        .ok_or_else(|| format!("Unknown model id: {}", model_id))?;
    let dir = models_dir(app_data_dir);
    let path = dir.join(entry.filename);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("Failed to delete model: {}", e))?;
    }
    if let Some(comp_name) = entry.companion_filename {
        let comp_path = dir.join(comp_name);
        if comp_path.exists() {
            std::fs::remove_file(&comp_path)
                .map_err(|e| format!("Failed to delete companion model: {}", e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_entries_have_unique_ids_filenames_and_valid_companion_pairs() {
        let mut ids = HashSet::new();
        let mut filenames = HashSet::new();

        for entry in MODEL_CATALOG {
            assert!(ids.insert(entry.id), "duplicate model id: {}", entry.id);
            assert!(
                filenames.insert(entry.filename),
                "duplicate filename: {}",
                entry.filename
            );
            assert!(
                entry.download_url.starts_with("https://huggingface.co/"),
                "unexpected download url for {}: {}",
                entry.id,
                entry.download_url
            );
            assert!(entry.size_mb > 0, "size_mb must be > 0 for {}", entry.id);
            assert!(
                entry.min_vram_gb > 0.0,
                "min_vram_gb must be > 0 for {}",
                entry.id
            );
            assert_eq!(
                entry.companion_filename.is_some(),
                entry.companion_download_url.is_some(),
                "companion filename & url mismatch for {}",
                entry.id
            );
            if let Some(cf) = entry.companion_filename {
                assert!(
                    filenames.insert(cf),
                    "duplicate companion filename: {}",
                    cf
                );
                assert_eq!(entry.runtime, ModelRuntime::LlamaAsr);
            }
            if entry.runtime == ModelRuntime::LlamaAsr {
                assert_eq!(entry.kind, ModelKind::Stt);
                assert!(entry.companion_filename.is_some());
            }
        }
    }

    #[test]
    fn llama_asr_requires_both_main_and_companion_files_to_be_installed() {
        let base = std::env::temp_dir().join(format!(
            "onda-models-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = models_dir(&base);
        std::fs::create_dir_all(&dir).unwrap();

        let entry = find_catalog_entry("qwen3-asr-1.7b-q8_0").unwrap();
        let main_path = dir.join(entry.filename);
        let comp_path = dir.join(entry.companion_filename.unwrap());

        let dummy = vec![0u8; 1_050_000];
        std::fs::write(&main_path, &dummy).unwrap();

        let cfg = OndaConfig::default();
        let models_partial = list_models(&base, &cfg);
        let spec_partial = models_partial
            .iter()
            .find(|m| m.id == "qwen3-asr-1.7b-q8_0")
            .unwrap();
        assert!(!spec_partial.is_installed);

        std::fs::write(&comp_path, &dummy).unwrap();
        let models_full = list_models(&base, &cfg);
        let spec_full = models_full
            .iter()
            .find(|m| m.id == "qwen3-asr-1.7b-q8_0")
            .unwrap();
        assert!(spec_full.is_installed);
        assert_eq!(spec_full.installed_bytes, 2_100_000);

        delete_model(&base, "qwen3-asr-1.7b-q8_0").unwrap();
        assert!(!main_path.exists());
        assert!(!comp_path.exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
