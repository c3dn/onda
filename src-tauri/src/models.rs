use crate::types::{DownloadProgress, ModelKind, ModelSpec, OndaConfig};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ModelKind,
    pub tagline: &'static str,
    pub description: &'static str,
    pub size_mb: u64,
    pub min_vram_gb: f64,
    pub filename: &'static str,
    pub download_url: &'static str,
}

pub const MODEL_CATALOG: &[CatalogEntry] = &[
    CatalogEntry {
        id: "whisper-large-v3-turbo-q5_0",
        name: "Whisper Large v3 Turbo (Q5)",
        kind: ModelKind::Stt,
        tagline: "Empfohlen · DE & EN",
        description: "Beste Balance aus Geschwindigkeit und Genauigkeit für Deutsch, Englisch und Denglisch. Ideal für Mac und Gaming-PC.",
        size_mb: 547,
        min_vram_gb: 2.0,
        filename: "ggml-large-v3-turbo-q5_0.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
    },
    CatalogEntry {
        id: "whisper-large-v3-turbo-q8_0",
        name: "Whisper Large v3 Turbo (Q8 Studio)",
        kind: ModelKind::Stt,
        tagline: "Maximale Präzision",
        description: "Nahezu verlustfreie 8-Bit-Quantisierung für RTX-GPUs und Macs mit 16+ GB RAM. Top-Erkennung für Fachbegriffe.",
        size_mb: 833,
        min_vram_gb: 3.0,
        filename: "ggml-large-v3-turbo-q8_0.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q8_0.bin",
    },
    CatalogEntry {
        id: "whisper-large-v3-q5_0",
        name: "Whisper Large v3 Full (Q5 · Denglisch Pro)",
        kind: ModelKind::Stt,
        tagline: "32-Layer · Max. Denglisch",
        description: "Volles 32-Layer Whisper Large v3 (statt 4-Layer Turbo) für maximale Präzision bei Deutsch/Englisch-Mischsätzen und Fachbegriffen.",
        size_mb: 1031,
        min_vram_gb: 3.5,
        filename: "ggml-large-v3-q5_0.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-q5_0.bin",
    },
    CatalogEntry {
        id: "whisper-small-q5_1",
        name: "Whisper Small (Q5 Ultra-Light)",
        kind: ModelKind::Stt,
        tagline: "Extrem kompakt",
        description: "Sehr kleines Modell für ältere Laptops oder reine CPU-Nutzung mit minimalem RAM-Verbrauch.",
        size_mb: 181,
        min_vram_gb: 1.0,
        filename: "ggml-small-q5_1.bin",
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
    },
    CatalogEntry {
        id: "qwen3-4b-q4_k_m",
        name: "Qwen3 4B Cleanup (Q4_K_M)",
        kind: ModelKind::Llm,
        tagline: "Empfohlen · Pro Cleanup",
        description: "Versteht deutsche Grammatik, Komposita und Selbstkorrekturen zuverlässig. Sub-Sekunden-Cleanup auf RTX & Apple Silicon.",
        size_mb: 2381,
        min_vram_gb: 4.0,
        filename: "Qwen3-4B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3-4B-GGUF/resolve/main/Qwen3-4B-Q4_K_M.gguf",
    },
    CatalogEntry {
        id: "qwen3-1.7b-q4_k_m",
        name: "Qwen3 1.7B Cleanup (Q4_K_M)",
        kind: ModelKind::Llm,
        tagline: "Ultra-Schnell · Leicht",
        description: "Extrem flottes Cleanup-Modell für 8-GB-Macs oder wenn kaum VRAM belegt werden soll (z. B. parallel beim Gaming).",
        size_mb: 1056,
        min_vram_gb: 2.0,
        filename: "Qwen3-1.7B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf",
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

pub fn list_models(app_data_dir: &Path, config: &OndaConfig) -> Vec<ModelSpec> {
    let dir = models_dir(app_data_dir);
    MODEL_CATALOG
        .iter()
        .map(|entry| {
            let path = dir.join(entry.filename);
            let meta = std::fs::metadata(&path).ok();
            let installed_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let is_installed = installed_bytes > 1_000_000;
            let is_active = match entry.kind {
                ModelKind::Stt => config.selected_stt_model == entry.id,
                ModelKind::Llm => config.selected_llm_model == entry.id,
            };
            ModelSpec {
                id: entry.id.to_string(),
                name: entry.name.to_string(),
                kind: entry.kind,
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
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create directory: {}", e))?;
    }

    let part_path = dest.with_extension("part");

    let client = reqwest::Client::builder()
        .user_agent("Onda/0.1.0")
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

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Stream error: {}", e))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("Write error: {}", e))?;
        downloaded += bytes.len() as u64;

        if last_emit.elapsed().as_millis() >= 120 {
            let elapsed_s = started.elapsed().as_secs_f64().max(0.05);
            let speed_mb_s = (downloaded as f64 / (1024.0 * 1024.0)) / elapsed_s;
            let percent = if total_bytes > 0 {
                (downloaded as f64 / total_bytes as f64) * 100.0
            } else {
                0.0
            };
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

    Ok(dest.to_path_buf())
}

pub async fn download_model(
    app: &AppHandle,
    app_data_dir: &Path,
    model_id: &str,
) -> Result<PathBuf, String> {
    let entry = find_catalog_entry(model_id)
        .ok_or_else(|| format!("Unknown model id: {}", model_id))?;
    let dest = models_dir(app_data_dir).join(entry.filename);
    download_file_with_progress(app, entry.id, entry.name, entry.download_url, &dest).await
}

pub fn delete_model(app_data_dir: &Path, model_id: &str) -> Result<(), String> {
    let path = model_path(app_data_dir, model_id)
        .ok_or_else(|| format!("Unknown model id: {}", model_id))?;
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("Failed to delete model: {}", e))?;
    }
    Ok(())
}
