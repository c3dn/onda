use crate::types::{GpuBackend, HardwareInfo};
use sysinfo::System;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Picks the optimal local STT + LLM pair for NVIDIA GPUs based on total VRAM (in GiB).
/// Thresholds account for real driver-reported VRAM (e.g. RTX 5080 reports 16303 MiB = 15.92 GiB).
#[allow(dead_code)]
pub fn recommend_models_for_nvidia(vram_gb: f64) -> (&'static str, &'static str) {
    if vram_gb >= 28.0 {
        // 32+ GB (RTX 5090 / Workstation)
        ("cohere-transcribe-2-q8_0", "gemma-4-26b-a4b-it-ud-q4_k_xl")
    } else if vram_gb >= 22.0 {
        // 24 GB (RTX 4090 / 3090)
        ("cohere-transcribe-2-q8_0", "gemma-4-12b-it-q6_k")
    } else if vram_gb >= 15.0 {
        // 16 GB (RTX 5080 / 4080 / 4070 Ti Super)
        ("cohere-transcribe-2-q8_0", "gemma-4-12b-it-q4_k_m")
    } else if vram_gb >= 11.0 {
        // 12 GB (RTX 5070 / 4070 / 3060 12 GB)
        ("cohere-transcribe-2-q8_0", "qwen3.5-9b-q4_k_m")
    } else if vram_gb >= 7.5 {
        // 8 GB (RTX 4060 / 3070)
        ("cohere-transcribe-2-q8_0", "qwen3.5-4b-q4_k_m")
    } else {
        // <= 6 GB
        ("cohere-transcribe-2-nano-q8_0", "qwen3-1.7b-q4_k_m")
    }
}

/// Picks the optimal local STT + LLM pair for Apple Silicon Macs based on Unified Memory (in GiB).
#[allow(dead_code)]
pub fn recommend_models_for_apple_silicon(total_memory_gb: f64) -> (&'static str, &'static str) {
    if total_memory_gb >= 46.0 {
        // 48–192 GB Unified Memory
        ("qwen3-asr-1.7b-bf16", "gemma-4-26b-a4b-it-ud-q4_k_xl")
    } else if total_memory_gb >= 30.0 {
        // 32–36 GB Unified Memory
        ("qwen3-asr-1.7b-q8_0", "gemma-4-12b-it-q6_k")
    } else if total_memory_gb >= 22.0 {
        // 24 GB Unified Memory
        ("qwen3-asr-1.7b-q8_0", "gemma-4-12b-it-q4_k_m")
    } else if total_memory_gb >= 15.0 {
        // 16–18 GB Unified Memory
        ("whisper-large-v3-turbo-q8_0", "qwen3.5-4b-q4_k_m")
    } else {
        // 8 GB Unified Memory
        ("whisper-large-v3-turbo-q5_0", "qwen3-1.7b-q4_k_m")
    }
}

