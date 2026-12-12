use crate::types::{GpuBackend, HardwareInfo};
use sysinfo::System;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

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
        let recommended_stt = if total_memory_gb >= 16.0 {
            "whisper-large-v3-turbo-q8_0"
        } else {
            "whisper-large-v3-turbo-q5_0"
        };
        let recommended_llm = if total_memory_gb >= 16.0 {
            "qwen3-4b-q4_k_m"
        } else {
            "qwen3-1.7b-q4_k_m"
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
            let recommended_stt = if vram_gb >= 10.0 {
                "whisper-large-v3-turbo-q8_0"
            } else {
                "whisper-large-v3-turbo-q5_0"
            };
            let recommended_llm = if vram_gb >= 8.0 {
                "qwen3-4b-q4_k_m"
            } else {
                "qwen3-1.7b-q4_k_m"
            };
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
