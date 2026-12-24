//! The small bar that floats above all windows: where it is, when it is visible, and what it says.
//!
//! It must never take the focus away from the program the user dictates into, and it must not
//! swallow clicks next to the bar. Its window is larger than what is drawn, so clicks pass through
//! until the pointer is over the bar itself.

use crate::commands::AppState;
use crate::types::{PillAction, PillMode, PillPayload, PillStatus};
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Size of the transparent window in logical pixels. Must match `tauri.conf.json`.
const WINDOW_W: f64 = 440.0;
const WINDOW_H: f64 = 104.0;
/// Gap between the bar and the lower edge of its window, as laid out in the CSS.
const BAR_BOTTOM_GAP: f64 = 14.0;
/// Default distance of the bar from the lower edge of the work area.
const DEFAULT_MARGIN: f64 = 12.0;

/// The part of the window that reacts to the pointer, in CSS pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct HotRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
}

impl Area {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Default)]
pub struct Pill {
    /// Counts state changes, so a timer that hides an old message cannot hide a newer one.
    seq: AtomicU64,
    current: Mutex<Option<PillPayload>>,
    /// Something to tell the user once the running recording is over.
    waiting: Mutex<Option<PillPayload>>,
    hot: Mutex<HotRect>,
    placed: Mutex<Option<Area>>,
    /// Pointer position relative to the window while the bar is being dragged.
    drag: Mutex<Option<(f64, f64)>>,
    visible: AtomicBool,
}

impl Pill {
    pub fn current(&self) -> Option<PillPayload> {
        self.current.lock().unwrap().clone()
    }

    pub fn set_hot_rect(&self, rect: HotRect) {
        *self.hot.lock().unwrap() = rect;
    }
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("pill")
}

/// What to show, apart from the settings every message carries.
#[derive(Default)]
pub struct Message {
    pub text: String,
    pub action: Option<PillAction>,
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_string(),
            action: None,
        }
    }
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self { text, action: None }
    }
}

impl Message {
    pub fn with(text: impl Into<String>, action: PillAction) -> Self {
        Self {
            text: text.into(),
            action: Some(action),
        }
    }
}

fn payload(state: &AppState, status: PillStatus, message: Message) -> PillPayload {
    let cfg = state.store.get_config();
    let is_command = state.active_command_mode.load(Ordering::SeqCst);
    PillPayload {
        status,
        message: message.text,
        elapsed_ms: 0,
        cleanup_level: cfg.cleanup_level,
        hotkey: if is_command {
            cfg.command_hotkey
        } else {
            cfg.hotkey
        },
        mode: if is_command {
            PillMode::Command
        } else {
            PillMode::Dictation
        },
        hands_free: state.hands_free_locked.load(Ordering::SeqCst),
        action: message.action,
    }
}

/// Shows a state and returns its number for [`settle_after`].
pub fn show(
    app: &AppHandle,
    state: &AppState,
    status: PillStatus,
    message: impl Into<Message>,
) -> u64 {
    present(app, state, payload(state, status, message.into()))
}

fn present(app: &AppHandle, state: &AppState, payload: PillPayload) -> u64 {
    let cfg = state.store.get_config();
    let seq = state.pill.seq.fetch_add(1, Ordering::SeqCst) + 1;
    let visible = cfg.show_pill
        && match payload.status {
            PillStatus::Hidden => false,
            PillStatus::Idle => cfg.pill_always_visible && cfg.onboarding_completed,
            _ => true,
        };
    *state.pill.current.lock().unwrap() = Some(payload.clone());
    let _ = app.emit("onda://pill-state", payload);
    set_visible(app, state, visible);
    seq
}

/// Tells the user about a problem. While something is being recorded it waits for the end, because
/// the recording is what the bar has to show then.
pub fn notice(app: &AppHandle, state: &Arc<AppState>, status: PillStatus, message: Message) {
    let payload = payload(state, status, message);
    if state.is_recording.load(Ordering::SeqCst) {
        *state.pill.waiting.lock().unwrap() = Some(payload);
        return;
    }
    let ms = reading_time_ms(&payload);
    let seq = present(app, state, payload);
    settle_after(app, state, seq, ms);
}

