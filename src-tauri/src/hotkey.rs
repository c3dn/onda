use crate::types::OndaConfig;
use std::sync::atomic::AtomicBool;
#[cfg(target_os = "windows")]
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

#[cfg(not(target_os = "windows"))]
use std::str::FromStr;
#[cfg(not(target_os = "windows"))]
use tauri_plugin_global_shortcut::Shortcut;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyKind {
    Dictation,
    Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub enum HotkeyEdge {
    Pressed,
    Released,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub struct ParsedHotkey {
    /// Each inner vec holds acceptable Win32 VK codes for one token (OR inside, AND across groups).
    pub vk_groups: Vec<Vec<i32>>,
    /// True when every token in the hotkey is a modifier key (e.g. `ControlRight`, `Control+Super`).
    pub is_modifier_only: bool,
}

// Win32 Virtual-Key constants (defined platform-independently so parser & unit tests work everywhere)
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_XBUTTON1: i32 = 0x05;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_XBUTTON2: i32 = 0x06;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_BACK: i32 = 0x08;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_TAB: i32 = 0x09;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_RETURN: i32 = 0x0D;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_PAUSE: i32 = 0x13;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_CAPITAL: i32 = 0x14;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_ESCAPE: i32 = 0x1B;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_SPACE: i32 = 0x20;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_PRIOR: i32 = 0x21;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_NEXT: i32 = 0x22;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_END: i32 = 0x23;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_HOME: i32 = 0x24;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_LEFT: i32 = 0x25;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_UP: i32 = 0x26;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_RIGHT: i32 = 0x27;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_DOWN: i32 = 0x28;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_SNAPSHOT: i32 = 0x2C;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_INSERT: i32 = 0x2D;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_DELETE: i32 = 0x2E;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_LWIN: i32 = 0x5B;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_RWIN: i32 = 0x5C;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_NUMLOCK: i32 = 0x90;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_SCROLL: i32 = 0x91;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_LSHIFT: i32 = 0xA0;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_RSHIFT: i32 = 0xA1;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_LCONTROL: i32 = 0xA2;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_RCONTROL: i32 = 0xA3;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_LMENU: i32 = 0xA4;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_RMENU: i32 = 0xA5;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_1: i32 = 0xBA; // ;:
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_PLUS: i32 = 0xBB; // =+
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_COMMA: i32 = 0xBC; // ,<
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_MINUS: i32 = 0xBD; // -_
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_PERIOD: i32 = 0xBE; // .>
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_2: i32 = 0xBF; // /?
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_3: i32 = 0xC0; // `~
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_4: i32 = 0xDB; // [{
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_5: i32 = 0xDC; // \|
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_6: i32 = 0xDD; // ]}
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const VK_OEM_7: i32 = 0xDE; // '"

#[cfg(target_os = "windows")]
const ALL_MODIFIER_VKS: [i32; 8] = [
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LMENU,
    VK_RMENU,
    VK_LWIN,
    VK_RWIN,
];

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn is_modifier_vk(vk: i32) -> bool {
    matches!(
        vk,
        VK_LSHIFT
            | VK_RSHIFT
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn token_to_vks(token: &str) -> Option<Vec<i32>> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }

    match trimmed.to_ascii_lowercase().as_str() {
        // Generic modifiers
        "control" | "ctrl" => Some(vec![VK_LCONTROL, VK_RCONTROL]),
        "alt" | "option" | "opt" => Some(vec![VK_LMENU, VK_RMENU]),
        "shift" => Some(vec![VK_LSHIFT, VK_RSHIFT]),
        "super" | "meta" | "command" | "cmd" | "win" | "commandorcontrol" => {
            Some(vec![VK_LWIN, VK_RWIN])
        }

        // Sided modifiers
        "controlleft" | "ctrlleft" | "lcontrol" | "lctrl" => Some(vec![VK_LCONTROL]),
        "controlright" | "ctrlright" | "rcontrol" | "rctrl" => Some(vec![VK_RCONTROL]),
        "altleft" | "optionleft" | "lalt" => Some(vec![VK_LMENU]),
        "altright" | "optionright" | "ralt" | "altgr" => Some(vec![VK_RMENU]),
        "shiftleft" | "lshift" => Some(vec![VK_LSHIFT]),
        "shiftright" | "rshift" => Some(vec![VK_RSHIFT]),
        "superleft" | "metaleft" | "commandleft" | "lwin" => Some(vec![VK_LWIN]),
        "superright" | "metaright" | "commandright" | "rwin" => Some(vec![VK_RWIN]),

        // Mouse side buttons
        "mouse4" | "xbutton1" | "mouseback" => Some(vec![VK_XBUTTON1]),
        "mouse5" | "xbutton2" | "mouseforward" => Some(vec![VK_XBUTTON2]),

        // Special keys
        "capslock" | "caps" => Some(vec![VK_CAPITAL]),
        "space" | "spacebar" => Some(vec![VK_SPACE]),
        "tab" => Some(vec![VK_TAB]),
        "enter" | "return" => Some(vec![VK_RETURN]),
        "escape" | "esc" => Some(vec![VK_ESCAPE]),
        "backspace" => Some(vec![VK_BACK]),
        "insert" | "ins" => Some(vec![VK_INSERT]),
        "delete" | "del" => Some(vec![VK_DELETE]),
        "home" => Some(vec![VK_HOME]),
        "end" => Some(vec![VK_END]),
        "pageup" | "pgup" => Some(vec![VK_PRIOR]),
        "pagedown" | "pgdn" => Some(vec![VK_NEXT]),
        "pause" => Some(vec![VK_PAUSE]),
        "printscreen" | "prtsc" => Some(vec![VK_SNAPSHOT]),
        "scrolllock" => Some(vec![VK_SCROLL]),
        "numlock" => Some(vec![VK_NUMLOCK]),
        "arrowleft" | "left" => Some(vec![VK_LEFT]),
        "arrowup" | "up" => Some(vec![VK_UP]),
        "arrowright" | "right" => Some(vec![VK_RIGHT]),
        "arrowdown" | "down" => Some(vec![VK_DOWN]),

        // Punctuation / OEM keys
        "semicolon" | ";" => Some(vec![VK_OEM_1]),
        "equal" | "=" => Some(vec![VK_OEM_PLUS]),
        "comma" | "," => Some(vec![VK_OEM_COMMA]),
        "minus" | "-" => Some(vec![VK_OEM_MINUS]),
        "period" | "." => Some(vec![VK_OEM_PERIOD]),
        "slash" | "/" => Some(vec![VK_OEM_2]),
        "backquote" | "`" => Some(vec![VK_OEM_3]),
        "bracketleft" | "[" => Some(vec![VK_OEM_4]),
        "backslash" | "\\" => Some(vec![VK_OEM_5]),
        "bracketright" | "]" => Some(vec![VK_OEM_6]),
        "quote" | "'" => Some(vec![VK_OEM_7]),

        other => {
            // F1..F24
            if let Some(rest) = other.strip_prefix('f') {
                if let Ok(num) = rest.parse::<i32>() {
                    if (1..=24).contains(&num) {
                        return Some(vec![0x70 + (num - 1)]);
                    }
                }
            }

            // KeyA..KeyZ or single ASCII letter A..Z
            let letter_str = other.strip_prefix("key").unwrap_or(other);
            if letter_str.len() == 1 {
                let b = letter_str.as_bytes()[0];
                if b.is_ascii_alphabetic() {
                    return Some(vec![b.to_ascii_uppercase() as i32]);
                }
                if b.is_ascii_digit() {
                    return Some(vec![b as i32]);
                }
            }

            // Digit0..Digit9
            if let Some(rest) = other.strip_prefix("digit") {
                if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
                    return Some(vec![rest.as_bytes()[0] as i32]);
                }
            }

            // Numpad0..Numpad9
            if let Some(rest) = other.strip_prefix("numpad") {
                if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
                    let digit = (rest.as_bytes()[0] - b'0') as i32;
                    return Some(vec![0x60 + digit]);
                }
            }

            None
        }
    }
}

