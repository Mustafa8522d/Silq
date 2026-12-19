use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver, Sender};

use crate::capture::encoder::detect_ffmpeg;
use crate::capture::{
    CaptureBounds, CaptureError, CaptureTargetRequest, CaptureTargets, DisplayTarget, WindowTarget,
};

/// Shared latest-frame buffer populated by WGC's free-threaded `FrameArrived` callback
/// and read by the 60fps Constant Frame Rate (CFR) pacer.
#[derive(Debug)]
pub struct LatestFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub seq: u64,
}

pub type SharedFrameSlot = Arc<(Mutex<LatestFrame>, Condvar)>;

/// Metadata returned once free-threaded WGC has initialized and captured its target geometry.
#[derive(Debug, Clone)]
pub struct WgcInitInfo {
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f64,
    pub target_label: String,
    pub initial_bounds: CaptureBounds,
    pub warnings: Vec<String>,
}

/// Active free-threaded WGC session handle.
pub struct WgcSessionHandle {
    pub info: WgcInitInfo,
    pub frame_slot: SharedFrameSlot,
    pub live_bounds: Arc<Mutex<CaptureBounds>>,
    pub origin: Arc<OnceLock<Instant>>,
    callbacks_fired: Arc<AtomicU64>,
    last_cb_error: Arc<Mutex<Option<String>>>,
    stop_flag: Arc<AtomicBool>,
    start_tx: Option<Sender<()>>,
    start_ack_rx: Option<Receiver<Result<(), CaptureError>>>,
    stop_tx: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl WgcSessionHandle {
    /// Starts frame delivery (`GraphicsCaptureSession::StartCapture`) on a prepared session.
    /// Safe to call once after FFmpeg, input hooks, and the CFR pacer are armed so `t0`
    /// latches on the very first real WGC frame with zero startup drift.
    pub fn begin_capture(&mut self) -> Result<(), CaptureError> {
        let Some(tx) = self.start_tx.take() else {
            return Ok(());
        };
        let _ = tx.send(());
        if let Some(ack_rx) = self.start_ack_rx.take() {
            return ack_rx
                .recv_timeout(Duration::from_secs(3))
                .map_err(|_| CaptureError::WindowsApi {
                    context: "GraphicsCaptureSession::StartCapture",
                    detail: "Timed out waiting for WGC StartCapture acknowledgement".to_string(),
                })?;
        }
        Ok(())
    }

    /// Waits for WGC to deliver its first real frame and returns the exact monotonic
    /// `t0` instant latched when that first frame arrived.
    pub fn wait_for_first_frame(&self, timeout: Duration) -> Result<Instant, CaptureError> {
        let (lock, cvar) = &*self.frame_slot;
        let guard = lock.lock().unwrap();
        let (guard, _) = cvar
            .wait_timeout_while(guard, timeout, |frame| frame.seq == 0)
            .unwrap();
        if guard.seq == 0 {
            let cb_count = self.callbacks_fired.load(Ordering::Relaxed);
            let last_err = self
                .last_cb_error
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_else(|| "none".to_string());
            return Err(CaptureError::WindowsApi {
                context: "WGC wait_for_first_frame",
                detail: format!(
                    "Timed out waiting for initial graphics capture frame (callbacks_fired={cb_count}, last_error={last_err})"
                ),
            });
        }
        Ok(self.origin.get().copied().unwrap_or_else(Instant::now))
    }

    pub fn stop(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let _ = self.start_tx.take();
        let _ = self.start_ack_rx.take();
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for WgcSessionHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let _ = self.start_tx.take();
        let _ = self.start_ack_rx.take();
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Lists all capturable Windows displays, top-level non-cloaked windows,
/// and detected FFmpeg + hardware encoder status.
pub fn list_capture_targets() -> Result<CaptureTargets, CaptureError> {
    let displays = enumerate_displays()?;
    let windows = enumerate_windows()?;
    let detected = detect_ffmpeg();

    Ok(CaptureTargets {
        displays,
        windows,
        ffmpeg_available: detected.is_some(),
        ffmpeg_path: detected
            .as_ref()
            .map(|d| d.binary_path.to_string_lossy().into_owned()),
        detected_encoder: detected
            .as_ref()
            .map(|d| d.best_encoder.display_name().to_string())
            .unwrap_or_else(|| "FFmpeg not found".to_string()),
    })
}

#[cfg(windows)]
mod win_impl {
    use super::*;

    use std::ffi::OsString;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStringExt;

    use windows::core::{IInspectable, Interface, BOOL, PWSTR};
    use windows::Foundation::TypedEventHandler;
    use windows::Graphics::Capture::{
        Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
    };
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Graphics::SizeInt32;
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Direct3D::{
        D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_11_1,
    };
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Resource,
        ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::System::WinRT::Direct3D11::{
        CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
    };
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    use windows::Win32::UI::HiDpi::{
        GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        MDT_EFFECTIVE_DPI,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
        GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    const MONITORINFOF_PRIMARY: u32 = 1;
    static DPI_INIT: OnceLock<()> = OnceLock::new();

    thread_local! {
        static THREAD_DPI_LOCKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub fn ensure_per_monitor_dpi_aware() {
        DPI_INIT.get_or_init(|| unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        });
        ensure_thread_per_monitor_dpi_aware();
    }

    /// Explicitly locks the calling OS thread to `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`
    /// so `MSLLHOOKSTRUCT.pt`, `DWMWA_EXTENDED_FRAME_BOUNDS`, `GetWindowRect`, and WGC
    /// `ContentSize` always agree in exact physical pixels even on 125% / 150% displays.
    #[inline]
    pub fn ensure_thread_per_monitor_dpi_aware() {
        THREAD_DPI_LOCKED.with(|flag| {
            if !flag.get() {
                unsafe {
                    let _ =
                        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                }
                flag.set(true);
            }
        });
    }

    /// Returns exact DPI-aware visible window bounds using `DWMWA_EXTENDED_FRAME_BOUNDS`
    /// (excluding invisible Windows 10/11 7px drop shadow borders), falling back to
    /// `GetWindowRect` only if DWM returns an error.
    pub fn get_accurate_window_bounds(hwnd: HWND) -> Option<CaptureBounds> {
        let mut rect = RECT::default();
        let dwm_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            )
            .is_ok()
        };

        if !dwm_ok {
            let fallback_ok = unsafe { GetWindowRect(hwnd, &mut rect).is_ok() };
            if !fallback_ok {
                return None;
            }
        }

        let width = rect.right.saturating_sub(rect.left);
        let height = rect.bottom.saturating_sub(rect.top);
        if width <= 0 || height <= 0 {
            return None;
        }

        Some(CaptureBounds::new(
            rect.left,
            rect.top,
            width as u32,
            height as u32,
        ))
    }

    pub fn get_monitor_bounds_and_dpi(hmonitor: HMONITOR) -> Option<(CaptureBounds, f64, String, bool)> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let ok = unsafe {
            GetMonitorInfoW(hmonitor, (&mut info.monitorInfo) as *mut MONITORINFO).as_bool()
        };
        if !ok {
            return None;
        }

        let r = info.monitorInfo.rcMonitor;
        let width = r.right.saturating_sub(r.left);
        let height = r.bottom.saturating_sub(r.top);
        if width <= 0 || height <= 0 {
            return None;
        }

        let mut dpix = 96u32;
        let mut dpiy = 96u32;
        let dpi_scale = unsafe {
            if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpix, &mut dpiy).is_ok()
                && dpix > 0
            {
                dpix as f64 / 96.0
            } else {
                1.0
            }
        };

        let dev_len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..dev_len]);
        let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

        Some((
            CaptureBounds::new(r.left, r.top, width as u32, height as u32),
            dpi_scale,
            device_name,
            is_primary,
        ))
    }

    pub fn enumerate_displays() -> Result<Vec<DisplayTarget>, CaptureError> {
        ensure_per_monitor_dpi_aware();

        let mut monitors: Vec<HMONITOR> = Vec::new();
        unsafe extern "system" fn enum_proc(
            hmonitor: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let list = &mut *(lparam.0 as *mut Vec<HMONITOR>);
            list.push(hmonitor);
            BOOL(1)
        }

        let ok = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(enum_proc),
                LPARAM((&mut monitors as *mut Vec<HMONITOR>) as isize),
            )
            .as_bool()
        };
        if !ok {
            return Err(CaptureError::WindowsApi {
                context: "EnumDisplayMonitors",
                detail: "Failed to enumerate monitors".to_string(),
            });
        }

        let mut displays: Vec<DisplayTarget> = monitors
            .into_iter()
            .filter_map(|hm| {
                let (bounds, dpi_scale, device_name, is_primary) =
                    get_monitor_bounds_and_dpi(hm)?;
                Some(DisplayTarget {
                    id: format!("display:{}", hm.0 as isize),
                    hmonitor: hm.0 as isize,
                    name: String::new(),
                    device_name,
                    bounds,
                    dpi_scale,
                    is_primary,
                })
            })
            .collect();

        // Sort primary first, then left-to-right
        displays.sort_by(|a, b| {
            b.is_primary
                .cmp(&a.is_primary)
                .then(a.bounds.x.cmp(&b.bounds.x))
                .then(a.bounds.y.cmp(&b.bounds.y))
        });

        for (i, d) in displays.iter_mut().enumerate() {
            let suffix = if d.is_primary { " (Primary)" } else { "" };
            d.name = format!(
                "Display {}{} · {}×{}",
                i + 1,
                suffix,
                d.bounds.width,
                d.bounds.height
            );
        }

        Ok(displays)
    }

    pub fn enumerate_windows() -> Result<Vec<WindowTarget>, CaptureError> {
        ensure_per_monitor_dpi_aware();

        let mut results: Vec<WindowTarget> = Vec::new();
        let self_pid = unsafe { GetCurrentProcessId() };
        struct EnumCtx<'a> {
            list: &'a mut Vec<WindowTarget>,
            self_pid: u32,
        }
        let mut ctx = EnumCtx {
            list: &mut results,
            self_pid,
        };
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut EnumCtx<'_>);
            let list = &mut *ctx.list;

            // Never list Silq's own window (which may have WDA_EXCLUDEFROMCAPTURE enabled)
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == ctx.self_pid {
                return BOOL(1);
            }

            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }

            // Exclude cloaked UWP / background virtual-desktop windows
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast(),
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return BOOL(1);
            }

            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let is_tool = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
            let is_app = (ex_style & WS_EX_APPWINDOW.0) != 0;
            if is_tool && !is_app {
                return BOOL(1);
            }

            let title_len = GetWindowTextLengthW(hwnd);
            if title_len <= 0 {
                return BOOL(1);
            }
            let mut title_buf = vec![0u16; (title_len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut title_buf);
            if copied <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&title_buf[..copied as usize])
                .trim()
                .to_string();
            if title.is_empty() {
                return BOOL(1);
            }

            // Exclude desktop/shell host windows
            let mut class_buf = [0u16; 128];
            let class_len = GetClassNameW(hwnd, &mut class_buf);
            if class_len > 0 {
                let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
                if matches!(
                    class_name.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "Windows.UI.Core.CoreWindow"
                ) {
                    return BOOL(1);
                }
            }

            let Some(bounds) = get_accurate_window_bounds(hwnd) else {
                return BOOL(1);
            };
            if bounds.width < 64 || bounds.height < 64 {
                return BOOL(1);
            }

            let dpi = GetDpiForWindow(hwnd);
            let dpi_scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };

            let process_name = query_process_basename(hwnd).unwrap_or_else(|| "app".to_string());

            list.push(WindowTarget {
                id: format!("window:{}", hwnd.0 as isize),
                hwnd: hwnd.0 as isize,
                title,
                process_name,
                bounds,
                dpi_scale,
            });

            BOOL(1)
        }

        let _ = unsafe {
            EnumWindows(
                Some(enum_proc),
                LPARAM((&mut ctx as *mut EnumCtx<'_>) as isize),
            )
        };

        Ok(results)
    }

    fn query_process_basename(hwnd: HWND) -> Option<String> {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok()
        };
        unsafe {
            let _ = CloseHandle(handle);
        }
        if !ok || len == 0 {
            return None;
        }
        let path_os = OsString::from_wide(&buf[..len as usize]);
        let path = std::path::PathBuf::from(path_os);
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
    }

    struct StagingCopier {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        staging: Option<ID3D11Texture2D>,
        staging_w: u32,
        staging_h: u32,
        output_w: u32,
        output_h: u32,
        crop_offset_x: u32,
        crop_offset_y: u32,
        scratch: Vec<u8>,
    }

    impl StagingCopier {
        fn new(
            device: ID3D11Device,
            context: ID3D11DeviceContext,
            output_w: u32,
            output_h: u32,
            crop_offset_x: u32,
            crop_offset_y: u32,
        ) -> Self {
            Self {
                device,
                context,
                staging: None,
                staging_w: 0,
                staging_h: 0,
                output_w,
                output_h,
                crop_offset_x,
                crop_offset_y,
                scratch: vec![0u8; (output_w as usize) * (output_h as usize) * 4],
            }
        }

        fn ensure_staging(&mut self, w: u32, h: u32) -> windows::core::Result<&ID3D11Texture2D> {
            if self.staging.is_none() || self.staging_w != w || self.staging_h != h {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut tex: Option<ID3D11Texture2D> = None;
                unsafe {
                    self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
                }
                self.staging = tex;
                self.staging_w = w;
                self.staging_h = h;
            }
            Ok(self.staging.as_ref().expect("staging texture created"))
        }

        /// Copies GPU WGC texture to CPU-readable staging texture and blits into a fixed-size
        /// `output_w x output_h` BGRA8 buffer (applying region crop or safe resize padding).
        fn copy_to_bgra(
            &mut self,
            src_tex: &ID3D11Texture2D,
            content_w: u32,
            content_h: u32,
        ) -> windows::core::Result<&[u8]> {
            let mut src_desc = D3D11_TEXTURE2D_DESC::default();
            unsafe {
                src_tex.GetDesc(&mut src_desc);
            }
            let copy_w = content_w.min(src_desc.Width).max(1);
            let copy_h = content_h.min(src_desc.Height).max(1);

            let staging = self.ensure_staging(copy_w, copy_h)?.clone();
            let src_res: ID3D11Resource = src_tex.cast()?;
            let dst_res: ID3D11Resource = staging.cast()?;

            unsafe {
                if copy_w == src_desc.Width && copy_h == src_desc.Height {
                    self.context.CopyResource(&dst_res, &src_res);
                } else {
                    let src_box = D3D11_BOX {
                        left: 0,
                        top: 0,
                        front: 0,
                        right: copy_w,
                        bottom: copy_h,
                        back: 1,
                    };
                    self.context
                        .CopySubresourceRegion(&dst_res, 0, 0, 0, 0, &src_res, 0, Some(&src_box));
                }
            }

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            unsafe {
                self.context
                    .Map(&dst_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            }

            let out_w = self.output_w as usize;
            let out_h = self.output_h as usize;
            let out_stride = out_w * 4;
            let src_stride = mapped.RowPitch as usize;

            let crop_x = (self.crop_offset_x as usize).min(copy_w as usize);
            let crop_y = (self.crop_offset_y as usize).min(copy_h as usize);
            let avail_w = (copy_w as usize).saturating_sub(crop_x);
            let avail_h = (copy_h as usize).saturating_sub(crop_y);
            let blit_w = avail_w.min(out_w);
            let blit_h = avail_h.min(out_h);

            // Clear output buffer if source shrank below locked output dimensions
            if blit_w < out_w || blit_h < out_h {
                self.scratch.fill(0);
            }

            if !mapped.pData.is_null() && blit_w > 0 && blit_h > 0 {
                let src_base = mapped.pData as *const u8;
                let row_bytes = blit_w * 4;
                unsafe {
                    for y in 0..blit_h {
                        let src_ptr = src_base.add((crop_y + y) * src_stride + crop_x * 4);
                        let dst_offset = y * out_stride;
                        std::ptr::copy_nonoverlapping(
                            src_ptr,
                            self.scratch.as_mut_ptr().add(dst_offset),
                            row_bytes,
                        );
                    }
                }
            }

            unsafe {
                self.context.Unmap(&dst_res, 0);
            }

            Ok(&self.scratch)
        }
    }

    fn create_d3d11_device() -> Result<(ID3D11Device, ID3D11DeviceContext), CaptureError> {
        let feature_levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;

        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            let res = unsafe {
                D3D11CreateDevice(
                    None,
                    driver,
                    Default::default(),
                    flags,
                    Some(&feature_levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            if res.is_ok() {
                if let (Some(d), Some(c)) = (device, context) {
                    // Critical for CreateFreeThreaded: DWM & our FrameArrived callback touch D3D11 across threads
                    if let Ok(mt) = d.cast::<ID3D11Multithread>() {
                        unsafe {
                            let _ = mt.SetMultithreadProtected(true);
                        }
                    }
                    return Ok((d, c));
                }
            }
        }

        Err(CaptureError::WindowsApi {
            context: "D3D11CreateDevice",
            detail: "Failed to create hardware or WARP Direct3D 11 device".to_string(),
        })
    }

    fn create_winrt_d3d_device(device: &ID3D11Device) -> Result<IDirect3DDevice, CaptureError> {
        let dxgi: IDXGIDevice = device.cast().map_err(|e| CaptureError::WindowsApi {
            context: "ID3D11Device::cast::<IDXGIDevice>",
            detail: e.to_string(),
        })?;
        let inspectable =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.map_err(|e| {
                CaptureError::WindowsApi {
                    context: "CreateDirect3D11DeviceFromDXGIDevice",
                    detail: e.to_string(),
                }
            })?;
        inspectable.cast().map_err(|e| CaptureError::WindowsApi {
            context: "IDirect3DDevice::cast",
            detail: e.to_string(),
        })
    }

    fn create_capture_item(target: &CaptureTargetRequest) -> Result<GraphicsCaptureItem, CaptureError> {
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| CaptureError::WindowsApi {
                context: "IGraphicsCaptureItemInterop factory",
                detail: e.to_string(),
            })?;

        match *target {
            CaptureTargetRequest::Display { hmonitor }
            | CaptureTargetRequest::Region { hmonitor, .. } => {
                if hmonitor == 0 {
                    return Err(CaptureError::InvalidTarget("HMONITOR is null".to_string()));
                }
                unsafe { interop.CreateForMonitor(HMONITOR(hmonitor as *mut _)) }.map_err(|e| {
                    CaptureError::WindowsApi {
                        context: "IGraphicsCaptureItemInterop::CreateForMonitor",
                        detail: e.to_string(),
                    }
                })
            }
            CaptureTargetRequest::Window { hwnd } => {
                if hwnd == 0 || !unsafe { IsWindow(Some(HWND(hwnd as *mut _))).as_bool() } {
                    return Err(CaptureError::InvalidTarget(format!(
                        "Window HWND {hwnd} is no longer valid"
                    )));
                }
                unsafe { interop.CreateForWindow(HWND(hwnd as *mut _)) }.map_err(|e| {
                    CaptureError::WindowsApi {
                        context: "IGraphicsCaptureItemInterop::CreateForWindow",
                        detail: e.to_string(),
                    }
                })
            }
        }
    }

    pub fn start_wgc_capture(target: CaptureTargetRequest) -> Result<WgcSessionHandle, CaptureError> {
        let mut handle = prepare_wgc_capture(target, Arc::new(OnceLock::new()))?;
        handle.begin_capture()?;
        Ok(handle)
    }

    /// Initializes WGC device, item, frame pool, and callback on an MTA thread without starting
    /// frame delivery yet. Call `handle.begin_capture()` after FFmpeg, input hooks, and the CFR
    /// pacer are armed so `origin` (`t0`) latches directly on the first real WGC frame arrival.
    pub fn prepare_wgc_capture(
        target: CaptureTargetRequest,
        origin: Arc<OnceLock<Instant>>,
    ) -> Result<WgcSessionHandle, CaptureError> {
        ensure_per_monitor_dpi_aware();

        // Resolve initial geometry & label prior to spawning MTA capture thread
        let (initial_bounds, dpi_scale, target_label, crop_offset_x, crop_offset_y, tracked_hwnd) =
            match target {
                CaptureTargetRequest::Display { hmonitor } => {
                    let (bounds, dpi, dev, is_primary) =
                        get_monitor_bounds_and_dpi(HMONITOR(hmonitor as *mut _)).ok_or_else(
                            || {
                                CaptureError::InvalidTarget(format!(
                                    "Display HMONITOR {hmonitor} not found"
                                ))
                            },
                        )?;
                    let label = if is_primary {
                        format!("Primary Display ({dev})")
                    } else {
                        format!("Display ({dev})")
                    };
                    (bounds, dpi, label, 0u32, 0u32, None)
                }
                CaptureTargetRequest::Window { hwnd } => {
                    let h = HWND(hwnd as *mut _);
                    let bounds = get_accurate_window_bounds(h).ok_or_else(|| {
                        CaptureError::InvalidTarget(format!("Window HWND {hwnd} bounds unavailable"))
                    })?;
                    let dpi_raw = unsafe { GetDpiForWindow(h) };
                    let dpi = if dpi_raw > 0 { dpi_raw as f64 / 96.0 } else { 1.0 };
                    let title_len = unsafe { GetWindowTextLengthW(h) };
                    let title = if title_len > 0 {
                        let mut buf = vec![0u16; (title_len + 1) as usize];
                        let n = unsafe { GetWindowTextW(h, &mut buf) };
                        String::from_utf16_lossy(&buf[..n.max(0) as usize])
                    } else {
                        format!("Window {hwnd}")
                    };
                    (bounds, dpi, title, 0u32, 0u32, Some(hwnd))
                }
                CaptureTargetRequest::Region {
                    hmonitor,
                    x,
                    y,
                    width,
                    height,
                } => {
                    let (mon_bounds, dpi, dev, _) =
                        get_monitor_bounds_and_dpi(HMONITOR(hmonitor as *mut _)).ok_or_else(
                            || {
                                CaptureError::InvalidTarget(format!(
                                    "Region parent display {hmonitor} not found"
                                ))
                            },
                        )?;
                    let (reg_bounds, off_x, off_y) = crate::capture::region::clamp_region_to_monitor(
                        CaptureBounds::new(x, y, width, height),
                        mon_bounds,
                    )
                    .ok_or_else(|| {
                        CaptureError::InvalidTarget(
                            "Capture region must be at least 32x32 inside the monitor bounds"
                                .to_string(),
                        )
                    })?;
                    (
                        reg_bounds,
                        dpi,
                        format!("Region {}×{} ({dev})", reg_bounds.width, reg_bounds.height),
                        off_x,
                        off_y,
                        None,
                    )
                }
            };

        let stop_flag = Arc::new(AtomicBool::new(false));
        let callbacks_fired = Arc::new(AtomicU64::new(0));
        let last_cb_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let (start_tx, start_rx) = bounded::<()>(1);
        let (start_ack_tx, start_ack_rx) = bounded::<Result<(), CaptureError>>(1);
        let (stop_tx, stop_rx) = bounded::<()>(1);
        let (init_tx, init_rx) =
            bounded::<Result<(WgcInitInfo, SharedFrameSlot, Arc<Mutex<CaptureBounds>>), CaptureError>>(1);

        let stop_flag_worker = Arc::clone(&stop_flag);
        let callbacks_worker = Arc::clone(&callbacks_fired);
        let last_err_worker = Arc::clone(&last_cb_error);
        let origin_worker = Arc::clone(&origin);
        let worker = thread::Builder::new()
            .name("silq-wgc-capture".to_string())
            .spawn(move || {
                // Lock physical DPI awareness explicitly on the WGC capture thread
                ensure_thread_per_monitor_dpi_aware();
                // Dedicated MTA thread so WGC never depends on a UI DispatcherQueue
                let ro_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

                let setup_res = (|| -> Result<
                    (
                        GraphicsCaptureItem,
                        Direct3D11CaptureFramePool,
                        GraphicsCaptureSession,
                        i64,
                        WgcInitInfo,
                        SharedFrameSlot,
                        Arc<Mutex<CaptureBounds>>,
                    ),
                    CaptureError,
                > {
                    let (d3d_device, d3d_context) = create_d3d11_device()?;
                    let winrt_device = create_winrt_d3d_device(&d3d_device)?;
                    let item = create_capture_item(&target)?;
                    let item_size = item.Size().map_err(|e| CaptureError::WindowsApi {
                        context: "GraphicsCaptureItem::Size",
                        detail: e.to_string(),
                    })?;

                    let (out_w, out_h) = match target {
                        CaptureTargetRequest::Region { .. } => {
                            (initial_bounds.width, initial_bounds.height)
                        }
                        _ => (
                            (item_size.Width.max(1)) as u32,
                            (item_size.Height.max(1)) as u32,
                        ),
                    };

                    let effective_bounds = match target {
                        CaptureTargetRequest::Region { .. } => initial_bounds,
                        _ => CaptureBounds::new(
                            initial_bounds.x,
                            initial_bounds.y,
                            out_w,
                            out_h,
                        ),
                    };

                    let frame_slot: SharedFrameSlot = Arc::new((
                        Mutex::new(LatestFrame {
                            width: out_w,
                            height: out_h,
                            bgra: vec![0u8; (out_w as usize) * (out_h as usize) * 4],
                            seq: 0,
                        }),
                        Condvar::new(),
                    ));
                    let live_bounds = Arc::new(Mutex::new(effective_bounds));

                    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                        &winrt_device,
                        DirectXPixelFormat::B8G8R8A8UIntNormalized,
                        2,
                        item_size,
                    )
                    .map_err(|e| CaptureError::WindowsApi {
                        context: "Direct3D11CaptureFramePool::CreateFreeThreaded",
                        detail: e.to_string(),
                    })?;

                    let session = pool.CreateCaptureSession(&item).map_err(|e| {
                        CaptureError::WindowsApi {
                            context: "CreateCaptureSession",
                            detail: e.to_string(),
                        }
                    })?;

                    let mut warnings = Vec::new();
                    if let Err(e) = session.SetIsCursorCaptureEnabled(false) {
                        warnings.push(format!(
                            "Could not hide OS cursor via WGC (older Windows build): {e}"
                        ));
                    }
                    // Disable yellow capture border on Windows 11 / supported Windows 10 builds
                    if let Err(e) = session.SetIsBorderRequired(false) {
                        warnings.push(format!(
                            "Borderless WGC capture unavailable on this Windows build (falling back): {e}"
                        ));
                    }

                    /// Serialized MTA-agile COM/D3D11 state accessed exclusively under a Mutex
                    /// from WGC's free-threaded `FrameArrived` threadpool callback.
                    struct MtaCallbackState {
                        copier: StagingCopier,
                        winrt_device: IDirect3DDevice,
                        last_pool_size: SizeInt32,
                    }
                    unsafe impl Send for MtaCallbackState {}

                    let cb_state = Arc::new(Mutex::new(MtaCallbackState {
                        copier: StagingCopier::new(
                            d3d_device,
                            d3d_context,
                            out_w,
                            out_h,
                            crop_offset_x,
                            crop_offset_y,
                        ),
                        winrt_device,
                        last_pool_size: item_size,
                    }));
                    let slot_cb = Arc::clone(&frame_slot);
                    let bounds_cb = Arc::clone(&live_bounds);
                    let stop_cb = Arc::clone(&stop_flag_worker);
                    let cb_count = Arc::clone(&callbacks_worker);
                    let cb_err = Arc::clone(&last_err_worker);
                    let origin_cb = Arc::clone(&origin_worker);

                    let token = pool
                        .FrameArrived(&TypedEventHandler::new(
                            move |sender: windows::core::Ref<Direct3D11CaptureFramePool>,
                                  _args: windows::core::Ref<IInspectable>| {
                                ensure_thread_per_monitor_dpi_aware();
                                cb_count.fetch_add(1, Ordering::Relaxed);
                                if stop_cb.load(Ordering::Relaxed) {
                                    return Ok(());
                                }
                                let record_err = |msg: String| {
                                    if let Ok(mut g) = cb_err.lock() {
                                        *g = Some(msg);
                                    }
                                };
                                let Some(pool_ref) = sender.as_ref() else {
                                    record_err("sender pool_ref was None".to_string());
                                    return Ok(());
                                };
                                let frame = match pool_ref.TryGetNextFrame() {
                                    Ok(f) => f,
                                    Err(e) => {
                                        record_err(format!("TryGetNextFrame: {e}"));
                                        return Ok(());
                                    }
                                };

                                let content_size: SizeInt32 = match frame.ContentSize() {
                                    Ok(s) => s,
                                    Err(e) => {
                                        record_err(format!("ContentSize: {e}"));
                                        let _ = frame.Close();
                                        return Ok(());
                                    }
                                };

                                // Track dynamic window moves/resizes via DWMWA_EXTENDED_FRAME_BOUNDS
                                if let Some(hwnd_raw) = tracked_hwnd {
                                    if let Some(updated) =
                                        get_accurate_window_bounds(HWND(hwnd_raw as *mut _))
                                    {
                                        if let Ok(mut b) = bounds_cb.lock() {
                                            *b = updated;
                                        }
                                    }
                                }

                                if let Ok(mut state) = cb_state.lock() {
                                    let need_recreate = state.last_pool_size.Width
                                        != content_size.Width
                                        || state.last_pool_size.Height != content_size.Height;
                                    if need_recreate {
                                        state.last_pool_size = content_size;
                                    }

                                    let copy_res: Result<(), String> = (|| {
                                        let surface = frame
                                            .Surface()
                                            .map_err(|e| format!("Surface: {e}"))?;
                                        let access: IDirect3DDxgiInterfaceAccess = surface
                                            .cast()
                                            .map_err(|e| format!("cast IDirect3DDxgiInterfaceAccess: {e}"))?;
                                        let tex: ID3D11Texture2D = unsafe { access.GetInterface() }
                                            .map_err(|e| format!("GetInterface ID3D11Texture2D: {e}"))?;
                                        let bgra_slice = state
                                            .copier
                                            .copy_to_bgra(
                                                &tex,
                                                content_size.Width.max(1) as u32,
                                                content_size.Height.max(1) as u32,
                                            )
                                            .map_err(|e| format!("copy_to_bgra: {e}"))?;
                                        let (lock, cvar) = &*slot_cb;
                                        if let Ok(mut latest) = lock.lock() {
                                            if latest.bgra.len() == bgra_slice.len() {
                                                latest.bgra.copy_from_slice(bgra_slice);
                                                let prev_seq = latest.seq;
                                                latest.seq = latest.seq.wrapping_add(1);
                                                if prev_seq == 0 {
                                                    // Latch shared monotonic origin `t0` on the exact arrival
                                                    // of the first real WGC frame so events.json matches raw.mp4 frame 0.
                                                    let _ = origin_cb.set(Instant::now());
                                                }
                                                cvar.notify_all();
                                            }
                                        }
                                        Ok(())
                                    })();
                                    if let Err(msg) = copy_res {
                                        record_err(msg);
                                    }

                                    if need_recreate
                                        && content_size.Width > 0
                                        && content_size.Height > 0
                                    {
                                        let _ = pool_ref.Recreate(
                                            &state.winrt_device,
                                            DirectXPixelFormat::B8G8R8A8UIntNormalized,
                                            2,
                                            content_size,
                                        );
                                    }
                                }

                                let _ = frame.Close();
                                Ok(())
                            },
                        ))
                        .map_err(|e| CaptureError::WindowsApi {
                            context: "Direct3D11CaptureFramePool::FrameArrived",
                            detail: e.to_string(),
                        })?;

                    let info = WgcInitInfo {
                        width: out_w,
                        height: out_h,
                        dpi_scale,
                        target_label,
                        initial_bounds: effective_bounds,
                        warnings,
                    };

                    // Keep `item` alive for the full lifetime of the capture session!
                    Ok((item, pool, session, token, info, frame_slot, live_bounds))
                })();

                match setup_res {
                    Ok((_item, pool, session, token, info, frame_slot, live_bounds)) => {
                        let _ = init_tx.send(Ok((info, frame_slot, live_bounds)));
                        // Wait for caller to arm FFmpeg, input hooks, and CFR pacer before StartCapture()
                        if start_rx.recv().is_ok() && !stop_flag_worker.load(Ordering::Relaxed) {
                            let start_res = session.StartCapture().map_err(|e| {
                                CaptureError::WindowsApi {
                                    context: "GraphicsCaptureSession::StartCapture",
                                    detail: e.to_string(),
                                }
                            });
                            let started_ok = start_res.is_ok();
                            let _ = start_ack_tx.send(start_res);
                            if started_ok {
                                // Keep WGC item, pool, and session alive on this MTA thread until stop arrives
                                let _ = stop_rx.recv();
                            }
                        }
                        let _ = pool.RemoveFrameArrived(token);
                        let _ = session.Close();
                        let _ = pool.Close();
                    }
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                    }
                }

                if ro_ok {
                    unsafe {
                        RoUninitialize();
                    }
                }
            })
            .map_err(CaptureError::Io)?;

        let (info, frame_slot, live_bounds) = init_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| CaptureError::WindowsApi {
                context: "WGC init channel",
                detail: "Timed out initializing WGC capture thread".to_string(),
            })??;

        Ok(WgcSessionHandle {
            info,
            frame_slot,
            live_bounds,
            origin,
            callbacks_fired,
            last_cb_error,
            stop_flag,
            start_tx: Some(start_tx),
            start_ack_rx: Some(start_ack_rx),
            stop_tx: Some(stop_tx),
            worker: Some(worker),
        })
    }

    /// Refreshes window bounds directly via `DWMWA_EXTENDED_FRAME_BOUNDS` (used when the window moves
    /// even if its interior pixels haven't repainted).
    pub fn refresh_window_bounds(hwnd: isize) -> Option<CaptureBounds> {
        ensure_thread_per_monitor_dpi_aware();
        get_accurate_window_bounds(HWND(hwnd as *mut _))
    }
}

