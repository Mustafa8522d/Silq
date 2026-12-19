use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver, Sender};

use crate::capture::{CaptureBounds, CaptureError};
use crate::project::schema::{
    ClickEvent, ClickKind, CursorKind, CursorSample, KeystrokeEvent, MouseButton, ScrollEvent,
};

/// Active modifier key state tracked strictly for shortcut chord detection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ModifierState {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl ModifierState {
    pub fn has_command_modifier(&self) -> bool {
        self.ctrl || self.alt || self.win
    }
}

/// Pure, privacy-preserving shortcut chord classifier.
///
/// - Rejects standalone typing (`A`, `1`, `Space`, `Shift+A`, `Shift+1`, etc.) so
///   raw text or passwords are NEVER recorded.
/// - Emits normalized key chords for command shortcuts (`Ctrl+K`, `Ctrl+Shift+P`,
///   `Alt+Tab`, `Win+V`, etc.) and `Shift+<Navigation/Function>` combos (`Shift+Tab`, `Shift+F10`).
pub fn classify_shortcut_chord(mods: ModifierState, vk_code: u32) -> Option<Vec<String>> {
    // Ignore modifier keys pressed by themselves
    if is_modifier_vk(vk_code) {
        return None;
    }

    let (label, is_nav_or_fn) = vk_to_label(vk_code)?;

    let allow = if mods.has_command_modifier() {
        true
    } else if mods.shift {
        // Shift + printable char (e.g. Shift+A) is normal typing — reject it!
        // Allow Shift only with explicit navigation/action/function keys (e.g. Shift+Tab).
        is_nav_or_fn
    } else {
        false
    };

    if !allow {
        return None;
    }

    let mut keys = Vec::with_capacity(5);
    if mods.ctrl {
        keys.push("Ctrl".to_string());
    }
    if mods.alt {
        keys.push("Alt".to_string());
    }
    if mods.shift {
        keys.push("Shift".to_string());
    }
    if mods.win {
        keys.push("Win".to_string());
    }
    keys.push(label.to_string());
    Some(keys)
}

pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x10 // VK_SHIFT
        | 0x11 // VK_CONTROL
        | 0x12 // VK_MENU (Alt)
        | 0x5B // VK_LWIN
        | 0x5C // VK_RWIN
        | 0xA0 // VK_LSHIFT
        | 0xA1 // VK_RSHIFT
        | 0xA2 // VK_LCONTROL
        | 0xA3 // VK_RCONTROL
        | 0xA4 // VK_LMENU
        | 0xA5 // VK_RMENU
    )
}

/// Returns true when a key press represents normal typing/editing activity (no command modifier).
/// Used exclusively to emit privacy-safe timestamp-only typing pulses (`keys: []`, `is_text_input: true`)
/// so auto-zoom & dead-air detection know when the user is typing without ever storing raw characters.
pub fn is_typing_activity_vk(mods: ModifierState, vk: u32) -> bool {
    if mods.has_command_modifier() || is_modifier_vk(vk) {
        return false;
    }
    matches!(
        vk,
        0x08 // Backspace
        | 0x09 // Tab
        | 0x0D // Enter
        | 0x20 // Space
        | 0x2E // Delete
        | 0x30..=0x39 // Digits 0-9
        | 0x41..=0x5A // Letters A-Z
        | 0x60..=0x6F // Numpad digits & ops
        | 0xBA..=0xC0 // OEM punctuation
        | 0xDB..=0xDF // OEM brackets/quotes
        | 0xE2 // OEM 102
    )
}