/// Parses a canonical hotkey string (e.g. `"ControlRight"`, `"Control+Super"`,
/// `"Control+Shift+Space"`, `"Mouse4"`, `"Alt+Space"`, `"F9"`) into Win32 VK groups.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn parse_hotkey_vks(hotkey: &str) -> Option<ParsedHotkey> {
    let trimmed = hotkey.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut vk_groups: Vec<Vec<i32>> = Vec::new();
    for raw_token in trimmed.split('+') {
        let vks = token_to_vks(raw_token)?;
        if !vk_groups.contains(&vks) {
            vk_groups.push(vks);
        }
    }

    if vk_groups.is_empty() {
        return None;
    }

    let is_modifier_only = vk_groups
        .iter()
        .all(|group| group.iter().all(|&vk| is_modifier_vk(vk)));

    Some(ParsedHotkey {
        vk_groups,
        is_modifier_only,
    })
}

/// Maps canonical hotkey names (e.g. `"Control+Space"`, `"Super+Shift+K"`) to
/// `tauri-plugin-global-shortcut` strings (`"Ctrl+Space"`, `"Command+Shift+K"`).
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub fn to_tauri_shortcut_string(canonical: &str) -> String {
    canonical
        .split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|token| match token.to_ascii_lowercase().as_str() {
            "control" | "ctrl" | "controlleft" | "controlright" => "Ctrl".to_string(),
            "alt" | "option" | "opt" | "altleft" | "altright" => "Alt".to_string(),
            "shift" | "shiftleft" | "shiftright" => "Shift".to_string(),
            "super" | "meta" | "command" | "cmd" | "win" | "superleft" | "superright"
            | "metaleft" | "metaright" => "Command".to_string(),
            "space" | "spacebar" => "Space".to_string(),
            "tab" => "Tab".to_string(),
            "enter" | "return" => "Enter".to_string(),
            "escape" | "esc" => "Escape".to_string(),
            "capslock" | "caps" => "CapsLock".to_string(),
            other => {
                if let Some(rest) = other.strip_prefix("key") {
                    if rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphabetic() {
                        return rest.to_ascii_uppercase();
                    }
                }
                if let Some(rest) = other.strip_prefix("digit") {
                    if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
                        return rest.to_string();
                    }
                }
                if other.len() == 1 && other.as_bytes()[0].is_ascii_alphabetic() {
                    return other.to_ascii_uppercase();
                }
                if let Some(rest) = other.strip_prefix('f') {
                    if let Ok(num) = rest.parse::<u8>() {
                        if (1..=24).contains(&num) {
                            return format!("F{}", num);
                        }
                    }
                }
                token.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(target_os = "windows")]
#[derive(Default, Clone)]
struct WindowsBindings {
    dictation: Option<ParsedHotkey>,
    command: Option<ParsedHotkey>,
}

#[cfg(not(target_os = "windows"))]
#[derive(Default, Clone)]
struct NonWindowsBindings {
    dictation: Option<Shortcut>,
    command: Option<Shortcut>,
}

pub struct HotkeyManager {
    #[cfg(target_os = "windows")]
    bindings: Arc<Mutex<WindowsBindings>>,
    #[cfg(not(target_os = "windows"))]
    bindings: Arc<Mutex<NonWindowsBindings>>,
    #[cfg(target_os = "windows")]
    paused: Arc<AtomicBool>,
}

impl HotkeyManager {
    pub fn new(paused: Arc<AtomicBool>) -> Self {
        #[cfg(not(target_os = "windows"))]
        let _ = paused;

        Self {
            bindings: Arc::new(Mutex::new(Default::default())),
            #[cfg(target_os = "windows")]
            paused,
        }
    }

    pub fn update_bindings(&self, app: &AppHandle, config: &OndaConfig) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            // Never double-register hotkeys in tauri-plugin-global-shortcut on Windows;
            // our native Win32 GetAsyncKeyState listener handles every key cleanly.
            let _ = app.global_shortcut().unregister_all();

            let dictation = if config.hotkey.trim().is_empty() {
                None
            } else {
                Some(parse_hotkey_vks(&config.hotkey).ok_or_else(|| {
                    format!("Ungültiger Diktat-Hotkey: '{}'", config.hotkey)
                })?)
            };

            let command = if config.command_mode_enabled && !config.command_hotkey.trim().is_empty()
            {
                let parsed = parse_hotkey_vks(&config.command_hotkey).ok_or_else(|| {
                    format!("Ungültiger Command-Hotkey: '{}'", config.command_hotkey)
                })?;
                if dictation.as_ref() == Some(&parsed) {
                    None
                } else {
                    Some(parsed)
                }
            } else {
                None
            };

            let mut guard = self.bindings.lock().unwrap();
            guard.dictation = dictation;
            guard.command = command;
            Ok(())
        }

        #[cfg(not(target_os = "windows"))]
        {
            let gs = app.global_shortcut();
            let _ = gs.unregister_all();

            let mut next = NonWindowsBindings::default();

            if !config.hotkey.trim().is_empty() {
                let mapped = to_tauri_shortcut_string(&config.hotkey);
                let shortcut = Shortcut::from_str(&mapped).map_err(|e| {
                    format!("Hotkey '{}' konnte nicht geparst werden: {}", mapped, e)
                })?;
                gs.register(shortcut).map_err(|e| {
                    format!("Hotkey '{}' konnte nicht registriert werden: {}", mapped, e)
                })?;
                next.dictation = Some(shortcut);
            }

            if config.command_mode_enabled && !config.command_hotkey.trim().is_empty() {
                let mapped = to_tauri_shortcut_string(&config.command_hotkey);
                if let Ok(cmd_shortcut) = Shortcut::from_str(&mapped) {
                    if next.dictation != Some(cmd_shortcut) {
                        // Best-effort registration for command hotkey so dictation never breaks
                        if gs.register(cmd_shortcut).is_ok() {
                            next.command = Some(cmd_shortcut);
                        }
                    }
                }
            }

            *self.bindings.lock().unwrap() = next;
            Ok(())
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn resolve_shortcut(&self, shortcut: &Shortcut) -> Option<HotkeyKind> {
        let guard = self.bindings.lock().unwrap();
        if guard.dictation.as_ref() == Some(shortcut) {
            Some(HotkeyKind::Dictation)
        } else if guard.command.as_ref() == Some(shortcut) {
            Some(HotkeyKind::Command)
        } else {
            None
        }
    }

    #[cfg(target_os = "windows")]
    pub fn start_listener<F>(&self, on_event: F)
    where
        F: Fn(HotkeyKind, HotkeyEdge) + Send + 'static,
    {
        let bindings = self.bindings.clone();
        let paused = self.paused.clone();

        std::thread::Builder::new()
            .name("onda-hotkey".into())
            .spawn(move || {
                win32_poll_loop(bindings, paused, on_event);
            })
            .expect("Failed to spawn Windows hotkey listener thread");
    }

    #[cfg(not(target_os = "windows"))]
    pub fn start_listener<F>(&self, _on_event: F)
    where
        F: Fn(HotkeyKind, HotkeyEdge) + Send + 'static,
    {
        // Driven by tauri-plugin-global-shortcut on macOS / Linux
    }
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
}

#[cfg(target_os = "windows")]
#[inline]
fn is_vk_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

#[cfg(target_os = "windows")]
fn all_groups_down(hotkey: &ParsedHotkey) -> bool {
    hotkey
        .vk_groups
        .iter()
        .all(|group| group.iter().any(|&vk| is_vk_down(vk)))
}

#[cfg(target_os = "windows")]
fn hotkey_contains_vk(hotkey: &ParsedHotkey, vk: i32) -> bool {
    hotkey.vk_groups.iter().any(|g| g.contains(&vk))
}

#[cfg(target_os = "windows")]
fn has_disallowed_extra_modifier(hotkey: &ParsedHotkey) -> bool {
    // On German/European Windows layouts, AltGr (VK_RMENU) also reports VK_LCONTROL as pressed.
    let altgr_allows_lctrl = hotkey_contains_vk(hotkey, VK_RMENU);

    for &mod_vk in &ALL_MODIFIER_VKS {
        if !is_vk_down(mod_vk) {
            continue;
        }
        if hotkey_contains_vk(hotkey, mod_vk) {
            continue;
        }
        if altgr_allows_lctrl && mod_vk == VK_LCONTROL {
            continue;
        }
        return true;
    }
    false
}

#[cfg(target_os = "windows")]
fn has_unrelated_non_modifier_down(hotkey: &ParsedHotkey) -> bool {
    // Check A..Z, 0..9, F1..F12, Space, Enter, Tab, Backspace, Escape, navigation, OEM, Mouse4/5, CapsLock
    for vk in 0x41..=0x5A {
        if !hotkey_contains_vk(hotkey, vk) && is_vk_down(vk) {
            return true;
        }
    }
    for vk in 0x30..=0x39 {
        if !hotkey_contains_vk(hotkey, vk) && is_vk_down(vk) {
            return true;
        }
    }
    for vk in 0x70..=0x7B {
        if !hotkey_contains_vk(hotkey, vk) && is_vk_down(vk) {
            return true;
        }
    }
    const EXTRA_KEYS: &[i32] = &[
        VK_XBUTTON1,
        VK_XBUTTON2,
        VK_BACK,
        VK_TAB,
        VK_RETURN,
        VK_CAPITAL,
        VK_ESCAPE,
        VK_SPACE,
        VK_PRIOR,
        VK_NEXT,
        VK_END,
        VK_HOME,
        VK_LEFT,
        VK_UP,
        VK_RIGHT,
        VK_DOWN,
        VK_INSERT,
        VK_DELETE,
        VK_OEM_1,
        VK_OEM_PLUS,
        VK_OEM_COMMA,
        VK_OEM_MINUS,
        VK_OEM_PERIOD,
        VK_OEM_2,
        VK_OEM_3,
        VK_OEM_4,
        VK_OEM_5,
        VK_OEM_6,
        VK_OEM_7,
    ];
    for &vk in EXTRA_KEYS {
        if !hotkey_contains_vk(hotkey, vk) && is_vk_down(vk) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn is_hotkey_strictly_matched(hotkey: &ParsedHotkey) -> bool {
    if !all_groups_down(hotkey) || has_disallowed_extra_modifier(hotkey) {
        return false;
    }
    if hotkey.is_modifier_only && has_unrelated_non_modifier_down(hotkey) {
        return false;
    }
    true
}

#[cfg(target_os = "windows")]
fn win32_poll_loop<F>(
    bindings: Arc<Mutex<WindowsBindings>>,
    paused: Arc<AtomicBool>,
    on_event: F,
) where
    F: Fn(HotkeyKind, HotkeyEdge) + Send + 'static,
{
    use std::time::Duration;

    let mut active: Option<HotkeyKind> = None;
    let mut wait_clear = false;

    loop {
        std::thread::sleep(Duration::from_millis(12));

        let current = bindings.lock().unwrap().clone();

        if paused.load(Ordering::Relaxed) {
            active = None;
            wait_clear = true;
            continue;
        }

        let dict_match = current
            .dictation
            .as_ref()
            .map(is_hotkey_strictly_matched)
            .unwrap_or(false);
        let cmd_match = current
            .command
            .as_ref()
            .map(is_hotkey_strictly_matched)
            .unwrap_or(false);

        if wait_clear {
            let dict_raw = current
                .dictation
                .as_ref()
                .map(all_groups_down)
                .unwrap_or(false);
            let cmd_raw = current
                .command
                .as_ref()
                .map(all_groups_down)
                .unwrap_or(false);
            if !dict_raw && !cmd_raw {
                wait_clear = false;
            }
            continue;
        }

        match active {
            Some(kind) => {
                let bound = match kind {
                    HotkeyKind::Dictation => current.dictation.as_ref(),
                    HotkeyKind::Command => current.command.as_ref(),
                };

                let Some(hk) = bound else {
                    active = None;
                    continue;
                };

                // If a modifier-only hotkey (like ControlRight or Control+Super) is held
                // and the user presses an unrelated key (e.g. Ctrl+C or Ctrl+Win+Left),
                // cancel cleanly and wait for release.
                if hk.is_modifier_only
                    && (has_unrelated_non_modifier_down(hk) || has_disallowed_extra_modifier(hk))
                {
                    active = None;
                    wait_clear = true;
                    on_event(kind, HotkeyEdge::Cancelled);
                    continue;
                }

                if !all_groups_down(hk) {
                    active = None;
                    // If releasing a modifier from a multi-modifier chord (e.g. Shift from
                    // Control+Shift+Space) momentarily leaves another binding down, latch
                    // until all keys clear so we never spuriously fire the other hotkey.
                    let other_raw_down = match kind {
                        HotkeyKind::Dictation => current
                            .command
                            .as_ref()
                            .map(all_groups_down)
                            .unwrap_or(false),
                        HotkeyKind::Command => current
                            .dictation
                            .as_ref()
                            .map(all_groups_down)
                            .unwrap_or(false),
                    };
                    if other_raw_down {
                        wait_clear = true;
                    }
                    on_event(kind, HotkeyEdge::Released);
                }
            }
            None => {
                // Prefer the binding with more key tokens when evaluating priority
                let chosen = match (dict_match, cmd_match) {
                    (true, true) => {
                        let d_len = current
                            .dictation
                            .as_ref()
                            .map(|h| h.vk_groups.len())
                            .unwrap_or(0);
                        let c_len = current
                            .command
                            .as_ref()
                            .map(|h| h.vk_groups.len())
                            .unwrap_or(0);
                        if c_len > d_len {
                            Some(HotkeyKind::Command)
                        } else {
                            Some(HotkeyKind::Dictation)
                        }
                    }
                    (true, false) => Some(HotkeyKind::Dictation),
                    (false, true) => Some(HotkeyKind::Command),
                    (false, false) => None,
                };

                if let Some(kind) = chosen {
                    active = Some(kind);
                    on_event(kind, HotkeyEdge::Pressed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_modifiers_and_mouse_buttons() {
        let rc = parse_hotkey_vks("ControlRight").expect("ControlRight must parse");
        assert_eq!(rc.vk_groups, vec![vec![VK_RCONTROL]]);
        assert!(rc.is_modifier_only);

        let lc = parse_hotkey_vks("ControlLeft").expect("ControlLeft must parse");
        assert_eq!(lc.vk_groups, vec![vec![VK_LCONTROL]]);
        assert!(lc.is_modifier_only);

        let ra = parse_hotkey_vks("AltRight").expect("AltRight must parse");
        assert_eq!(ra.vk_groups, vec![vec![VK_RMENU]]);
        assert!(ra.is_modifier_only);

        let caps = parse_hotkey_vks("CapsLock").expect("CapsLock must parse");
        assert_eq!(caps.vk_groups, vec![vec![VK_CAPITAL]]);
        assert!(!caps.is_modifier_only);

        let m4 = parse_hotkey_vks("Mouse4").expect("Mouse4 must parse");
        assert_eq!(m4.vk_groups, vec![vec![VK_XBUTTON1]]);
        assert!(!m4.is_modifier_only);

        let m5 = parse_hotkey_vks("Mouse5").expect("Mouse5 must parse");
        assert_eq!(m5.vk_groups, vec![vec![VK_XBUTTON2]]);
        assert!(!m5.is_modifier_only);
    }

    #[test]
    fn parses_modifier_only_and_standard_combos() {
        let cs = parse_hotkey_vks("Control+Super").expect("Control+Super must parse");
        assert_eq!(
            cs.vk_groups,
            vec![vec![VK_LCONTROL, VK_RCONTROL], vec![VK_LWIN, VK_RWIN]]
        );
        assert!(cs.is_modifier_only);

        let cmd = parse_hotkey_vks("Control+Shift+Space").expect("Control+Shift+Space must parse");
        assert_eq!(
            cmd.vk_groups,
            vec![
                vec![VK_LCONTROL, VK_RCONTROL],
                vec![VK_LSHIFT, VK_RSHIFT],
                vec![VK_SPACE]
            ]
        );
        assert!(!cmd.is_modifier_only);

        let f9 = parse_hotkey_vks("F9").expect("F9 must parse");
        assert_eq!(f9.vk_groups, vec![vec![0x78]]);
        assert!(!f9.is_modifier_only);

        let combo = parse_hotkey_vks("Control+Alt+D").expect("Control+Alt+D must parse");
        assert_eq!(
            combo.vk_groups,
            vec![
                vec![VK_LCONTROL, VK_RCONTROL],
                vec![VK_LMENU, VK_RMENU],
                vec![0x44]
            ]
        );
        assert!(!combo.is_modifier_only);
    }

    #[test]
    fn rejects_empty_or_unknown_tokens() {
        assert!(parse_hotkey_vks("").is_none());
        assert!(parse_hotkey_vks("   ").is_none());
        assert!(parse_hotkey_vks("Control+UnknownKey99").is_none());
    }

    #[test]
    fn maps_canonical_names_to_tauri_shortcut_strings() {
        use std::str::FromStr;
        use tauri_plugin_global_shortcut::Shortcut;

        let cases = [
            ("Control+Space", "Ctrl+Space"),
            ("Control+Shift+Space", "Ctrl+Shift+Space"),
            ("Super+Shift+K", "Command+Shift+K"),
            ("Alt+Space", "Alt+Space"),
            ("Control+Alt+D", "Ctrl+Alt+D"),
        ];
        for (input, expected) in cases {
            let mapped = to_tauri_shortcut_string(input);
            assert_eq!(mapped, expected);
            assert!(
                Shortcut::from_str(&mapped).is_ok(),
                "mapped shortcut '{}' must parse via tauri-plugin-global-shortcut",
                mapped
            );
        }
    }
}
