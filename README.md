<p align="center">
  <img src="docs/logo.png" width="76" height="76" alt="Onda app icon" />
</p>

<h1 align="center">Onda</h1>

<p align="center">
  Voice dictation and meeting notes for Windows and macOS.<br />
  Runs on your own GPU, through OpenRouter, or a mix of both.
</p>

<p align="center">
  <a href="https://github.com/c3dn/onda/releases/latest">Download</a>
  &nbsp;&middot;&nbsp;
  <a href="#dictation">Dictation</a>
  &nbsp;&middot;&nbsp;
  <a href="#meeting-notes">Meeting notes</a>
  &nbsp;&middot;&nbsp;
  <a href="#models">Models</a>
  &nbsp;&middot;&nbsp;
  <a href="#privacy">Privacy</a>
  &nbsp;&middot;&nbsp;
  <a href="#building-from-source">Build from source</a>
</p>

<p align="center">
  <img src="docs/screenshots/dictations.png" alt="List of past dictations, grouped by day" width="860" />
</p>

Hold a key, speak, let go. Onda transcribes what you said, removes filler words and false starts, and pastes the text into the app you are using. It can also record a whole meeting and write a summary with decisions and next steps.

The app's interface is currently in German. Dictation works in many languages, see [Models](#models).

## Dictation

- **Hold or tap.** Hold the key while you speak, or double-tap it to talk hands-free. You can record any shortcut you like, including single modifier keys and mouse buttons 4 and 5.
- **Cleanup.** Choose between verbatim, light and polished. Self-corrections are resolved: "on Tuesday, no wait, Wednesday" becomes "on Wednesday". The original transcript is kept, and you can switch back to it at any time.
- **Commands.** Select text in any app, hold the command key and say what should happen, for example "shorter" or "translate to English".
- **Dictionary and snippets.** Teach Onda names and technical terms, and expand spoken shortcuts into longer text.
- **Writing style per app.** Set a different tone for your mail client, chat or editor.
- **The bar.** A small strip at the edge of the screen shows whether Onda is listening. Click it to start, drag it to move it. If a paste fails, the text is still there to copy, and you can undo a cancelled recording.

<p align="center">
  <img src="docs/screenshots/bar.png" alt="The dictation bar: resting, recording hands-free, working, command mode, cancelled, done" width="860" />
</p>

## Meeting notes

Onda records your microphone and the sound your computer plays as two separate tracks, so it works with any call app and needs no bot in the call. The transcript appears while people are still talking. When you stop, you get:

- a short summary and the main points by topic
- decisions, next steps with owner and due date, and open questions
- the full transcript with timestamps, split into you and everyone else

You can add your own notes during the meeting, ask questions about it afterwards, and copy everything as Markdown. If the app is closed or crashes during a meeting, the recording stays on disk and can be finished later.

On macOS, only the microphone is recorded for now. Tell people before you record them. In many countries you need their consent.

<p align="center">
  <img src="docs/screenshots/meeting.png" alt="Meeting summary with next steps and decisions" width="860" />
</p>

## Models

Speech recognition and cleanup are configured separately, so you can combine local and hosted models.

| | Speech recognition | Cleanup and summaries |
| :-- | :-- | :-- |
| **Local** | Cohere Transcribe 2, Qwen3-ASR, Whisper | Qwen3.5, Gemma 4, Qwen3 |
| **OpenRouter** | Voxtral Mini 3.1, Voxtral Small 3.1 | Mistral 5 Nano, Mistral 5 Flash and others |
| **Other** | Groq (Whisper) | Your own Claude Code or Codex login, or simple rules without a model |

Onda looks at your graphics card and suggests models that fit. Local models are downloaded from within the app. Text models are unloaded after a few idle minutes to free up video memory.

Results from our own small test with 60 German sentences from the FLEURS dataset and 12 synthetic sentences that mix German and English. Lower is better.

| Model | Word error rate, German | Word error rate, mixed | Video memory | Languages |
| :-- | --: | --: | --: | --: |
| Voxtral Mini 3.1 (OpenRouter) | 3.1 % | 5.5 % | none | 54 |
| Cohere Transcribe 2 (Q8) | 3.4 % | 6.8 % | 3.0 GB | 14 |
| Qwen3-ASR 1.7B (Q8) | 4.4 % | 6.1 % | about 4.5 GB | 30 |
| Cohere Transcribe 2 Nano (Q8) | 4.5 % | 8.6 % | 1.2 GB | 14 |
| Whisper Large v3 Turbo (Q8) | 4.6 % | 11.0 % | about 3 GB | 99 |
| Whisper Large v3 (Q5) | 5.3 % | 9.8 % | about 3.5 GB | 99 |

With so few sentences, differences of a few tenths of a percent mean little.

Using a Claude or ChatGPT subscription goes through the command line tool you are already signed in to. It is off by default. Check the terms of your plan before you rely on it.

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
