use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::Duration;

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Zwischenablage nicht verfügbar: {}", e))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Konnte Text nicht kopieren: {}", e))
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