fn reading_time_ms(payload: &PillPayload) -> u64 {
    let base = if payload.action.is_some() { 6_000 } else { 2_600 };
    base + payload.message.chars().count() as u64 * 30
}

/// Back to the resting bar, unless there is still something to say.
pub fn settle(app: &AppHandle, state: &Arc<AppState>) {
    let waiting = state.pill.waiting.lock().unwrap().take();
    match waiting {
        Some(payload) => {
            let ms = reading_time_ms(&payload);
            let seq = present(app, state, payload);
            settle_after(app, state, seq, ms);
        }
        None => {
            show(app, state, PillStatus::Idle, "");
        }
    }
}

/// Settles after `ms`, if nothing else was shown until then. The clock stops while the pointer is
/// on the bar, so a button does not vanish from under it.
pub fn settle_after(app: &AppHandle, state: &Arc<AppState>, seq: u64, ms: u64) {
    let (app, state) = (app.clone(), state.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        while pointer_on_bar(&app, &state) && state.pill.seq.load(Ordering::SeqCst) == seq {
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        if state.pill.seq.load(Ordering::SeqCst) == seq {
            settle(&app, &state);
        }
    });
}

fn set_visible(app: &AppHandle, state: &AppState, visible: bool) {
    let Some(win) = window(app) else { return };
    let was_visible = state.pill.visible.swap(visible, Ordering::SeqCst);
    if !visible {
        if was_visible {
            platform::hide(&win);
        }
        return;
    }
    if state.pill.drag.lock().unwrap().is_none() {
        place(app, state, &win);
    }
    if !was_visible {
        platform::show(&win);
    }
}

fn cursor(app: &AppHandle) -> Option<(f64, f64)> {
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        platform::cursor()
    }
    #[cfg(not(target_os = "windows"))]
    app.cursor_position().ok().map(|p| (p.x, p.y))
}

fn work_area_at(app: &AppHandle, at: Option<(f64, f64)>) -> Option<Area> {
    let monitors = app.available_monitors().ok()?;
    let area = |m: &tauri::Monitor| {
        let wa = m.work_area();
        Area {
            x: wa.position.x as f64,
            y: wa.position.y as f64,
            w: wa.size.width as f64,
            h: wa.size.height as f64,
            scale: m.scale_factor(),
        }
    };
    let under_cursor = at.and_then(|(x, y)| {
        monitors.iter().find(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x as f64
                && x < p.x as f64 + s.width as f64
                && y >= p.y as f64
                && y < p.y as f64 + s.height as f64
        })
    });
    match under_cursor {
        Some(m) => Some(area(m)),
        None => app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| area(&m))
            .or_else(|| monitors.first().map(area)),
    }
}

/// Upper left corner of the window for a stored position (centre x and bottom of the bar as a share
/// of the work area). The bar always stays inside the work area.
fn window_origin(area: Area, position: Option<(f64, f64)>) -> (f64, f64) {
    let (w, h) = (WINDOW_W * area.scale, WINDOW_H * area.scale);
    let gap = BAR_BOTTOM_GAP * area.scale;
    let margin = 4.0 * area.scale;
    let (cx, bottom) = match position {
        Some((fx, fy)) => (area.x + fx * area.w, area.y + fy * area.h),
        None => (
            area.x + area.w / 2.0,
            area.y + area.h - DEFAULT_MARGIN * area.scale,
        ),
    };
    let half_bar = 90.0 * area.scale;
    let cx = cx.clamp(area.x + half_bar, (area.x + area.w - half_bar).max(area.x + half_bar));
    let top_most = area.y + 44.0 * area.scale;
    let bottom = bottom.clamp(top_most, (area.y + area.h - margin).max(top_most));
    ((cx - w / 2.0).round(), (bottom + gap - h).round())
}

