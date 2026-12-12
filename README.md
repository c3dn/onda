# Onda

**100% local, zero-cloud voice-to-text dictation with AI cleanup — built in Rust & Tauri v2 for Windows Gaming PCs and Apple Silicon Macs.**

Onda is a fast, private, open-source alternative to Wispr Flow. Hold a global shortcut anywhere on your desktop, speak naturally in German or English (including mixed Denglisch), and Onda transcribes locally, removes filler words, resolves self-corrections, and pastes clean text directly into your active app.

---

## Highlights

- **Zero-Cloud 2-Stage Local Pipeline**
  - **Speech-to-Text:** `Whisper Large v3 Turbo` (`whisper.cpp`, Q5_0 / Q8_0) for high-accuracy German & English recognition.
  - **AI Cleanup (Optional):** `Qwen3 4B` or `Qwen3 1.7B` (`llama.cpp`, Q4_K_M, thinking disabled, `temperature: 0`) removes filler words (*"ähm", "äh", "um"*), resolves mid-sentence self-corrections (*"morgen, ne warte, übermorgen" → "übermorgen"*), and applies clean punctuation.
- **Hardware-Accelerated on Gaming PCs & Macs**
  - **Windows Gaming PCs:** Automatic GPU detection for **NVIDIA CUDA** (RTX 30/40/50 series) and **Vulkan** (AMD Radeon / Intel Arc / NVIDIA).
  - **macOS:** Native **Apple Silicon Metal** acceleration (M1–M4).
- **Wispr-Flow-Style Experience**
  - **All-in-One Guided Onboarding:** Detects your GPU/RAM, downloads the optimal engine & GGUF models automatically (no Python, no Ollama, no terminal), tests your microphone live, and walks you through an **Interactive Sandbox**.
  - **Floating Pill Overlay:** Always-on-top matte-glass capsule with a live 18-bar harmonic audio waveform that never steals focus from your active app.
  - **Cleanup Levels & Undo AI Edit:** Switch between *Raw / Light / Polished* and toggle **„KI rückgängig“** on any entry in your history.
  - **Personal Dictionary & Voice Snippets:** Custom terms are injected into both Whisper's prompt and Qwen3's `<glossary>`.
- **Built with Rust:** Native audio capture (`cpal`), global Push-to-Talk & Toggle hotkeys, clipboard save/paste/restore (`arboard` + `enigo`), system tray / menu bar resident, tiny footprint.

---

## All-in-One Installation

Download the latest installer from [Releases](https://github.com/c3dn/onda/releases):

- **Windows (x64):** `Onda_*_x64-setup.exe`
- **macOS (Apple Silicon):** `Onda_*_aarch64.dmg`

On first launch, Onda's setup wizard detects your hardware and sets up everything automatically.

---

## Recommended Local Models

| Role | Model | Size | Best For |
| :--- | :--- | ---: | :--- |
| **STT (Default)** | `Whisper Large v3 Turbo (Q5_0)` | 547 MB | Fast DE + EN on Mac & Windows |
| **STT (Studio)** | `Whisper Large v3 Turbo (Q8_0)` | 833 MB | Maximum precision on RTX / 16 GB+ Mac |
| **STT (Light)** | `Whisper Small (Q5_1)` | 181 MB | Older laptops / CPU-only |
| **AI Cleanup (Pro)** | `Qwen3 4B (Q4_K_M)` | 2.38 GB | Best German grammar, compounds & self-corrections |
| **AI Cleanup (Fast)** | `Qwen3 1.7B (Q4_K_M)` | 1.06 GB | Low VRAM usage while gaming / 8 GB Macs |

---

## Development

### Prerequisites

- **Node.js 22+**
- **Rust (stable)** via [rustup.rs](https://rustup.rs)
- **Windows:** Visual Studio Build Tools (C++ workload) & WebView2
- **macOS:** Xcode Command Line Tools (`xcode-select --install`) and optionally `brew install whisper-cpp` for local dev mode

### Run Locally

```bash
npm install
npm run tauri:dev
```

### Build All-in-One Installer

```bash
npm run tauri:build
```

---

## License

MIT © 2026 [c3dn](https://github.com/c3dn)