fn vk_to_label(vk: u32) -> Option<(&'static str, bool)> {
    match vk {
        // Letters A-Z
        0x41 => Some(("A", false)),
        0x42 => Some(("B", false)),
        0x43 => Some(("C", false)),
        0x44 => Some(("D", false)),
        0x45 => Some(("E", false)),
        0x46 => Some(("F", false)),
        0x47 => Some(("G", false)),
        0x48 => Some(("H", false)),
        0x49 => Some(("I", false)),
        0x4A => Some(("J", false)),
        0x4B => Some(("K", false)),
        0x4C => Some(("L", false)),
        0x4D => Some(("M", false)),
        0x4E => Some(("N", false)),
        0x4F => Some(("O", false)),
        0x50 => Some(("P", false)),
        0x51 => Some(("Q", false)),
        0x52 => Some(("R", false)),
        0x53 => Some(("S", false)),
        0x54 => Some(("T", false)),
        0x55 => Some(("U", false)),
        0x56 => Some(("V", false)),
        0x57 => Some(("W", false)),
        0x58 => Some(("X", false)),
        0x59 => Some(("Y", false)),
        0x5A => Some(("Z", false)),
        // Digits 0-9
        0x30 => Some(("0", false)),
        0x31 => Some(("1", false)),
        0x32 => Some(("2", false)),
        0x33 => Some(("3", false)),
        0x34 => Some(("4", false)),
        0x35 => Some(("5", false)),
        0x36 => Some(("6", false)),
        0x37 => Some(("7", false)),
        0x38 => Some(("8", false)),
        0x39 => Some(("9", false)),
        // Common punctuation useful in IDE shortcuts (Ctrl+/, Ctrl+`, Ctrl+[, etc.)
        0xBA => Some((";", false)),
        0xBB => Some(("=", false)),
        0xBC => Some((",", false)),
        0xBD => Some(("-", false)),
        0xBE => Some((".", false)),
        0xBF => Some(("/", false)),
        0xC0 => Some(("`", false)),
        0xDB => Some(("[", false)),
        0xDC => Some(("\\", false)),
        0xDD => Some(("]", false)),
        0xDE => Some(("'", false)),
        // Navigation & Action keys
        0x08 => Some(("Backspace", true)),
        0x09 => Some(("Tab", true)),
        0x0D => Some(("Enter", true)),
        0x1B => Some(("Esc", true)),
        0x20 => Some(("Space", false)),
        0x21 => Some(("PageUp", true)),
        0x22 => Some(("PageDown", true)),
        0x23 => Some(("End", true)),
        0x24 => Some(("Home", true)),
        0x25 => Some(("Left", true)),
        0x26 => Some(("Up", true)),
        0x27 => Some(("Right", true)),
        0x28 => Some(("Down", true)),
        0x2D => Some(("Insert", true)),
        0x2E => Some(("Delete", true)),
        // Function keys
        0x70 => Some(("F1", true)),
        0x71 => Some(("F2", true)),
        0x72 => Some(("F3", true)),
        0x73 => Some(("F4", true)),
        0x74 => Some(("F5", true)),
        0x75 => Some(("F6", true)),
        0x76 => Some(("F7", true)),
        0x77 => Some(("F8", true)),
        0x78 => Some(("F9", true)),
        0x79 => Some(("F10", true)),
        0x7A => Some(("F11", true)),
        0x7B => Some(("F12", true)),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub enum RawInputEvent {
    MouseMove {
        at: Instant,
        x: i32,
        y: i32,
    },
    MouseButton {
        at: Instant,
        x: i32,
        y: i32,
        button: MouseButton,
        down: bool,
    },
    MouseWheel {
        at: Instant,
        x: i32,
        y: i32,
        delta_x: f64,
        delta_y: f64,
    },
    KeyEvent {
        at: Instant,
        vk_code: u32,
        down: bool,
    },
}

#[derive(Debug, Default, Clone)]
pub struct CollectedInput {
    pub cursor_samples: Vec<CursorSample>,
    pub click_events: Vec<ClickEvent>,
    pub keystroke_events: Vec<KeystrokeEvent>,
    pub scroll_events: Vec<ScrollEvent>,
    pub dropped_events: u64,
}

/// Stateful raw-input normalizer shared by the live consumer thread and unit tests.
pub struct InputEventProcessor {
    out: CollectedInput,
    mods: ModifierState,
    left_down: bool,
    right_down: bool,
    middle_down: bool,
    press_origins: [(Option<(f64, f64)>, Option<(f64, f64, f64)>); 3],
    last_move_t: f64,
    last_move_pos: Option<(f64, f64)>,
    last_shortcut: Option<(f64, Vec<String>)>,
    last_typing_pulse_t: f64,
    encoded_width: u32,
    encoded_height: u32,
}

impl InputEventProcessor {
    pub fn new(encoded_width: u32, encoded_height: u32) -> Self {
        Self {
            out: CollectedInput::default(),
            mods: ModifierState::default(),
            left_down: false,
            right_down: false,
            middle_down: false,
            press_origins: [(None, None), (None, None), (None, None)],
            last_move_t: -1.0,
            last_move_pos: None,
            last_shortcut: None,
            last_typing_pulse_t: -1.0,
            encoded_width: encoded_width.max(1),
            encoded_height: encoded_height.max(1),
        }
    }

    pub fn feed<F, C>(&mut self, ev: RawInputEvent, origin: &OnceLock<Instant>, mut get_bounds: F, cursor_kind: C)
    where
        F: FnMut(bool) -> CaptureBounds,
        C: FnOnce() -> CursorKind,
    {
        // Always track modifier state even before `t0` latches so held modifiers are accurate.
        if let RawInputEvent::KeyEvent { vk_code, down, .. } = &ev {
            update_modifier_state(&mut self.mods, *vk_code, *down);
        }

        let Some(&t0) = origin.get() else {
            // Recording origin not latched yet — cleanly discard pre-first-frame input
            return;
        };

        const DOUBLE_CLICK_MAX_SEC: f64 = 0.40;
        const DOUBLE_CLICK_MAX_DIST: f64 = 0.03;
        const TYPING_PULSE_MIN_GAP_SEC: f64 = 0.15;

        match ev {
            RawInputEvent::MouseMove { at, x, y } => {
                if at < t0 {
                    return;
                }
                let t_sec = at.duration_since(t0).as_secs_f64();
                let bounds = get_bounds(false);
                let (nx, ny) =
                    bounds.normalize_point_for_frame(x, y, self.encoded_width, self.encoded_height);

                // Deduplicate ultra-dense identical move events (< 2ms apart at exact same point)
                if let Some((lx, ly)) = self.last_move_pos {
                    if (t_sec - self.last_move_t) < 0.002
                        && (nx - lx).abs() < 1e-6
                        && (ny - ly).abs() < 1e-6
                    {
                        return;
                    }
                }
                self.last_move_t = t_sec;
                self.last_move_pos = Some((nx, ny));

                self.out.cursor_samples.push(CursorSample {
                    t_sec,
                    x: nx,
                    y: ny,
                    button_down: self.left_down || self.right_down || self.middle_down,
                    cursor_kind: cursor_kind(),
                });
            }
            RawInputEvent::MouseButton {
                at,
                x,
                y,
                button,
                down,
            } => {
                if at < t0 {
                    return;
                }
                let t_sec = at.duration_since(t0).as_secs_f64();
                let bounds = get_bounds(true);
                let inside = bounds.contains(x, y);
                let (nx, ny) =
                    bounds.normalize_point_for_frame(x, y, self.encoded_width, self.encoded_height);

                let btn_idx = match button {
                    MouseButton::Left => {
                        self.left_down = down;
                        0
                    }
                    MouseButton::Right => {
                        self.right_down = down;
                        1
                    }
                    MouseButton::Middle => {
                        self.middle_down = down;
                        2
                    }
                };

                self.out.cursor_samples.push(CursorSample {
                    t_sec,
                    x: nx,
                    y: ny,
                    button_down: self.left_down || self.right_down || self.middle_down,
                    cursor_kind: cursor_kind(),
                });

                // Only record clicks occurring inside the captured bounds so stray clicks
                // on another monitor/window don't hijack auto-zoom.
                if !inside {
                    if !down {
                        self.press_origins[btn_idx].0 = None;
                    }
                    return;
                }

                if down {
                    let is_double = if let Some((prev_t, prev_x, prev_y)) = self.press_origins[btn_idx].1 {
                        (t_sec - prev_t) <= DOUBLE_CLICK_MAX_SEC
                            && (nx - prev_x).hypot(ny - prev_y) <= DOUBLE_CLICK_MAX_DIST
                    } else {
                        false
                    };

                    self.press_origins[btn_idx].0 = Some((nx, ny));
                    self.press_origins[btn_idx].1 = if is_double {
                        None
                    } else {
                        Some((t_sec, nx, ny))
                    };

                    self.out.click_events.push(ClickEvent {
                        t_sec,
                        x: nx,
                        y: ny,
                        button,
                        kind: if is_double {
                            ClickKind::DoubleClick
                        } else {
                            ClickKind::Down
                        },
                        drag_distance: 0.0,
                    });
                } else {
                    let drag_distance = self.press_origins[btn_idx]
                        .0
                        .take()
                        .map(|(ox, oy)| (nx - ox).hypot(ny - oy))
                        .unwrap_or(0.0);

                    self.out.click_events.push(ClickEvent {
                        t_sec,
                        x: nx,
                        y: ny,
                        button,
                        kind: ClickKind::Up,
                        drag_distance,
                    });
                }
            }
            RawInputEvent::MouseWheel {
                at,
                x,
                y,
                delta_x,
                delta_y,
            } => {
                if at < t0 {
                    return;
                }
                let t_sec = at.duration_since(t0).as_secs_f64();
                let bounds = get_bounds(true);
                if bounds.contains(x, y) {
                    let (nx, ny) = bounds.normalize_point_for_frame(
                        x,
                        y,
                        self.encoded_width,
                        self.encoded_height,
                    );
                    self.out.scroll_events.push(ScrollEvent {
                        t_sec,
                        x: nx,
                        y: ny,
                        delta_x,
                        delta_y,
                    });
                }
            }
            RawInputEvent::KeyEvent { at, vk_code, down } => {
                if !down || at < t0 {
                    return;
                }
                let t_sec = at.duration_since(t0).as_secs_f64();
                if let Some(chord) = classify_shortcut_chord(self.mods, vk_code) {
                    // Collapse auto-repeat floods of the identical chord within 120ms
                    let is_repeat = self
                        .last_shortcut
                        .as_ref()
                        .map(|(lt, lk)| (t_sec - lt) < 0.12 && *lk == chord)
                        .unwrap_or(false);
                    if !is_repeat {
                        self.last_shortcut = Some((t_sec, chord.clone()));
                        self.out.keystroke_events.push(KeystrokeEvent {
                            t_sec,
                            keys: chord,
                            is_shortcut: true,
                            is_text_input: false,
                        });
                    }
                } else if is_typing_activity_vk(self.mods, vk_code)
                    && (self.last_typing_pulse_t < 0.0
                        || (t_sec - self.last_typing_pulse_t) >= TYPING_PULSE_MIN_GAP_SEC)
                {
                    // Privacy-safe typing-activity pulse: stores ONLY the timestamp (never the key!)
                    self.last_typing_pulse_t = t_sec;
                    self.out.keystroke_events.push(KeystrokeEvent {
                        t_sec,
                        keys: Vec::new(),
                        is_shortcut: false,
                        is_text_input: true,
                    });
                }
            }
        }
    }

    pub fn finish(self) -> CollectedInput {
        self.out
    }
}

/// Processes raw Win32 hook events on an isolated consumer thread (completely off the hook thread).
fn run_input_consumer(
    rx: Receiver<RawInputEvent>,
    origin: Arc<OnceLock<Instant>>,
    live_bounds: Arc<Mutex<CaptureBounds>>,
    tracked_hwnd: Option<isize>,
    encoded_dims: (u32, u32),
) -> CollectedInput {
    crate::capture::wgc::ensure_thread_per_monitor_dpi_aware();

    let mut processor = InputEventProcessor::new(encoded_dims.0, encoded_dims.1);
    let cursor_classifier = PlatformCursorClassifier::new();

    while let Ok(ev) = rx.recv() {
        processor.feed(
            ev,
            &origin,
            |refresh_hwnd| {
                if refresh_hwnd {
                    if let Some(hwnd) = tracked_hwnd {
                        if let Some(fresh) = crate::capture::wgc::refresh_window_bounds(hwnd) {
                            if let Ok(mut guard) = live_bounds.lock() {
                                *guard = fresh;
                            }
                            return fresh;
                        }
                    }
                }
                live_bounds
                    .lock()
                    .map(|g| *g)
                    .unwrap_or_else(|_| CaptureBounds::new(0, 0, 1920, 1080))
            },
            || cursor_classifier.current_kind(),
        );
    }

    processor.finish()
}

fn update_modifier_state(mods: &mut ModifierState, vk: u32, down: bool) {
    match vk {
        0x11 | 0xA2 | 0xA3 => mods.ctrl = down,
        0x12 | 0xA4 | 0xA5 => mods.alt = down,
        0x10 | 0xA0 | 0xA1 => mods.shift = down,
        0x5B | 0x5C => mods.win = down,
        _ => {}
    }
}

pub struct InputHookHandle {
    #[cfg(windows)]
    hook_thread_id: u32,
    hook_thread: Option<JoinHandle<u64>>,
    consumer_thread: Option<JoinHandle<CollectedInput>>,
}

impl InputHookHandle {
    pub fn start(
        origin: Arc<OnceLock<Instant>>,
        live_bounds: Arc<Mutex<CaptureBounds>>,
        tracked_hwnd: Option<isize>,
        encoded_dims: (u32, u32),
    ) -> Result<Self, CaptureError> {
        let (tx, rx) = bounded::<RawInputEvent>(16_384);

        let consumer_thread = thread::Builder::new()
            .name("silq-input-consumer".to_string())
            .spawn(move || run_input_consumer(rx, origin, live_bounds, tracked_hwnd, encoded_dims))
            .map_err(CaptureError::Io)?;

        #[cfg(windows)]
        {
            let (ready_tx, ready_rx) = bounded::<Result<u32, CaptureError>>(1);
            let hook_thread = thread::Builder::new()
                .name("silq-win32-input-hook".to_string())
                .spawn(move || win_hook::run_hook_message_loop(tx, ready_tx))
                .map_err(CaptureError::Io)?;

            let hook_thread_id = ready_rx
                .recv_timeout(Duration::from_secs(3))
                .map_err(|_| CaptureError::WindowsApi {
                    context: "Win32 input hook init",
                    detail: "Timed out starting low-level input hook thread".to_string(),
                })??;

            Ok(Self {
                hook_thread_id,
                hook_thread: Some(hook_thread),
                consumer_thread: Some(consumer_thread),
            })
        }

        #[cfg(not(windows))]
        {
            drop(tx);
            Ok(Self {
                hook_thread: None,
                consumer_thread: Some(consumer_thread),
            })
        }
    }

    /// Cleanly posts `WM_QUIT` to the hook message loop, unhooks `WH_MOUSE_LL` & `WH_KEYBOARD_LL`,
    /// joins both threads, and returns all collected input events.
    pub fn stop(mut self) -> CollectedInput {
        #[cfg(windows)]
        win_hook::post_quit(self.hook_thread_id);

        let dropped = self
            .hook_thread
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or(0);

        let mut collected = self
            .consumer_thread
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        collected.dropped_events = dropped;
        collected
    }
}

impl Drop for InputHookHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.hook_thread.is_some() {
            win_hook::post_quit(self.hook_thread_id);
        }
        if let Some(h) = self.hook_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.consumer_thread.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
mod win_hook {
    use super::*;

    use std::cell::RefCell;

    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
        HC_ACTION, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
        WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL,
        WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    };

    struct HookThreadState {
        tx: Sender<RawInputEvent>,
        dropped: u64,
    }

    // Low-level Win32 hooks ALWAYS execute synchronously on the thread that called
    // `SetWindowsHookExW`, so thread-local storage gives 100% lock-free, zero-contention callbacks.
    thread_local! {
        static HOOK_STATE: RefCell<Option<HookThreadState>> = const { RefCell::new(None) };
    }

    #[inline]
    fn emit_nonblocking(ev: RawInputEvent) {
        HOOK_STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(state) = guard.as_mut() {
                    if state.tx.try_send(ev).is_err() {
                        state.dropped = state.dropped.saturating_add(1);
                    }
                }
            }
        });
    }

    unsafe extern "system" fn mouse_hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code == HC_ACTION as i32 && lparam.0 != 0 {
            let at = Instant::now();
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let x = ms.pt.x;
            let y = ms.pt.y;

            let ev = match msg {
                WM_MOUSEMOVE => Some(RawInputEvent::MouseMove { at, x, y }),
                WM_LBUTTONDOWN => Some(RawInputEvent::MouseButton {
                    at,
                    x,
                    y,
                    button: MouseButton::Left,
                    down: true,
                }),
                WM_LBUTTONUP => Some(RawInputEvent::MouseButton {
                    at,
                    x,
                    y,
                    button: MouseButton::Left,
                    down: false,
                }),
                WM_RBUTTONDOWN => Some(RawInputEvent::MouseButton {
                    at,
                    x,
                    y,
                    button: MouseButton::Right,
                    down: true,
                }),
                WM_RBUTTONUP => Some(RawInputEvent::MouseButton {
                    at,
                    x,
                    y,
                    button: MouseButton::Right,
                    down: false,
                }),
                WM_MBUTTONDOWN => Some(RawInputEvent::MouseButton {
                    at,
                    x,
                    y,
                    button: MouseButton::Middle,
                    down: true,
                }),
                WM_MBUTTONUP => Some(RawInputEvent::MouseButton {
                    at,
                    x,
                    y,
                    button: MouseButton::Middle,
                    down: false,
                }),
                WM_MOUSEWHEEL => {
                    let delta = ((ms.mouseData >> 16) as u16) as i16 as f64 / 120.0;
                    Some(RawInputEvent::MouseWheel {
                        at,
                        x,
                        y,
                        delta_x: 0.0,
                        delta_y: delta,
                    })
                }
                WM_MOUSEHWHEEL => {
                    let delta = ((ms.mouseData >> 16) as u16) as i16 as f64 / 120.0;
                    Some(RawInputEvent::MouseWheel {
                        at,
                        x,
                        y,
                        delta_x: delta,
                        delta_y: 0.0,
                    })
                }
                _ => None,
            };

            if let Some(event) = ev {
                emit_nonblocking(event);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn keyboard_hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code == HC_ACTION as i32 && lparam.0 != 0 {
            let at = Instant::now();
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let down_opt = match msg {
                WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
                WM_KEYUP | WM_SYSKEYUP => Some(false),
                _ => None,
            };
            if let Some(down) = down_opt {
                emit_nonblocking(RawInputEvent::KeyEvent {
                    at,
                    vk_code: kb.vkCode,
                    down,
                });
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    pub fn run_hook_message_loop(
        tx: Sender<RawInputEvent>,
        ready_tx: Sender<Result<u32, CaptureError>>,
    ) -> u64 {
        // Critical on 125%/150% Windows displays: lock this low-level hook thread to
        // Per-Monitor DPI Aware V2 so `MSLLHOOKSTRUCT.pt` ALWAYS reports physical pixels
        // matching `DWMWA_EXTENDED_FRAME_BOUNDS` and WGC `ContentSize`.
        crate::capture::wgc::ensure_per_monitor_dpi_aware();
        crate::capture::wgc::ensure_thread_per_monitor_dpi_aware();

        let tid = unsafe { GetCurrentThreadId() };

        HOOK_STATE.with(|slot| {
            *slot.borrow_mut() = Some(HookThreadState { tx, dropped: 0 });
        });

        let mouse_hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0) };
        let mouse_hook = match mouse_hook {
            Ok(h) => h,
            Err(e) => {
                HOOK_STATE.with(|slot| *slot.borrow_mut() = None);
                let _ = ready_tx.send(Err(CaptureError::WindowsApi {
                    context: "SetWindowsHookExW(WH_MOUSE_LL)",
                    detail: e.to_string(),
                }));
                return 0;
            }
        };

        let kb_hook =
            unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0) };
        let kb_hook = match kb_hook {
            Ok(h) => h,
            Err(e) => {
                unsafe {
                    let _ = UnhookWindowsHookEx(mouse_hook);
                }
                HOOK_STATE.with(|slot| *slot.borrow_mut() = None);
                let _ = ready_tx.send(Err(CaptureError::WindowsApi {
                    context: "SetWindowsHookExW(WH_KEYBOARD_LL)",
                    detail: e.to_string(),
                }));
                return 0;
            }
        };

        // Ensure thread message queue exists before notifying caller of `tid`
        let _ = ready_tx.send(Ok(tid));

        let mut msg = MSG::default();
        loop {
            let status = unsafe { GetMessageW(&mut msg, None, 0, 0).0 };
            if status <= 0 {
                // 0 = WM_QUIT, -1 = error
                break;
            }
        }

        unsafe {
            let _ = UnhookWindowsHookEx(kb_hook);
            let _ = UnhookWindowsHookEx(mouse_hook);
        }

        HOOK_STATE.with(|slot| {
            slot.borrow_mut()
                .take()
                .map(|s| s.dropped)
                .unwrap_or(0)
        })
    }

    pub fn post_quit(thread_id: u32) {
        if thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(windows)]
