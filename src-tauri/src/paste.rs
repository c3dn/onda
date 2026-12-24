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

/// What was on the clipboard before Onda borrowed it.
enum Saved {
    Text(String),
    Image(arboard::ImageData<'static>),
    /// Empty, or a format that cannot be read back (files, for example).
    Nothing,
}

impl Saved {
    fn take(clipboard: &mut Clipboard) -> Self {
        if let Ok(text) = clipboard.get_text() {
            return Self::Text(text);
        }
        match clipboard.get_image() {
            Ok(image) => Self::Image(image.to_owned_img()),
            Err(_) => Self::Nothing,
        }
    }

    /// Puts the old content back, unless something else was copied since `ours` was written.
    fn restore(self, clipboard: &mut Clipboard, ours: &str) {
        if clipboard.get_text().ok().as_deref() != Some(ours) {
            return;
        }
        let _ = match self {
            Self::Text(text) => clipboard.set_text(text),
            Self::Image(image) => clipboard.set_image(image),
            Self::Nothing => Ok(()),
        };
    }
}

/// Opens the clipboard, waiting briefly when another program is holding it.
fn open_clipboard() -> Result<Clipboard, String> {
    retry(Clipboard::new).map_err(|e| format!("Zwischenablage nicht verfügbar: {e}"))
}

fn retry<T, E>(mut action: impl FnMut() -> Result<T, E>) -> Result<T, E> {
    for _ in 0..8 {
        if let Ok(v) = action() {
            return Ok(v);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    action()
}

/// Waits until the user has let go of Ctrl, Alt, Shift and Win.
///
/// A dictation can be finished before the hotkey is fully released. Ctrl+V sent at that moment
/// arrives as Ctrl+Alt+V, and nothing is pasted.
#[cfg(target_os = "windows")]
fn wait_for_released_modifiers() {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    const MODIFIERS: [i32; 5] = [0x10, 0x11, 0x12, 0x5B, 0x5C];
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_millis(1500) {
        let held = MODIFIERS
            .iter()
            .any(|&vk| unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 });
        if !held {
            return;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    // Still held: let go on the user's behalf, or the shortcut would mean something else.
    if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
        for key in [Key::Shift, Key::Alt, Key::Control, Key::Meta] {
            let _ = enigo.key(key, Direction::Release);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn wait_for_released_modifiers() {}

/// Presses the platform's shortcut for copy or paste.
fn press_shortcut(letter: char) -> Result<(), String> {
    let fail = |e: enigo::InputError| format!("Tastendruck fehlgeschlagen: {e}");
    let mut enigo = Enigo::new(&Settings::default())
        .map_err(|e| format!("Tastatur-Simulation fehlgeschlagen: {e}"))?;
    // On Windows `wait_for_released_modifiers` has taken care of this; there, a lone Alt key-up
    // would open the menu of some programs.
    if !cfg!(target_os = "windows") {
        for key in [Key::Shift, Key::Alt] {
            let _ = enigo.key(key, Direction::Release);
        }
    }
    let main = if cfg!(target_os = "macos") {
        let _ = enigo.key(Key::Control, Direction::Release);
        Key::Meta
    } else {
        Key::Control
    };
    // Virtual key codes on Windows: a letter typed as Unicode does not trigger shortcuts on every
    // keyboard layout.
    #[cfg(target_os = "windows")]
    let letter = Key::Other(letter.to_ascii_uppercase() as u32);
    #[cfg(not(target_os = "windows"))]
    let letter = Key::Unicode(letter);

    enigo.key(main, Direction::Press).map_err(fail)?;
    let result = enigo.key(letter, Direction::Click).map_err(fail);
    enigo.key(main, Direction::Release).map_err(fail)?;
    result
}

/// Copies the text that is selected in the active application, for the command mode. The clipboard
/// is left as it was.
pub fn capture_selected_text() -> Option<String> {
    if !check_accessibility_permission() {
        return None;
    }
    let mut clipboard = open_clipboard().ok()?;
    let saved = Saved::take(&mut clipboard);
    let sentinel = format!("__ONDA_CMD_SEL_{}__", Uuid::new_v4());
    retry(|| clipboard.set_text(sentinel.clone())).ok()?;

    wait_for_released_modifiers();
    let pressed = press_shortcut('c').is_ok();

    // Slow programs need a while to answer, fast ones should not have to wait.
    let mut selected = None;
    let started = std::time::Instant::now();
    while pressed && started.elapsed() < Duration::from_millis(400) {
        std::thread::sleep(Duration::from_millis(15));
        match clipboard.get_text() {
            Ok(text) if text != sentinel => {
                selected = Some(text);
                break;
            }
            _ => {}
        }
    }
    let current = selected.clone().unwrap_or(sentinel);
    match saved {
        Saved::Nothing => {
            let _ = clipboard.clear();
        }
        saved => saved.restore(&mut clipboard, &current),
    }
    selected.filter(|t| !t.trim().is_empty())
}

/// Pastes `text` into the active application. On failure the text stays on the clipboard, so the
/// user can still paste it by hand.
pub fn paste_into_active_app(text: &str, restore_clipboard: bool) -> Result<(), String> {
    let mut clipboard = open_clipboard()?;
    let saved = restore_clipboard.then(|| Saved::take(&mut clipboard));
    retry(|| clipboard.set_text(text.to_string()))
        .map_err(|e| format!("Zwischenablage konnte nicht gesetzt werden: {e}"))?;

    #[cfg(target_os = "macos")]
    if !macos_ax::is_trusted() {
        macos_ax::prompt_once_if_untrusted();
        return Err(
            "Onda darf noch nicht einfügen. Der Text liegt in der Zwischenablage (⌘V). Erlaube Onda unter Systemeinstellungen → Datenschutz & Sicherheit → Bedienungshilfen."
                .to_string(),
        );
    }

    wait_for_released_modifiers();
    // Brief pause so the OS clipboard settles before simulating paste
    std::thread::sleep(Duration::from_millis(30));
    press_shortcut('v')?;

    if let Some(saved) = saved {
        let ours = text.to_string();
        std::thread::spawn(move || {
            // Programs read the clipboard some time after Ctrl+V. Restoring too early would make a
            // busy one paste the old content.
            std::thread::sleep(Duration::from_millis(700));
            if let Ok(mut cb) = open_clipboard() {
                saved.restore(&mut cb, &ours);
            }
        });
    }
    Ok(())
}