/// The inverse of [`window_origin`].
fn stored_position(area: Area, origin: (f64, f64)) -> (f64, f64) {
    let cx = origin.0 + WINDOW_W * area.scale / 2.0;
    let bottom = origin.1 + (WINDOW_H - BAR_BOTTOM_GAP) * area.scale;
    (
        ((cx - area.x) / area.w).clamp(0.0, 1.0),
        ((bottom - area.y) / area.h).clamp(0.0, 1.0),
    )
}

/// Moves the bar to the screen the user is working on.
fn place(app: &AppHandle, state: &AppState, win: &WebviewWindow) {
    let Some(area) = work_area_at(app, cursor(app)) else { return };
    let (x, y) = window_origin(area, state.store.get_config().pill_position);
    let next = Area {
        x,
        y,
        w: WINDOW_W * area.scale,
        h: WINDOW_H * area.scale,
        scale: area.scale,
    };
    let mut placed = state.pill.placed.lock().unwrap();
    if *placed != Some(next) {
        platform::place(win, next.x, next.y, next.w, next.h);
        *placed = Some(next);
    }
}

fn pointer_on_bar(app: &AppHandle, state: &AppState) -> bool {
    if !state.pill.visible.load(Ordering::SeqCst) {
        return false;
    }
    let Some(win) = *state.pill.placed.lock().unwrap() else { return false };
    let hot = *state.pill.hot.lock().unwrap();
    let Some((x, y)) = cursor(app) else { return false };
    Area {
        x: win.x + hot.x * win.scale,
        y: win.y + hot.y * win.scale,
        w: hot.width * win.scale,
        h: hot.height * win.scale,
        scale: win.scale,
    }
    .contains(x, y)
}

/// Dragging by hand, because the system's own window dragging would activate the window.
fn store_position(
    app: &AppHandle,
    state: &AppState,
    position: Option<(f64, f64)>,
) -> Result<(), String> {
    state.store.edit_config(|c| c.pill_position = position)?;
    let _ = app.emit("onda://config-changed", state.store.get_config());
    Ok(())
}

pub fn drag(app: &AppHandle, state: &AppState, phase: &str) -> Result<(), String> {
    let (Some(win), Some((cx, cy))) = (window(app), cursor(app)) else {
        return Ok(());
    };
    match phase {
        "start" => {
            let placed = *state.pill.placed.lock().unwrap();
            if let Some(p) = placed {
                *state.pill.drag.lock().unwrap() = Some((cx - p.x, cy - p.y));
            }
        }
        "move" => {
            let Some((dx, dy)) = *state.pill.drag.lock().unwrap() else {
                return Ok(());
            };
            let mut placed = state.pill.placed.lock().unwrap();
            if let Some(p) = placed.as_mut() {
                (p.x, p.y) = (cx - dx, cy - dy);
                platform::place(&win, p.x, p.y, p.w, p.h);
            }
        }
        "end" => {
            let moved = state.pill.drag.lock().unwrap().take().is_some();
            let placed = *state.pill.placed.lock().unwrap();
            if let (true, Some(p), Some(area)) = (moved, placed, work_area_at(app, Some((cx, cy)))) {
                // The scale may differ on the screen the bar was dropped on.
                let k = area.scale / p.scale;
                let centre = p.x + p.w / 2.0;
                let bottom = p.y + p.h - BAR_BOTTOM_GAP * p.scale;
                let origin = (
                    centre - p.w * k / 2.0,
                    bottom + BAR_BOTTOM_GAP * area.scale - p.h * k,
                );
                let position = stored_position(area, origin);
                store_position(app, state, Some(position))?;
                place(app, state, &win);
            }
        }
        "reset" => {
            store_position(app, state, None)?;
            place(app, state, &win);
        }
        other => return Err(format!("Unbekannte Aktion: {other}")),
    }
    Ok(())
}

/// Applies changed settings to the resting bar.
pub fn refresh(app: &AppHandle, state: &Arc<AppState>) {
    let resting = matches!(
        state.pill.current().map(|p| p.status),
        None | Some(PillStatus::Idle) | Some(PillStatus::Hidden)
    );
    if resting && !state.is_recording.load(Ordering::SeqCst) {
        show(app, state, PillStatus::Idle, "");
    }
}

