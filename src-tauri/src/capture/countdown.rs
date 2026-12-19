use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::window::{close_countdown_overlay_window, open_countdown_overlay_window};

pub const COUNTDOWN_TICK_EVENT: &str = "silq://countdown-tick";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountdownTick {
    pub remaining: u32,
    pub total: u32,
}

/// Manages an active pre-recording `3 · 2 · 1` countdown with atomic `Esc` / programmatic abort.
#[derive(Default)]
pub struct CountdownManager {
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl CountdownManager {
    pub fn new() -> Self {
        Self {
            active_cancel: Mutex::new(None),
        }
    }

    pub fn begin(&self) -> Result<CountdownGuard<'_>, String> {
        let mut guard = self.active_cancel.lock().unwrap();
        if guard.is_some() {
            return Err("A countdown is already active".to_string());
        }
        let flag = Arc::new(AtomicBool::new(false));
        *guard = Some(Arc::clone(&flag));
        Ok(CountdownGuard {
            manager: self,
            cancel_flag: flag,
        })
    }

    pub fn cancel(&self) -> bool {
        let guard = self.active_cancel.lock().unwrap();
        if let Some(flag) = guard.as_ref() {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }
}

pub struct CountdownGuard<'a> {
    manager: &'a CountdownManager,
    cancel_flag: Arc<AtomicBool>,
}

impl CountdownGuard<'_> {
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel_flag)
    }
}

impl Drop for CountdownGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.manager.active_cancel.lock() {
            *guard = None;
        }
    }
}

struct OverlayCloseGuard {
    app: AppHandle,
}

impl Drop for OverlayCloseGuard {
    fn drop(&mut self) {
        close_countdown_overlay_window(&self.app);
    }
}

/// Returns true if the physical `Escape` key is currently pressed anywhere on Windows.
/// Used strictly during the brief 3-second pre-recording countdown so `Esc` aborts
/// cleanly even when the click-through overlay isn't focused.
#[cfg(windows)]
fn is_escape_pressed_global() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
    unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
fn is_escape_pressed_global() -> bool {
    false
}

/// Runs a click-through, `WDA_EXCLUDEFROMCAPTURE` `3 · 2 · 1` countdown overlay.
///
/// Returns:
/// - `Ok(true)` immediately after `1` completes (overlay already destroyed -> caller starts WGC).
/// - `Ok(false)` if aborted via `Esc` or `cancel_countdown` (zero recording bundle created).
pub fn run_countdown_blocking(
    app: &AppHandle,
    seconds: u32,
    center_phys: Option<(i32, i32)>,
    cancel_flag: Arc<AtomicBool>,
) -> Result<bool, String> {
    let total = seconds.clamp(1, 10);

    // Open transparent click-through overlay excluded from WGC
    open_countdown_overlay_window(app, center_phys)?;
    let _close_guard = OverlayCloseGuard { app: app.clone() };

    // Brief yield so WebView2 attaches the event listener before beat 1
    let init_deadline = Instant::now() + Duration::from_millis(140);
    while Instant::now() < init_deadline {
        if cancel_flag.load(Ordering::Relaxed) || is_escape_pressed_global() {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(20));
    }

    for remaining in (1..=total).rev() {
        if cancel_flag.load(Ordering::Relaxed) || is_escape_pressed_global() {
            return Ok(false);
        }

        let payload = CountdownTick { remaining, total };
        if let Some(win) = app.get_webview_window("countdown-overlay") {
            let _ = win.emit(COUNTDOWN_TICK_EVENT, &payload);
        } else {
            let _ = app.emit(COUNTDOWN_TICK_EVENT, &payload);
        }

        let beat_end = Instant::now() + Duration::from_millis(950);
        while Instant::now() < beat_end {
            if cancel_flag.load(Ordering::Relaxed) || is_escape_pressed_global() {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    // Close overlay cleanly before returning so frame 0 of WGC has zero countdown visual
    close_countdown_overlay_window(app);
    Ok(true)
}
