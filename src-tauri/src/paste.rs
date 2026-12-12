use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::Duration;
use uuid::Uuid;

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Zwischenablage nicht verfügbar: {}", e))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Konnte Text nicht kopieren: {}", e))
}

/// Captures currently highlighted text in the active application for Command Mode:
/// saves the current clipboard text, writes a unique sentinel, simulates `Ctrl+C` (Windows/Linux)
/// or `Cmd+C` (macOS), waits 80 ms, reads the clipboard back, and restores the previous clipboard.
/// Returns `(Some(selected_text), previous_clipboard)` if a selection was copied, or
/// `(None, previous_clipboard)` if nothing was selected.
pub fn capture_selected_text() -> (Option<String>, Option<String>) {
    let Ok(mut clipboard) = Clipboard::new() else {
        return (None, None);
    };

    let previous_clipboard = clipboard.get_text().ok();
    let sentinel = format!("__ONDA_CMD_SEL_{}__", Uuid::new_v4());

    if clipboard.set_text(sentinel.clone()).is_err() {
        return (None, previous_clipboard);
    }

    if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
        // Release stray modifiers that might linger from the command hotkey
        let _ = enigo.key(Key::Shift, Direction::Release);
        let _ = enigo.key(Key::Alt, Direction::Release);

        #[cfg(target_os = "macos")]
        {
            let _ = enigo.key(Key::Control, Direction::Release);
            let _ = enigo.key(Key::Meta, Direction::Press);
            let _ = enigo.key(Key::Unicode('c'), Direction::Click);
            let _ = enigo.key(Key::Meta, Direction::Release);
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = enigo.key(Key::Meta, Direction::Release);
            let _ = enigo.key(Key::Control, Direction::Press);
            let _ = enigo.key(Key::Unicode('c'), Direction::Click);
            let _ = enigo.key(Key::Control, Direction::Release);
        }
    }

    std::thread::sleep(Duration::from_millis(80));

    let after = clipboard.get_text().ok();

    let selected = after.filter(|t| t != &sentinel && !t.trim().is_empty());

    // Always restore previous clipboard (or clear sentinel if clipboard was previously empty)
    if let Some(ref prev) = previous_clipboard {
        let _ = clipboard.set_text(prev.clone());
    } else {
        let _ = clipboard.clear();
    }

    (selected, previous_clipboard)
}

pub fn paste_into_active_app(text: &str, restore_clipboard: bool) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Zwischenablage nicht verfügbar: {}", e))?;

    let previous_text = if restore_clipboard {
        clipboard.get_text().ok()
    } else {
        None
    };

    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Zwischenablage konnte nicht gesetzt werden: {}", e))?;

    // Brief pause so the OS clipboard settles before simulating paste
    std::thread::sleep(Duration::from_millis(45));

    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| format!("Tastatur-Simulation fehlgeschlagen: {}", e))?;

    #[cfg(target_os = "macos")]
    {
        let _ = enigo.key(Key::Meta, Direction::Press);
        let _ = enigo.key(Key::Unicode('v'), Direction::Click);
        let _ = enigo.key(Key::Meta, Direction::Release);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = enigo.key(Key::Control, Direction::Press);
        let _ = enigo.key(Key::Unicode('v'), Direction::Click);
        let _ = enigo.key(Key::Control, Direction::Release);
    }

    if let Some(prev) = previous_text {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(320));
            if let Ok(mut cb) = Clipboard::new() {
                let _ = cb.set_text(prev);
            }
        });
    }

    Ok(())
}