/// Follows the pointer: lets clicks through next to the bar, moves the resting bar to the screen
/// in use, and hides it while a program fills the whole screen.
pub fn start_watcher(app: AppHandle, state: Arc<AppState>) {
    std::thread::Builder::new()
        .name("onda-pill".into())
        .spawn(move || {
            let mut through: Option<bool> = None;
            let mut last_check = Instant::now();
            let mut last_area: Option<Area> = None;
            loop {
                std::thread::sleep(Duration::from_millis(40));
                let Some(win) = window(&app) else { continue };

                let hovered = pointer_on_bar(&app, &state);
                let dragging = state.pill.drag.lock().unwrap().is_some();
                let want_through = !(hovered || dragging);
                if through != Some(want_through) {
                    platform::set_click_through(&win, want_through);
                    through = Some(want_through);
                    let _ = app.emit_to("pill", "onda://pill-hover", hovered);
                }

                if last_check.elapsed() < Duration::from_millis(700) || dragging {
                    continue;
                }
                last_check = Instant::now();
                let resting = matches!(
                    state.pill.current().map(|p| p.status),
                    Some(PillStatus::Idle)
                );
                if !resting {
                    continue;
                }
                let cfg = state.store.get_config();
                let wanted = cfg.show_pill
                    && cfg.pill_always_visible
                    && cfg.onboarding_completed
                    && !platform::fullscreen_app_in_front();
                let visible = state.pill.visible.load(Ordering::SeqCst);
                let area = work_area_at(&app, cursor(&app));
                if wanted != visible || (wanted && area != last_area && !hovered) {
                    last_area = area;
                    set_visible(&app, &state, wanted);
                }
            }
        })
        .ok();
}

#[cfg(target_os = "windows")]
mod platform {
    //! Direct Win32 calls: the window library shows windows in a way that can activate them.
    use super::WebviewWindow;
    use core::ffi::c_void;

    type Hwnd = *mut c_void;

    #[repr(C)]
    #[derive(Default, Clone, Copy, PartialEq)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: Rect,
        work: Rect,
        flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(h: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> i32;
        fn ShowWindow(h: Hwnd, cmd: i32) -> i32;
        fn GetWindowLongPtrW(h: Hwnd, index: i32) -> isize;
        fn SetWindowLongPtrW(h: Hwnd, index: i32, value: isize) -> isize;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn GetShellWindow() -> Hwnd;
        fn GetWindowRect(h: Hwnd, r: *mut Rect) -> i32;
        fn GetClassNameW(h: Hwnd, buf: *mut u16, len: i32) -> i32;
        fn MonitorFromWindow(h: Hwnd, flags: u32) -> Hwnd;
        fn GetMonitorInfoW(m: Hwnd, info: *mut MonitorInfo) -> i32;
    }

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TRANSPARENT: isize = 0x20;
    const WS_EX_TOOLWINDOW: isize = 0x80;
    const WS_EX_LAYERED: isize = 0x80000;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const SWP_NOSIZE: u32 = 0x1;
    const SWP_NOMOVE: u32 = 0x2;
    const SWP_NOACTIVATE: u32 = 0x10;
    const SWP_NOOWNERZORDER: u32 = 0x200;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNOACTIVATE: i32 = 4;

    fn topmost() -> Hwnd {
        -1isize as Hwnd
    }

    fn hwnd(win: &WebviewWindow) -> Option<Hwnd> {
        win.hwnd().ok().map(|h| h.0 as Hwnd)
    }