struct PlatformCursorClassifier {
    hand: isize,
    ibeam: isize,
    cross: isize,
    resize: [isize; 5],
}

#[cfg(windows)]
impl PlatformCursorClassifier {
    fn new() -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{
            LoadCursorW, IDC_CROSS, IDC_HAND, IDC_IBEAM, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS,
            IDC_SIZENWSE, IDC_SIZEWE,
        };
        let load = |id| unsafe {
            LoadCursorW(None, id)
                .map(|h| h.0 as isize)
                .unwrap_or(0)
        };
        Self {
            hand: load(IDC_HAND),
            ibeam: load(IDC_IBEAM),
            cross: load(IDC_CROSS),
            resize: [
                load(IDC_SIZEWE),
                load(IDC_SIZENS),
                load(IDC_SIZENWSE),
                load(IDC_SIZENESW),
                load(IDC_SIZEALL),
            ],
        }
    }

    fn current_kind(&self) -> CursorKind {
        use std::mem::size_of;
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorInfo, CURSORINFO, CURSOR_SHOWING};

        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetCursorInfo(&mut ci) }.is_err() {
            return CursorKind::Arrow;
        }
        if (ci.flags.0 & CURSOR_SHOWING.0) == 0 {
            return CursorKind::Hidden;
        }
        let h = ci.hCursor.0 as isize;
        if h == self.hand && h != 0 {
            CursorKind::Pointer
        } else if h == self.ibeam && h != 0 {
            CursorKind::TextBeam
        } else if h == self.cross && h != 0 {
            CursorKind::Crosshair
        } else if h != 0 && self.resize.contains(&h) {
            CursorKind::Resize
        } else {
            CursorKind::Arrow
        }
    }
}

#[cfg(not(windows))]
struct PlatformCursorClassifier;

#[cfg(not(windows))]
impl PlatformCursorClassifier {
    fn new() -> Self {
        Self
    }

    fn current_kind(&self) -> CursorKind {
        CursorKind::Arrow
    }
}