#[cfg(windows)]
pub use win_impl::{
    ensure_per_monitor_dpi_aware, ensure_thread_per_monitor_dpi_aware, enumerate_displays,
    enumerate_windows, prepare_wgc_capture, refresh_window_bounds, start_wgc_capture,
};

#[cfg(not(windows))]
pub fn ensure_per_monitor_dpi_aware() {}

#[cfg(not(windows))]
pub fn ensure_thread_per_monitor_dpi_aware() {}

#[cfg(not(windows))]
pub fn enumerate_displays() -> Result<Vec<DisplayTarget>, CaptureError> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub fn enumerate_windows() -> Result<Vec<WindowTarget>, CaptureError> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub fn refresh_window_bounds(_hwnd: isize) -> Option<CaptureBounds> {
    None
}

#[cfg(not(windows))]
pub fn prepare_wgc_capture(
    _target: CaptureTargetRequest,
    _origin: Arc<OnceLock<Instant>>,
) -> Result<WgcSessionHandle, CaptureError> {
    Err(CaptureError::WindowsApi {
        context: "WGC",
        detail: "Windows Graphics Capture is only supported on Windows".to_string(),
    })
}

#[cfg(not(windows))]
pub fn start_wgc_capture(_target: CaptureTargetRequest) -> Result<WgcSessionHandle, CaptureError> {
    Err(CaptureError::WindowsApi {
        context: "WGC",
        detail: "Windows Graphics Capture is only supported on Windows".to_string(),
    })
}
