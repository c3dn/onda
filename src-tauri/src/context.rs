use crate::types::{AppTone, OndaConfig};

/// Detects the executable/application name of the currently focused foreground window.
/// - Windows: pure Win32 FFI (`user32` + `kernel32`), zero terminal flash, < 0.2 ms.
/// - macOS: `osascript` frontmost application process name with a short timeout.
pub fn detect_active_app() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        detect_active_app_windows()
    }

    #[cfg(target_os = "macos")]
    {
        detect_active_app_macos()
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
fn detect_active_app_windows() -> Option<String> {
    use core::ffi::c_void;
    use std::path::Path;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, process_id: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(
            process: *mut c_void,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(object: *mut c_void) -> i32;
    }

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }

        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }

        let mut buf = [0u16; 1024];
        let mut len: u32 = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);

        if ok == 0 || len == 0 {
            return None;
        }

        let path_str = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&path_str)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.trim().is_empty())
    }
}

#[cfg(target_os = "macos")]
fn detect_active_app_macos() -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut child = Command::new("osascript")
        .args([
            "-e",
            "tell application \"System Events\" to get name of first application process whose frontmost is true",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let deadline = Instant::now() + Duration::from_millis(350);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                let name = out.trim().to_string();
                return if name.is_empty() { None } else { Some(name) };
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => return None,
        }
    }
}

/// Resolves the target `AppTone` and optional custom style instruction for `active_app`
/// against `config.app_style_rules` when `config.app_aware_styles` is enabled.
pub fn resolve_app_tone(
    active_app: Option<&str>,
    config: &OndaConfig,
) -> (AppTone, Option<String>) {
    if !config.app_aware_styles {
        return (AppTone::Default, None);
    }

    let Some(app_raw) = active_app else {
        return (AppTone::Default, None);
    };

    let app_lower = app_raw
        .trim()
        .to_lowercase()
        .strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or_else(|| app_raw.trim().to_lowercase());

    if app_lower.is_empty() {
        return (AppTone::Default, None);
    }

    for rule in &config.app_style_rules {
        for raw_token in rule.app_pattern.split(',') {
            let token = raw_token.trim().to_lowercase();
            if token.is_empty() {
                continue;
            }
            let matched = if token.chars().count() <= 2 {
                app_lower == token
            } else {
                app_lower == token || app_lower.contains(&token)
            };
            if matched {
                let instr = rule.custom_instruction.trim();
                let instr_opt = if instr.is_empty() {
                    None
                } else {
                    Some(instr.to_string())
                };
                return (rule.tone, instr_opt);
            }
        }
    }

    (AppTone::Default, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AppStyleRule;

    #[test]
    fn resolves_default_rules_case_insensitively() {
        let cfg = OndaConfig::default();

        assert_eq!(resolve_app_tone(Some("Code"), &cfg), (AppTone::Technical, None));
        assert_eq!(
            resolve_app_tone(Some("WindowsTerminal"), &cfg),
            (AppTone::Technical, None)
        );
        assert_eq!(resolve_app_tone(Some("wt"), &cfg), (AppTone::Technical, None));
        assert_eq!(resolve_app_tone(Some("Discord"), &cfg), (AppTone::Casual, None));
        assert_eq!(resolve_app_tone(Some("OUTLOOK.exe"), &cfg), (AppTone::Professional, None));
        assert_eq!(resolve_app_tone(Some("Notion"), &cfg), (AppTone::Professional, None));
        assert_eq!(resolve_app_tone(Some("chrome"), &cfg), (AppTone::Default, None));
        assert_eq!(resolve_app_tone(None, &cfg), (AppTone::Default, None));
    }

    #[test]
    fn short_pattern_wt_does_not_false_match_unrelated_apps() {
        let cfg = OndaConfig::default();
        assert_eq!(resolve_app_tone(Some("newtab"), &cfg), (AppTone::Default, None));
    }

    #[test]
    fn respects_disabled_flag_and_custom_instruction() {
        let mut cfg = OndaConfig::default();
        cfg.app_style_rules.insert(
            0,
            AppStyleRule {
                id: "custom-1".into(),
                app_pattern: "obsidian".into(),
                label: "Obsidian".into(),
                tone: AppTone::Technical,
                custom_instruction: "Use bullet points".into(),
            },
        );

        assert_eq!(
            resolve_app_tone(Some("Obsidian"), &cfg),
            (AppTone::Technical, Some("Use bullet points".to_string()))
        );

        cfg.app_aware_styles = false;
        assert_eq!(resolve_app_tone(Some("Obsidian"), &cfg), (AppTone::Default, None));
    }
}
