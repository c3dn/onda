# Onda

**Instant, minimalist voice-to-text dictation with AI cleanup — built in Rust & Tauri v2 for Windows Gaming PCs and Apple Silicon Macs.**

Onda is an open-source, high-craft alternative to Wispr Flow. Hold a global shortcut anywhere on your desktop, speak naturally in German or English (including mixed Denglisch), and Onda streams audio while you talk, removes filler words, resolves self-corrections, and pastes clean text straight into your active app.

---

## Highlights

- **3 Speed & VRAM Profiles**
  - **Hybrid Instant (Recommended):** Local GPU `Whisper Large v3 Turbo` (CUDA / Metal) + **OpenRouter** cleanup (`google/gemini-2.5-flash-lite`, `openai/gpt-4.1-nano`, etc.) — ~200–300 ms latency, **0 MB LLM VRAM**.
  - **100 % Local (Zero-Cloud):** Local `Whisper Large v3 Turbo` + `Qwen3 1.7B / 4B` (with **Idle VRAM Auto-Unload** while gaming) or **0-ms Rust Instant Cleanup** (deterministic filler & punctuation cleanup with 0 MB VRAM).
  - **Ultra-Light (0 % GPU Load):** **Groq Whisper Large v3 Turbo** + **OpenRouter** — zero local models, zero fan spin while gaming or on MacBook battery.
- **Built for Instant Response**
  - **Live Chunked Streaming:** Long dictations (> 3.5 s) are segmented at natural silence pauses and transcribed while you are still speaking.
  - **Automatic CUDA / Metal GPU Setup:** Auto-detects NVIDIA RTX (bundles required CUDA runtime DLLs alongside `whisper-server`), AMD/Intel Vulkan, and Apple Silicon Metal.
  - **Pooled Keep-Alive HTTP & Greedy Whisper Turbo:** Minimizes overhead per dictation.
- **Obsidian Minimal Design**
  - **Zero-UI Floating Pill:** Always-on-top obsidian glass capsule with a live 16-bar audio waveform that never steals focus from your active app.
  - **Guided 4-Step Onboarding & Interactive Sandbox:** Hardware detection, 1-click engine/model setup, live microphone check, and safe practice sandbox with raw-vs.-cleaned comparison.
  - **Flow Stream, Undo AI Edit, Personal Dictionary & Voice Snippets:** Custom terms are injected into both Whisper's prompt and the cleanup `<glossary>`.
  - **Built-in Online Updater:** Automatically checks GitHub Releases and installs new Windows `.exe` / macOS `.dmg` updates in one click.

---

## Installation

Download the latest All-in-One Installer from [Releases](https://github.com/c3dn/onda/releases):

- **Windows (x64):** `Onda_*_x64-setup.exe` (~2.2 MB — auto-downloads GPU-matched CUDA/Vulkan engine on first run)
- **macOS (Apple Silicon):** `Onda_*_aarch64.dmg` (includes native Apple Metal `whisper-server` + `llama-server`)

---

## Development

### Prerequisites

- **Node.js 22+**
- **Rust (stable)** via [rustup.rs](https://rustup.rs)
- **Windows:** Visual Studio Build Tools (C++ workload) & WebView2
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)

### Run Locally

```bash
npm install
npm run tauri:dev
```

### Build Installer

```bash
npm run tauri:build
```

---

## License

MIT © 2026 [c3dn](https://github.com/c3dn)