pub fn detect_hardware() -> HardwareInfo {
    let mut sys = System::new_all();
    sys.refresh_cpu_all();
    sys.refresh_memory();

    let os = std::env::consts::OS.to_string();
    let arch = std::env::consts::ARCH.to_string();
    let cpu_cores = sys.cpus().len().max(1);
    let cpu_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_string());
    let total_memory_gb = (sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0);

    #[cfg(target_os = "macos")]
    {
        let is_apple_silicon = arch == "aarch64";
        let backend = if is_apple_silicon {
            GpuBackend::Metal
        } else {
            GpuBackend::Cpu
        };
        let gpu_name = if is_apple_silicon {
            format!("{} (Apple Metal)", cpu_name)
        } else {
            "Intel Mac GPU".to_string()
        };
        let (recommended_stt, recommended_llm) = if is_apple_silicon {
            recommend_models_for_apple_silicon(total_memory_gb)
        } else if total_memory_gb >= 15.0 {
            ("whisper-large-v3-turbo-q5_0", "qwen3-4b-q4_k_m")
        } else {
            ("whisper-small-q5_1", "qwen3-1.7b-q4_k_m")
        };
        let summary_badge = if is_apple_silicon {
            format!("Apple Silicon · Metal · {:.0} GB Unified", total_memory_gb)
        } else {
            format!("macOS Intel · {:.0} GB RAM", total_memory_gb)
        };
        return HardwareInfo {
            os,
            arch,
            cpu_name,
            cpu_cores,
            total_memory_gb: (total_memory_gb * 10.0).round() / 10.0,
            gpu_name,
            gpu_vram_gb: if is_apple_silicon {
                Some((total_memory_gb * 10.0).round() / 10.0)
            } else {
                None
            },
            cuda_version: None,
            recommended_backend: backend,
            recommended_stt_model: recommended_stt.to_string(),
            recommended_llm_model: recommended_llm.to_string(),
            summary_badge,
        };
    }

    #[cfg(target_os = "windows")]
    {
        if let Some((gpu_name, vram_gb, cuda_ver)) = detect_nvidia_gpu() {
            let (recommended_stt, recommended_llm) = recommend_models_for_nvidia(vram_gb);
            let cuda_label = cuda_ver
                .as_deref()
                .map(|v| format!("CUDA {}", v))
                .unwrap_or_else(|| "CUDA".to_string());
            let summary_badge = format!("{} · {:.0} GB · {}", gpu_name, vram_gb, cuda_label);
            return HardwareInfo {
                os,
                arch,
                cpu_name,
                cpu_cores,
                total_memory_gb: (total_memory_gb * 10.0).round() / 10.0,
                gpu_name,
                gpu_vram_gb: Some((vram_gb * 10.0).round() / 10.0),
                cuda_version: cuda_ver,
                recommended_backend: GpuBackend::Cuda,
                recommended_stt_model: recommended_stt.to_string(),
                recommended_llm_model: recommended_llm.to_string(),
                summary_badge,
            };
        }

        if let Some(gpu_name) = detect_windows_gpu_fallback() {
            let is_discrete = gpu_name.to_lowercase().contains("radeon")
                || gpu_name.to_lowercase().contains("amd")
                || gpu_name.to_lowercase().contains("arc");
            let backend = if is_discrete {
                GpuBackend::Vulkan
            } else {
                GpuBackend::Cpu
            };
            let summary_badge = if is_discrete {
                format!("{} · Vulkan", gpu_name)
            } else {
                format!("{} · CPU", gpu_name)
            };
            return HardwareInfo {
                os,
                arch,
                cpu_name,
                cpu_cores,
                total_memory_gb: (total_memory_gb * 10.0).round() / 10.0,
                gpu_name,
                gpu_vram_gb: None,
                cuda_version: None,
                recommended_backend: backend,
                recommended_stt_model: "whisper-large-v3-turbo-q5_0".to_string(),
                recommended_llm_model: "qwen3-1.7b-q4_k_m".to_string(),
                summary_badge,
            };
        }
    }

    HardwareInfo {
        os,
        arch,
        cpu_name: cpu_name.clone(),
        cpu_cores,
        total_memory_gb: (total_memory_gb * 10.0).round() / 10.0,
        gpu_name: "CPU Fallback".to_string(),
        gpu_vram_gb: None,
        cuda_version: None,
        recommended_backend: GpuBackend::Cpu,
        recommended_stt_model: "whisper-small-q5_1".to_string(),
        recommended_llm_model: "qwen3-1.7b-q4_k_m".to_string(),
        summary_badge: format!("{} · {} Cores", cpu_name, cpu_cores),
    }
}

#[cfg(target_os = "windows")]
fn detect_nvidia_gpu() -> Option<(String, f64, Option<String>)> {
    let output = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    let mut parts = line.split(',');
    let name = parts.next()?.trim().to_string();
    let mem_mib: f64 = parts.next()?.trim().parse().ok()?;
    let vram_gb = mem_mib / 1024.0;

    let cuda_version = std::process::Command::new("nvidia-smi")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).to_string();
            for marker in ["CUDA Version:", "CUDA UMD Version:"] {
                if let Some(idx) = s.find(marker) {
                    let after = &s[idx + marker.len()..];
                    let ver = after.split_whitespace().next()?.trim();
                    if !ver.is_empty() {
                        return Some(ver.to_string());
                    }
                }
            }
            None
        });

    Some((name, vram_gb, cuda_version))
}

