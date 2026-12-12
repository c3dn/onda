use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::Duration;
use uuid::Uuid;

#[cfg(target_os = "macos")]
mod macos_ax {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};

    type CFTypeRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFBooleanRef = *const c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        static kAXTrustedCheckOptionPrompt: CFStringRef;
        fn AXIsProcessTrusted() -> u8;
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CFBooleanRef;
        static kCFTypeDictionaryKeyCallBacks: u8;
        static kCFTypeDictionaryValueCallBacks: u8;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFRelease(cf: CFTypeRef);
    }

    static PROMPTED_ONCE: AtomicBool = AtomicBool::new(false);

    pub fn is_trusted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    pub fn request_permission(open_settings: bool) -> bool {
        let trusted = unsafe {
            let keys = [kAXTrustedCheckOptionPrompt as CFTypeRef];
            let values = [kCFBooleanTrue as CFTypeRef];
            let dict = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks) as *const c_void,
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks) as *const c_void,
            );
            let res = AXIsProcessTrustedWithOptions(dict) != 0;
            if !dict.is_null() {
                CFRelease(dict);
            }
            res
        };

        if !trusted && open_settings {
            let _ = std::process::Command::new("open")
                .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
                .spawn();
        }
        trusted
    }

    pub fn prompt_once_if_untrusted() {
        if !is_trusted() && !PROMPTED_ONCE.swap(true, Ordering::SeqCst) {
            let _ = request_permission(false);
        }
    }
}

/// Returns true when the app is permitted to synthesize paste keystrokes (`Cmd+V` / `Ctrl+V`).
/// Always true on Windows/Linux; checks macOS Accessibility (`AXIsProcessTrusted`) on macOS.
pub fn check_accessibility_permission() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_ax::is_trusted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Triggers the native macOS Accessibility prompt and optionally opens System Settings → Privacy & Security → Accessibility.
pub fn request_accessibility_permission(open_settings: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_ax::request_permission(open_settings)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = open_settings;
        true
    }
}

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
    if !check_accessibility_permission() {
        return (None, None);
    }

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

    #[cfg(target_os = "macos")]
    if !macos_ax::is_trusted() {
        // Keep the dictated text safely on the clipboard so the user can still Cmd+V manually,
        // and trigger the native macOS Accessibility dialog once so they can grant permission.
        clipboard
            .set_text(text.to_string())
            .map_err(|e| format!("Zwischenablage konnte nicht gesetzt werden: {}", e))?;
        macos_ax::prompt_once_if_untrusted();
        return Err(
            "macOS Bedienhilfen-Berechtigung fehlt — Text wurde in die Zwischenablage kopiert (⌘V). Bitte Onda unter Systemeinstellungen → Datenschutz & Sicherheit → Bedienhilfen aktivieren."
                .to_string(),
        );
    }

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
        let _ = enigo.key(Key::Shift, Direction::Release);
        let _ = enigo.key(Key::Alt, Direction::Release);
        let _ = enigo.key(Key::Control, Direction::Release);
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
