use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capture::region::get_virtual_screen_bounds;
use crate::capture::CaptureBounds;

pub const REGION_SELECTOR_LABEL: &str = "region-selector";
pub const COUNTDOWN_OVERLAY_LABEL: &str = "countdown-overlay";

/// Controls whether a Silq window is excluded from Windows Graphics Capture
/// (`WDA_EXCLUDEFROMCAPTURE`) so floating HUDs / overlays remain visible to the user
/// while staying completely invisible in the recorded video.
///
/// Returns `Ok(true)` if the OS applied the display affinity, or `Ok(false)` gracefully on
/// unsupported OS builds so recording is never interrupted.
pub fn set_window_exclude_from_capture(
    window: &WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        };

        let raw_hwnd = window.hwnd().map_err(|e| format!("Failed reading HWND: {e}"))?;
        let hwnd = HWND(raw_hwnd.0 as *mut _);
        let affinity = if enabled {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };

        // Older Windows 10 builds (< 2004) may return ERROR_INVALID_PARAMETER for WDA_EXCLUDEFROMCAPTURE;
        // degrade gracefully instead of blocking recording.
        match unsafe { SetWindowDisplayAffinity(hwnd, affinity) } {
            Ok(()) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (window, enabled);
        Ok(false)
    }
}

/// Applies exact physical Win32 window position/size spanning the full virtual desktop
/// (critical when multi-monitor setups have negative X/Y offsets or mixed DPI scaling).
#[cfg(windows)]
fn set_window_physical_rect(window: &WebviewWindow, bounds: CaptureBounds, activate: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };

    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = HWND(raw_hwnd.0 as *mut _);
        let flags = if activate {
            SWP_SHOWWINDOW
        } else {
            SWP_NOACTIVATE | SWP_SHOWWINDOW
        };
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                bounds.x,
                bounds.y,
                bounds.width as i32,
                bounds.height as i32,
                flags,
            );
        }
    }
}

#[cfg(not(windows))]
fn set_window_physical_rect(_window: &WebviewWindow, _bounds: CaptureBounds, _activate: bool) {}

/// Opens a frameless, transparent, always-on-top region selector overlay spanning the
/// entire Windows virtual desktop (`SM_XVIRTUALSCREEN..SM_CYVIRTUALSCREEN`), marked
/// `WDA_EXCLUDEFROMCAPTURE`. Temporarily hides `"main"` and restores it automatically on close.
pub fn open_region_selector_window(app: &AppHandle) -> Result<CaptureBounds, String> {
    let virtual_bounds = get_virtual_screen_bounds();

    if let Some(existing) = app.get_webview_window(REGION_SELECTOR_LABEL) {
        let _ = existing.destroy();
    }

    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }

    let url = format!(
        "index.html?overlay=region&vx={}&vy={}&vw={}&vh={}",
        virtual_bounds.x, virtual_bounds.y, virtual_bounds.width, virtual_bounds.height
    );

    let win = WebviewWindowBuilder::new(
        app,
        REGION_SELECTOR_LABEL,
        WebviewUrl::App(url.into()),
    )
    .title("Silq Region Selector")
    .transparent(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| format!("Failed creating region selector overlay: {e}"))?;

    let _ = win.set_position(PhysicalPosition::new(virtual_bounds.x, virtual_bounds.y));
    let _ = win.set_size(PhysicalSize::new(virtual_bounds.width, virtual_bounds.height));
    let _ = set_window_exclude_from_capture(&win, true);
    set_window_physical_rect(&win, virtual_bounds, true);
    let _ = win.show();
    let _ = win.set_focus();

    // Always restore the main window if the region overlay is destroyed externally (e.g. Alt+F4)
    let app_for_restore = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            if let Some(main) = app_for_restore.get_webview_window("main") {
                let _ = main.show();
                let _ = main.set_focus();
            }
        }
    });

    Ok(virtual_bounds)
}

/// Closes the region selector overlay and restores focus cleanly to the main Silq window.
pub fn close_region_selector_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(REGION_SELECTOR_LABEL) {
        let _ = win.destroy();
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// Opens a centered, click-through, transparent, always-on-top `3 · 2 · 1` countdown overlay
/// excluded from WGC (`WDA_EXCLUDEFROMCAPTURE`).
pub fn open_countdown_overlay_window(
    app: &AppHandle,
    center_phys: Option<(i32, i32)>,
) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(COUNTDOWN_OVERLAY_LABEL) {
        let _ = existing.destroy();
    }

    // Center on requested physical target (selected region/display) or primary monitor
    let (cx, cy, dpi) = if let Some((x, y)) = center_phys {
        let scale = crate::capture::wgc::enumerate_displays()
            .ok()
            .and_then(|ds| {
                ds.into_iter()
                    .find(|d| d.bounds.contains(x, y))
                    .map(|d| d.dpi_scale)
            })
            .unwrap_or(1.0);
        (x, y, scale)
    } else {
        crate::capture::wgc::enumerate_displays()
            .ok()
            .and_then(|ds| {
                let primary = ds.iter().find(|d| d.is_primary).or_else(|| ds.first())?;
                Some((
                    primary.bounds.x + (primary.bounds.width as i32) / 2,
                    primary.bounds.y + (primary.bounds.height as i32) / 2,
                    primary.dpi_scale,
                ))
            })
            .unwrap_or((960, 540, 1.0))
    };

    let phys_size = (220.0 * dpi.clamp(1.0, 3.0)).round() as u32;
    let px = cx - (phys_size as i32) / 2;
    let py = cy - (phys_size as i32) / 2;
    let bounds = CaptureBounds::new(px, py, phys_size, phys_size);

    let win = WebviewWindowBuilder::new(
        app,
        COUNTDOWN_OVERLAY_LABEL,
        WebviewUrl::App("index.html?overlay=countdown".into()),
    )
    .title("Silq Countdown")
    .transparent(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| format!("Failed creating countdown overlay: {e}"))?;

    let _ = win.set_ignore_cursor_events(true);
    let _ = set_window_exclude_from_capture(&win, true);
    let _ = win.set_position(PhysicalPosition::new(bounds.x, bounds.y));
    let _ = win.set_size(PhysicalSize::new(bounds.width, bounds.height));
    set_window_physical_rect(&win, bounds, false);
    let _ = win.show();

    Ok(())
}

/// Immediately destroys the countdown overlay window if open.
pub fn close_countdown_overlay_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(COUNTDOWN_OVERLAY_LABEL) {
        let _ = win.destroy();
    }
}