#[cfg(target_os = "windows")]
fn detect_windows_gpu_fallback() -> Option<String> {
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name) -join '; '",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::find_catalog_entry;

    #[test]
    fn nvidia_recommendations_scale_across_vram_tiers_including_rtx_5080() {
        // RTX 5090 (31.8 GiB)
        let (stt, llm) = recommend_models_for_nvidia(31.8);
        assert_eq!(stt, "cohere-transcribe-2-q8_0");
        assert_eq!(llm, "gemma-4-26b-a4b-it-ud-q4_k_xl");
        assert!(find_catalog_entry(stt).is_some());
        assert!(find_catalog_entry(llm).is_some());

        // RTX 4090 (23.99 GiB)
        let (stt, llm) = recommend_models_for_nvidia(23.99);
        assert_eq!(stt, "cohere-transcribe-2-q8_0");
        assert_eq!(llm, "gemma-4-12b-it-q6_k");
        assert!(find_catalog_entry(stt).is_some());
        assert!(find_catalog_entry(llm).is_some());

        // RTX 5080 (16303 MiB = 15.92 GiB)
        let (stt, llm) = recommend_models_for_nvidia(16303.0 / 1024.0);
        assert_eq!(stt, "cohere-transcribe-2-q8_0");
        assert_eq!(llm, "gemma-4-12b-it-q4_k_m");
        assert!(find_catalog_entry(stt).is_some());
        assert!(find_catalog_entry(llm).is_some());

        // RTX 5070 (11.9 GiB)
        let (stt, llm) = recommend_models_for_nvidia(11.9);
        assert_eq!(stt, "cohere-transcribe-2-q8_0");
        assert_eq!(llm, "qwen3.5-9b-q4_k_m");
        assert!(find_catalog_entry(stt).is_some());
        assert!(find_catalog_entry(llm).is_some());

        // RTX 4060 (7.9 GiB)
        let (stt, llm) = recommend_models_for_nvidia(7.9);
        assert_eq!(stt, "cohere-transcribe-2-q8_0");
        assert_eq!(llm, "qwen3.5-4b-q4_k_m");
        assert!(find_catalog_entry(stt).is_some());
        assert!(find_catalog_entry(llm).is_some());

        // 6 GB GPU
        let (stt, llm) = recommend_models_for_nvidia(6.0);
        assert_eq!(stt, "cohere-transcribe-2-nano-q8_0");
        assert_eq!(llm, "qwen3-1.7b-q4_k_m");
        assert!(find_catalog_entry(stt).is_some());
        assert!(find_catalog_entry(llm).is_some());
    }

    #[test]
    fn apple_silicon_recommendations_scale_across_unified_memory_tiers() {
        for (ram, expected_stt, expected_llm) in [
            (64.0, "qwen3-asr-1.7b-bf16", "gemma-4-26b-a4b-it-ud-q4_k_xl"),
            (32.0, "qwen3-asr-1.7b-q8_0", "gemma-4-12b-it-q6_k"),
            (24.0, "qwen3-asr-1.7b-q8_0", "gemma-4-12b-it-q4_k_m"),
            (16.0, "whisper-large-v3-turbo-q8_0", "qwen3.5-4b-q4_k_m"),
            (8.0, "whisper-large-v3-turbo-q5_0", "qwen3-1.7b-q4_k_m"),
        ] {
            let (stt, llm) = recommend_models_for_apple_silicon(ram);
            assert_eq!(stt, expected_stt, "ram={}", ram);
            assert_eq!(llm, expected_llm, "ram={}", ram);
            assert!(find_catalog_entry(stt).is_some());
            assert!(find_catalog_entry(llm).is_some());
        }
    }
}
