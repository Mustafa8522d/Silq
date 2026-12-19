use std::thread::{self, JoinHandle};

use tauri::{AppHandle, Emitter};

pub const HOTKEY_TOGGLE_RECORD_EVENT: &str = "silq://hotkey-toggle-record";

/// Manages the native Win32 global hotkey (`Ctrl+Shift+R`) on an isolated message-pump
/// thread and unregisters cleanly when Silq exits.
pub struct GlobalHotkeyGuard {
    #[cfg(windows)]
    thread_id: u32,
    worker: Option<JoinHandle<()>>,
}

impl GlobalHotkeyGuard {
    pub fn start(app: AppHandle) -> Self {
        #[cfg(windows)]
        {
            use std::time::Duration;
            use crossbeam_channel::bounded;

            let (tid_tx, tid_rx) = bounded::<u32>(1);
            let worker = thread::Builder::new()
                .name("silq-global-hotkey".to_string())
                .spawn(move || win_hotkey::run_hotkey_loop(app, tid_tx))
                .ok();

            let thread_id = tid_rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0);
            Self { thread_id, worker }
        }

        #[cfg(not(windows))]
        {
            let _ = app;
            Self { worker: None }
        }
    }

    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        if self.thread_id != 0 {
            win_hotkey::post_quit(self.thread_id);
            self.thread_id = 0;
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for GlobalHotkeyGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
mod win_hotkey {
    use super::*;

    use crossbeam_channel::Sender;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
    };

    const HOTKEY_ID_TOGGLE_RECORD: i32 = 1;
    const VK_R: u32 = 0x52;

    pub fn run_hotkey_loop(app: AppHandle, tid_tx: Sender<u32>) {
        let tid = unsafe { GetCurrentThreadId() };
        let registered = unsafe {
            RegisterHotKey(
                None,
                HOTKEY_ID_TOGGLE_RECORD,
                MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                VK_R,
            )
            .is_ok()
        };

        let _ = tid_tx.send(tid);
        if !registered {
            // Gracefully exit if another application already owns Ctrl+Shift+R
            return;
        }

        let mut msg = MSG::default();
        loop {
            let status = unsafe { GetMessageW(&mut msg, None, 0, 0).0 };
            if status <= 0 {
                break;
            }
            if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID_TOGGLE_RECORD {
                let _ = app.emit(HOTKEY_TOGGLE_RECORD_EVENT, ());
            }
        }

        unsafe {
            let _ = UnregisterHotKey(None, HOTKEY_ID_TOGGLE_RECORD);
        }
    }

    pub fn post_quit(thread_id: u32) {
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
