<p align="center">
  <img src="docs/logo.png" width="76" height="76" alt="Onda app icon" />
</p>

<h1 align="center">Onda</h1>

<p align="center">
  <strong>Onda line</strong> — immer <em>on</em>, komplett <em>allein</em>.<br />
  Fast, local-first voice dictation for Windows and macOS.<br />
  Hold a key, speak naturally, let go. Clean text lands right where your cursor is.
</p>

<p align="center">
  <a href="https://github.com/c3dn/onda/releases/latest"><strong>Download</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="#how-it-works">How it works</a>
  &nbsp;&middot;&nbsp;
  <a href="#speed-modes">Speed modes</a>
  &nbsp;&middot;&nbsp;
  <a href="#building-from-source">Build from source</a>
</p>

<p align="center">
  <a href="https://github.com/c3dn/onda/releases/latest"><img src="https://img.shields.io/github/v/release/c3dn/onda?style=flat-square&color=E8A458&labelColor=121215" alt="Latest release" /></a>
  <a href="https://github.com/c3dn/onda/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/c3dn/onda/ci.yml?style=flat-square&label=build&labelColor=121215" alt="CI status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/c3dn/onda?style=flat-square&color=5AC890&labelColor=121215" alt="MIT License" /></a>
</p>

<br />

<p align="center">
  <img src="docs/screenshots/home.png" alt="Onda Home — Flow Stream" width="860" />
</p>

## Why Onda

I really like how tools like Wispr Flow feel: hold one shortcut in Slack, VS Code, or a browser, talk normally in German or English (including mixed Denglisch), and get clean, punctuated text without filler words or self-corrections. I didn't want a monthly subscription or mandatory cloud audio recording just to type with my voice, especially when my Windows PC has an RTX GPU and my MacBook has Apple Silicon sitting right there.

So I built Onda in Rust and Tauri. The installer is ~2 MB, audio capture and shortcuts run natively, and you decide whether everything stays 100% offline on your GPU or pairs local Whisper with a fast cleanup API like OpenRouter so your GPU VRAM stays free while gaming or on battery.

<br />

<p align="center">
  <img src="docs/screenshots/pill.png" alt="Onda Floating Pill states" width="860" />
</p>

## How it works

- **Hold to talk, double-tap for hands-free — on any key you want.** Record any shortcut you like (Right Ctrl, Ctrl + Win, Ctrl + Space, even Mouse 4/5 side buttons). Hold to dictate a quick message and release to paste, or double-tap to lock hands-free mode for longer notes.
- **Command Mode.** Highlight text in any app, hold your Command hotkey, and say *"make this shorter"*, *"translate to English"*, or *"turn into bullet points"*. Onda rewrites your selection in place.
- **App-aware tone & Whisper Mode.** Adapts style automatically to where you're typing (VS Code/Cursor → technical, Slack/Discord → casual, Outlook/Mail → professional), and boosts quiet late-night speech with soft auto-gain when Whisper Mode is on.
- **Subtle sound cues & seamless frameless window.** Soft synthesized acoustic tones confirm start, hands-free lock, and paste without stealing focus, wrapped in an integrated obsidian window chrome with built-in automatic update checks.
- **Chunked streaming.** On longer dictations, Onda splits audio at natural pauses and transcribes in the background while you're still talking, so there is barely any wait once you let go.
- **Zero-focus floating pill.** A tiny always-on-top capsule at the bottom of your screen shows a live waveform while listening without stealing focus from your editor or game, then restores your previous clipboard after pasting.
- **Undo AI edit, dictionary & snippets.** Every dictation keeps both the raw transcript and the cleaned version so you can revert with one click. Custom terms (names, tools, jargon) are passed directly into Whisper and the cleanup prompt, and spoken triggers expand into full text snippets.

<br />

<p align="center">
  <img src="docs/screenshots/sandbox.png" alt="Onda Onboarding Live Sandbox" width="860" />
</p>

## Speed modes

You can switch between three setups during onboarding or anytime in Settings:

| Mode | Speech-to-Text | Cleanup | Typical latency | Local VRAM |
| :--- | :--- | :--- | :--- | :--- |
| **Hybrid Instant** | Local Qwen3-ASR / Whisper (CUDA / Metal) | OpenRouter (`gemini-2.5-flash-lite`, etc.) | ~250–350 ms | ~0.8–2.6 GB (0 MB LLM) |
| **100% Local** | Local Qwen3-ASR 1.7B / Whisper Large v3 (FP16 / Turbo) | Local Gemma 4 (`12B` / `26B-A4B`) · Qwen3.5 (`4B` / `9B`) · Qwen3 (`1.7B`–`14B`) or 0-ms Rust Instant | ~150–600 ms | 1–16+ GB (auto-unloads when idle) |
| **Ultra-Light** | Groq Whisper Large v3 Turbo | OpenRouter | ~300–450 ms | 0 MB |

On first start, Onda automatically warms up the GPU shader cache (Blackwell CUDA PTX / Apple Metal) so even your very first dictation feels snappy. If you use a local cleanup LLM, an idle watchdog unloads it automatically after a few minutes so games get your full VRAM back.

<br />

<p align="center">
  <img src="docs/screenshots/models.png" alt="Onda Local Models and Engine manager" width="860" />
</p>

## Install

Grab the installer from the [latest release](https://github.com/c3dn/onda/releases/latest):

- **Windows (x64):** `Onda_*_x64-setup.exe` — detects NVIDIA CUDA / Vulkan on first launch and downloads the matching `whisper-server` + runtime DLLs automatically. No Python, no Ollama, no terminal steps.
- **macOS (Apple Silicon):** `Onda_*_aarch64.dmg` — ships with native Apple Metal `whisper-server` and `llama-server` already bundled inside the app. On first open, right-click → **Open** (builds aren't notarized yet) and grant Microphone + Accessibility access so auto-paste works.

Onda also includes a built-in online updater that checks GitHub Releases and installs new versions right from Settings.

<p align="center">
  <img src="docs/screenshots/onboarding.png" alt="Onda Onboarding Hardware Detection" width="860" />
</p>

## Building from source

You'll need **Node.js 22+**, **Rust (stable)**, and your OS build tools (Visual Studio C++ Build Tools on Windows, Xcode Command Line Tools on macOS).

```bash
git clone https://github.com/c3dn/onda.git
cd onda
npm install
npm run tauri:dev
```

To build a release installer locally:

```bash
npm run tauri:build
```

## License

[MIT](LICENSE)
