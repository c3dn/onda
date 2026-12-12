# Onda — Product Specification

## Overview
Onda is a calm, low-latency desktop voice dictation studio for Windows and macOS built with Tauri, Rust, and React. It turns spoken thoughts into clean, punctuated text in any active application via a global hotkey and an unobtrusive floating pill.

## Core Principles
- **Speed without noise**: Sub-300 ms hybrid dictation or 100 % local zero-cloud operation, with zero clutter in the interface.
- **Hardware-aware flexibility**: Supports three operating profiles tailored to the user's GPU and privacy preferences:
  1. **Hybrid Instant** (Recommended): Local GPU `whisper.cpp` transcription + fast OpenRouter AI cleanup (~250 ms, minimal VRAM).
  2. **100 % Lokal (Zero-Cloud)**: Local `whisper.cpp` + local `llama.cpp` (Qwen3) or 0 ms rule-based Rust Instant cleanup.
  3. **Ultra-Light (0 MB VRAM)**: Groq Whisper Turbo + OpenRouter cleanup for zero GPU overhead during gaming or creative workloads.
- **Calm, reversible AI cleanup**: Removes filler words, resolves self-corrections, and formats punctuation across three levels (`Aus`, `Leicht`, `Poliert`), with one-click reversal to the raw transcript on every entry.
- **System-wide integration**: Global push-to-talk or toggle hotkey, automatic clipboard-safe insertion, personal dictionary terms, and spoken text snippets.

## Primary Surfaces
1. **Floating Pill (`pill.html` / `PillApp`)**: Compact `256 × 44 px` obsidian capsule anchored unobtrusively on screen. Displays live 16-bar audio waveform, elapsed tabular timer, processing state, confirmation, and quick cancel.
2. **Onboarding Wizard (`OnboardingWizard`)**: Four-step serene setup covering Speed-Profil & Hardware detection, automatic engine setup (skipping local downloads when cloud/instant is chosen), Microphone & Hotkey check, and a live dictation sandbox with latency telemetry.
3. **Onda Hub (`HubApp`)**: Lightweight 214 px left rail and focused content canvas hosting:
   - **Verlauf (Flow Stream)**: Editorial greeting, daily rhythm stats, quick cleanup/language controls, hairline-separated dictation feed with subtle raw diff and one-click undo/copy.
   - **Wörterbuch**: Personal terms and context hints passed to STT and cleanup engines.
   - **Snippets**: Spoken triggers mapped to reusable text expansions.
   - **Modelle & Engine**: Single inline telemetry strip for Whisper, Cleanup, and VRAM/Streaming state, plus hairline model rows with download progress.
   - **Einstellungen**: Speed & Provider controls (STT provider, Cleanup provider, OpenRouter/Groq keys, connection test, streaming, VRAM idle auto-unload) alongside hotkey, audio, and system settings.