    pub fn show(win: &WebviewWindow) {
        let Some(h) = hwnd(win) else { return };
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW);
            ShowWindow(h, SW_SHOWNOACTIVATE);
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
            SetWindowPos(h, topmost(), 0, 0, 0, 0, flags);
        }
    }

    pub fn hide(win: &WebviewWindow) {
        if let Some(h) = hwnd(win) {
            unsafe { ShowWindow(h, SW_HIDE) };
        }
    }

    pub fn place(win: &WebviewWindow, x: f64, y: f64, w: f64, height: f64) {
        let Some(h) = hwnd(win) else { return };
        let base = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        unsafe {
            // Position first: on a screen with another scale the window is resized by the move,
            // and the right size has to be set after that.
            SetWindowPos(h, topmost(), x as i32, y as i32, 0, 0, base | SWP_NOSIZE);
            let (w, height) = (w.round() as i32, height.round() as i32);
            SetWindowPos(h, topmost(), 0, 0, w, height, base | SWP_NOMOVE);
        }
    }

    pub fn set_click_through(win: &WebviewWindow, through: bool) {
        let Some(h) = hwnd(win) else { return };
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let next = if through {
                style | WS_EX_TRANSPARENT | WS_EX_LAYERED
            } else {
                style & !WS_EX_TRANSPARENT
            };
            if next != style {
                SetWindowLongPtrW(h, GWL_EXSTYLE, next);
            }
        }
    }

    pub fn cursor() -> Option<(f64, f64)> {
        let mut p = Point { x: 0, y: 0 };
        (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x as f64, p.y as f64))
    }

    /// Games, videos and presentations: a window that covers its whole monitor and is not the
    /// desktop itself.
    pub fn fullscreen_app_in_front() -> bool {
        unsafe {
            let h = GetForegroundWindow();
            if h.is_null() || h == GetShellWindow() {
                return false;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, class.as_mut_ptr(), 64).max(0) as usize;
            if matches!(
                String::from_utf16_lossy(&class[..n]).as_str(),
                "WorkerW" | "Progman" | "XamlExplorerHostIslandWindow" | "Windows.UI.Core.CoreWindow"
            ) {
                return false;
            }
            let mut rect = Rect::default();
            let mut info = MonitorInfo {
                size: std::mem::size_of::<MonitorInfo>() as u32,
                monitor: Rect::default(),
                work: Rect::default(),
                flags: 0,
            };
            GetWindowRect(h, &mut rect) != 0
                && GetMonitorInfoW(MonitorFromWindow(h, 2), &mut info) != 0
                && rect == info.monitor
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::WebviewWindow;
    use tauri::PhysicalPosition;

    pub fn show(win: &WebviewWindow) {
        let _ = win.show();
    }

    pub fn hide(win: &WebviewWindow) {
        let _ = win.hide();
    }

    pub fn place(win: &WebviewWindow, x: f64, y: f64, _w: f64, _h: f64) {
        let _ = win.set_position(PhysicalPosition::new(x as i32, y as i32));
    }

    pub fn set_click_through(win: &WebviewWindow, through: bool) {
        let _ = win.set_ignore_cursor_events(through);
    }

    pub fn fullscreen_app_in_front() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 1920.0,
        y: 0.0,
        w: 2560.0,
        h: 1392.0,
        scale: 1.5,
    };

    #[test]
    fn a_dragged_bar_returns_to_the_same_place() {
        for position in [(0.5, 0.9), (0.2, 0.4), (0.8, 0.99)] {
            let origin = window_origin(SCREEN, Some(position));
            let back = stored_position(SCREEN, origin);
            assert!((back.0 - position.0).abs() < 0.002, "{position:?} -> {back:?}");
            assert!((back.1 - position.1).abs() < 0.002, "{position:?} -> {back:?}");
        }
    }

    #[test]
    fn the_bar_stays_on_the_screen() {
        for position in [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let (x, y) = window_origin(SCREEN, Some(position));
            let centre = x + WINDOW_W * SCREEN.scale / 2.0;
            let bottom = y + (WINDOW_H - BAR_BOTTOM_GAP) * SCREEN.scale;
            assert!(centre > SCREEN.x && centre < SCREEN.x + SCREEN.w);
            assert!(bottom > SCREEN.y && bottom < SCREEN.y + SCREEN.h);
        }
        let (x, _) = window_origin(SCREEN, None);
        assert_eq!(x + WINDOW_W * SCREEN.scale / 2.0, SCREEN.x + SCREEN.w / 2.0);
    }
}
