# Onda

Dictation and meeting notes for Windows and macOS.

Onda turns speech into text and pastes it into the app you are using. It can also record meetings and summarize them. Speech recognition runs on your own graphics card or through a hosted service.

The interface is in German. For the languages you can dictate in, see [Models](#models).

![List of past dictations, grouped by day](docs/screenshots/dictations.png)

## Dictation

Hold a key while you speak, and the text is pasted when you let go. Double-tap the key to record without holding it. Any key, key combination or extra mouse button can be the shortcut.

- Cleanup is optional and has two levels. It removes filler words and applies self-corrections: "on Tuesday, no wait, Wednesday" becomes "on Wednesday". The original transcript is kept.
- With text selected, a second shortcut takes spoken instructions such as "shorter" or "translate to English".
- A dictionary holds names and technical terms. Cohere Transcribe 2 does not use it yet.
- Snippets replace a spoken phrase with a longer text.
- The writing style can differ per app.
- A small bar on the screen shows whether Onda is recording. If pasting fails, the text can be copied from there.

![The dictation bar in its different states](docs/screenshots/bar.png)

## Meeting notes

Onda records the microphone and the computer's sound as two separate tracks, so it works with any call app. The transcript appears during the meeting. Afterwards you get a summary with decisions, next steps and open questions, and the full transcript with timestamps.

You can add notes, ask questions about a meeting, and copy everything as Markdown. If Onda closes during a meeting, the recording stays on disk and can be finished later.

On macOS, only the microphone is recorded. Tell people before you record them; many countries require their consent.

![Meeting summary with next steps and decisions](docs/screenshots/meeting.png)

## Models

Speech recognition and cleanup are set separately, so local and hosted models can be combined.

| | Speech recognition | Cleanup and summaries |
| :-- | :-- | :-- |
| **Local** | Cohere Transcribe 2, Qwen3-ASR, Whisper | Qwen3.5, Gemma 4, Qwen3 |
| **OpenRouter** | Voxtral Mini 3.1, Voxtral Small 3.1 | Mistral 5 Nano, Mistral 5 Flash and others |
| **Other** | Groq (Whisper) | Your own Claude Code or Codex login, or simple rules without a model |

Onda suggests models that fit your graphics card and downloads them for you. Local text models are unloaded after a few idle minutes to free video memory.

The table shows results from our own test with 60 German sentences from the FLEURS dataset and 12 synthetic sentences that mix German and English. Lower is better. The test is small, so differences of a few tenths of a percent mean little.

| Model | Word error rate, German | Word error rate, mixed | Video memory | Languages |
| :-- | --: | --: | --: | --: |
| Voxtral Mini 3.1 (OpenRouter) | 3.1 % | 5.5 % | none | 54 |
| Cohere Transcribe 2 (Q8) | 3.4 % | 6.8 % | 3.0 GB | 14 |
| Qwen3-ASR 1.7B (Q8) | 4.4 % | 6.1 % | about 4.5 GB | 30 |
| Cohere Transcribe 2 Nano (Q8) | 4.5 % | 8.6 % | 1.2 GB | 14 |
| Whisper Large v3 Turbo (Q8) | 4.6 % | 11.0 % | about 3 GB | 99 |
| Whisper Large v3 (Q5) | 5.3 % | 9.8 % | about 3.5 GB | 99 |

Claude and ChatGPT subscriptions are used through the command line tool you are signed in to. This is off by default. Check the terms of your plan first.

## Privacy

- With local models, neither audio nor text leaves your computer.
- With OpenRouter or Groq, the audio or text is sent to that service. For OpenRouter, Onda only allows providers that do not store or train on your data, unless you turn this off.
- With a Claude or ChatGPT login, the text is sent to Anthropic or OpenAI.
- History, meetings and API keys are stored on your computer. API keys are saved unencrypted in Onda's settings file.
- There is no telemetry and no account. The app contacts GitHub to check for updates, and GitHub and Hugging Face to download engines and models.

## Installation

Download the installer from the [latest release](https://github.com/c3dn/onda/releases/latest).

- **Windows 10 and 11 (x64):** run `Onda_*_x64-setup.exe`. If you choose local models, Onda downloads the matching engine for NVIDIA (CUDA) or other graphics cards (Vulkan) during setup.
- **macOS 13 or later (Apple Silicon):** open `Onda_*_aarch64.dmg`. The builds are not notarized, so right-click the app and choose *Open* the first time. Onda needs access to the microphone, and to Accessibility so that it can paste text.

## Building from source

You need Node.js 22 or later, stable Rust, and the build tools of your platform (Visual Studio C++ Build Tools or Xcode Command Line Tools).

```bash
git clone https://github.com/c3dn/onda.git
cd onda
npm install
npm run tauri:dev
```

`npm run tauri:build` creates an installer. `cargo test --lib` in `src-tauri` runs the tests.

Development builds use their own data folder and ports, so they do not interfere with an installed copy. `ONDA_DATA_DIR` sets a different folder. `ONDA_FAKE_MIC` and `ONDA_FAKE_SYSTEM` play a WAV file instead of recording.

Onda is built with [Tauri](https://tauri.app), React, [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and [llama.cpp](https://github.com/ggml-org/llama.cpp).

## License

[MIT](LICENSE)
