# Product

Onda is a desktop app for Windows and macOS that turns speech into text. It does two things: dictation into any app, and notes for meetings.

## Principles

- **Fast enough to not think about it.** Everything that can happen before the key is released does: opening the connection, loading the model, transcribing finished sentences of a long dictation.
- **Never lose words.** A recording is only discarded when the user says so. If cleanup fails or changes too much, Onda uses the plain transcript. If pasting fails, the text can be copied. Meetings are written to disk as they happen.
- **The user decides where the data goes.** Speech recognition, cleanup and summaries can each run locally or through a service. The interface says which one is in use.
- **Cleanup does not rewrite.** It removes filler words and resolves self-corrections. It does not answer questions in the text, add content or change the meaning.

## Parts

| Part | Files |
| :-- | :-- |
| Dictation: hotkeys, recording, streaming, undo | `dictation.rs`, `hotkey.rs`, `audio.rs`, `dsp.rs` |
| Speech recognition and cleanup | `pipeline.rs`, `llm.rs`, `subscription.rs` |
| Local engines and models | `engine.rs`, `models.rs`, `hardware.rs` |
| Meetings | `meeting.rs`, `MeetingsPage.tsx` |
| Dictation bar | `pill.rs`, `PillApp.tsx` |
| Main window | `HubApp.tsx` and the pages next to it |
| Setup | `OnboardingWizard.tsx` |

## Pages

- **Diktate:** history by day, search, cleanup level and language
- **Meetings:** recordings with summary, transcript, notes and questions
- **Wörterbuch:** names and terms that should be spelled correctly
- **Textbausteine:** spoken shortcuts for longer text
- **Schreibstil:** tone per app
- **Einstellungen:** keys, audio, providers, local models, updates
