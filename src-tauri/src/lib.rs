pub mod capture;
pub mod export;
pub mod hotkey;
pub mod motion;
pub mod project;
pub mod render;
pub mod window;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::{Emitter, Manager};

use capture::countdown::{run_countdown_blocking, CountdownManager};
use capture::region::{
    get_virtual_screen_bounds as query_virtual_screen_bounds, map_region_to_display,
    MappedRegionTarget, REGION_CANCELLED_EVENT, REGION_SELECTED_EVENT,
};
use capture::session::CaptureManager;
use capture::{CaptureBounds, CaptureTargets, RecordingConfig, RecordingResult, RecordingStatus};
use export::ffmpeg_setup::{
    download_and_install_ffmpeg, FfmpegSetupManager, FFMPEG_SETUP_PROGRESS_EVENT,
};
use export::{ExportFormat, ExportManager, ExportRequest, ExportResult, FfmpegStatus};
use hotkey::GlobalHotkeyGuard;
use motion::{detect_dead_air_segments, plan_auto_zoom, suggest_dead_air_trim, MotionEvaluator};
use project::defaults::{
    load_user_defaults, reset_user_defaults, save_user_defaults, UserStyleDefaults,
};
use project::schema::{
    FrameState, MotionSettings, ProjectSettings, RecordingEvents, SpeedSegment, TrimRange,
    ZoomSegment,
};
use project::storage::{
    default_projects_root, list_recent_projects as scan_recent_projects, suggest_export_path,
    LoadedProject, ProjectBundle, RecentProjectSummary,
};

pub const EXPORT_PROGRESS_EVENT: &str = "silq://export-progress";

#[tauri::command]
fn default_project_settings() -> ProjectSettings {
    ProjectSettings::default()
}

#[tauri::command]
fn generate_auto_zoom(events: RecordingEvents, motion: MotionSettings) -> Vec<ZoomSegment> {
    plan_auto_zoom(&events, &motion)
}

#[tauri::command]
fn detect_dead_air(
    events: RecordingEvents,
    min_idle_sec: Option<f64>,
    speed: Option<f64>,
) -> Vec<SpeedSegment> {
    detect_dead_air_segments(&events, min_idle_sec.unwrap_or(2.5), speed.unwrap_or(2.5))
}

#[tauri::command]
fn suggest_trim_silence(events: RecordingEvents) -> Option<TrimRange> {
    suggest_dead_air_trim(&events, 0.9)
}

#[tauri::command]
fn evaluate_frame(events: RecordingEvents, project: ProjectSettings, t_sec: f64) -> FrameState {
    let evaluator = MotionEvaluator::new(&events, &project);
    evaluator.evaluate_frame(t_sec)
}

#[tauri::command]
fn evaluate_timeline(
    events: RecordingEvents,
    project: ProjectSettings,
    start_sec: f64,
    end_sec: f64,
    fps: f64,
) -> Vec<FrameState> {
    let evaluator = MotionEvaluator::new(&events, &project);
    evaluator.evaluate_range(start_sec, end_sec, fps)
}

#[tauri::command]
fn list_capture_targets() -> Result<CaptureTargets, String> {
    capture::wgc::list_capture_targets().map_err(|e| e.to_string())
}

#[tauri::command]
fn start_recording(
    state: tauri::State<'_, CaptureManager>,
    config: RecordingConfig,
) -> Result<RecordingStatus, String> {
    state.start_recording(config).map_err(|e| e.to_string())
}

#[tauri::command]
fn stop_recording(state: tauri::State<'_, CaptureManager>) -> Result<RecordingResult, String> {
    state.stop_recording().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_recording_status(state: tauri::State<'_, CaptureManager>) -> RecordingStatus {
    state.status()
}

#[tauri::command]
fn check_ffmpeg_status() -> FfmpegStatus {
    export::ffmpeg::check_ffmpeg_status()
}

#[tauri::command]
async fn download_ffmpeg(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<FfmpegSetupManager>>,
) -> Result<FfmpegStatus, String> {
    let manager = Arc::clone(&*state);
    tauri::async_runtime::spawn_blocking(move || {
        let guard = manager.begin()?;
        let cancel_flag = guard.cancel_flag();
        download_and_install_ffmpeg(cancel_flag, |progress| {
            let _ = app.emit(FFMPEG_SETUP_PROGRESS_EVENT, &progress);
        })
    })
    .await
    .map_err(|e| format!("FFmpeg installer worker failed: {e}"))?
}

#[tauri::command]
fn cancel_ffmpeg_download(state: tauri::State<'_, Arc<FfmpegSetupManager>>) -> bool {
    state.cancel()
}

#[tauri::command]
fn get_virtual_screen_bounds() -> CaptureBounds {
    query_virtual_screen_bounds()
}

#[tauri::command]
fn open_region_selector(app: tauri::AppHandle) -> Result<CaptureBounds, String> {
    window::open_region_selector_window(&app)
}

#[tauri::command]
fn confirm_region_selection(
    app: tauri::AppHandle,
    rect: CaptureBounds,
) -> Result<MappedRegionTarget, String> {
    let displays = capture::wgc::enumerate_displays().map_err(|e| e.to_string())?;
    let mapped = map_region_to_display(rect, &displays).map_err(|e| e.to_string())?;
    window::close_region_selector_window(&app);
    let _ = app.emit(REGION_SELECTED_EVENT, &mapped);
    Ok(mapped)
}

#[tauri::command]
fn cancel_region_selection(app: tauri::AppHandle) {
    window::close_region_selector_window(&app);
    let _ = app.emit(REGION_CANCELLED_EVENT, ());
}

#[tauri::command]
async fn run_recording_countdown(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<CountdownManager>>,
    seconds: Option<u32>,
    center_x: Option<i32>,
    center_y: Option<i32>,
) -> Result<bool, String> {
    let manager = Arc::clone(&*state);
    let secs = seconds.unwrap_or(3).clamp(1, 10);
    let center = match (center_x, center_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let guard = manager.begin()?;
        let cancel_flag = guard.cancel_flag();
        run_countdown_blocking(&app, secs, center, cancel_flag)
    })
    .await
    .map_err(|e| format!("Countdown task failed: {e}"))?
}

#[tauri::command]
fn cancel_recording_countdown(state: tauri::State<'_, Arc<CountdownManager>>) -> bool {
    state.cancel()
}

#[tauri::command]
fn load_default_settings() -> UserStyleDefaults {
    load_user_defaults()
}

#[tauri::command]
fn save_default_settings(
    project: ProjectSettings,
    countdown_enabled: Option<bool>,
    language: Option<String>,
) -> Result<UserStyleDefaults, String> {
    let existing = load_user_defaults();
    let mut defaults = UserStyleDefaults::from_project(
        &project,
        countdown_enabled.unwrap_or(existing.countdown_enabled),
    );
    defaults.language = language.unwrap_or(existing.language);
    save_user_defaults(&defaults).map_err(|e| e.to_string())?;
    Ok(defaults)
}

#[tauri::command]
fn reset_default_settings() -> Result<UserStyleDefaults, String> {
    reset_user_defaults().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_countdown_default(enabled: bool) -> Result<UserStyleDefaults, String> {
    let mut defaults = load_user_defaults();
    defaults.countdown_enabled = enabled;
    save_user_defaults(&defaults).map_err(|e| e.to_string())?;
    Ok(defaults)
}

#[tauri::command]
fn set_language_default(language: String) -> Result<UserStyleDefaults, String> {
    let normalized = match language.as_str() {
        "en" | "ar" | "de" | "fr" | "zh" | "hi" => language,
        _ => "en".to_string(),
    };
    let mut defaults = load_user_defaults();
    defaults.language = normalized;
    save_user_defaults(&defaults).map_err(|e| e.to_string())?;
    Ok(defaults)
}

#[tauri::command]
async fn start_export(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<ExportManager>>,
    request: ExportRequest,
) -> Result<ExportResult, String> {
    let manager = Arc::clone(&*state);
    tauri::async_runtime::spawn_blocking(move || {
        let guard = manager.begin().map_err(|e| e.to_string())?;
        let cancel_flag = guard.cancel_flag();
        export::pipeline::run_export_pipeline(&request, cancel_flag, |progress| {
            let _ = app.emit(EXPORT_PROGRESS_EVENT, &progress);
        })
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Export worker failed: {e}"))?
}

#[tauri::command]
fn cancel_export(state: tauri::State<'_, Arc<ExportManager>>) -> bool {
    state.cancel()
}

#[tauri::command]
fn copy_file_to_clipboard(path: String) -> Result<String, String> {
    export::clipboard::copy_file_to_clipboard(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    export::clipboard::reveal_in_explorer(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_exclude_from_capture(
    window: tauri::WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    window::set_window_exclude_from_capture(&window, enabled)
}

#[tauri::command]
fn list_recent_projects() -> Result<Vec<RecentProjectSummary>, String> {
    scan_recent_projects().map_err(|e| e.to_string())
}

#[tauri::command]
fn load_project(project_dir: String) -> Result<LoadedProject, String> {
    let bundle = ProjectBundle::new(project_dir);
    bundle.load_full().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_project_settings(project_dir: String, project: ProjectSettings) -> Result<(), String> {
    let bundle = ProjectBundle::new(project_dir);
    bundle.save_project(&project).map_err(|e| e.to_string())
}

#[tauri::command]
fn default_export_path(project_name: String, format: ExportFormat) -> String {
    suggest_export_path(&project_name, format)
        .to_string_lossy()
        .into_owned()
}

#[tauri::command]
fn read_click_sfx_bytes(
    preset: Option<String>,
    custom_path: Option<String>,
) -> Result<Vec<u8>, String> {
    export::sfx_mixer::load_click_sfx_wav_bytes(
        preset.as_deref().unwrap_or("default"),
        custom_path.as_deref(),
    )
}

#[tauri::command]
fn read_zoom_sfx_bytes(custom_path: Option<String>) -> Result<Option<Vec<u8>>, String> {
    export::sfx_mixer::load_zoom_sfx_wav_bytes(custom_path.as_deref())
}

#[tauri::command]
async fn pick_click_sfx_file() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(pick_wav_file_native)
        .await
        .map_err(|e| format!("File picker task failed: {e}"))?
}

#[tauri::command]
async fn pick_export_folder() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(pick_folder_native)
        .await
        .map_err(|e| format!("Folder picker task failed: {e}"))?
}

#[tauri::command]
fn open_recordings_folder() -> Result<(), String> {
    let dir = default_projects_root();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed opening recordings folder: {e}"))?;
    }
    Ok(())
}

#[cfg(windows)]
fn pick_wav_file_native() -> Result<Option<String>, String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
    };

    let com_ok = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok()
    };

    let res = (|| -> Result<Option<String>, String> {
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL) }
                .map_err(|e| format!("Failed creating FileOpenDialog: {e}"))?;

        let name: Vec<u16> = "WAV Audio (*.wav)\0".encode_utf16().collect();
        let spec: Vec<u16> = "*.wav\0".encode_utf16().collect();
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(spec.as_ptr()),
        }];

        unsafe {
            let _ = dialog.SetFileTypes(&filters);
            let _ = dialog.SetFileTypeIndex(1);
            let title: Vec<u16> = "Select Click Sound (.wav)\0".encode_utf16().collect();
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
            let opts = dialog.GetOptions().unwrap_or_default();
            let _ = dialog.SetOptions(opts | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM);

            if let Err(err) = dialog.Show(None) {
                if err.code() == ERROR_CANCELLED.to_hresult() {
                    return Ok(None);
                }
                return Err(format!("File dialog failed: {err}"));
            }

            let item = dialog
                .GetResult()
                .map_err(|e| format!("Failed reading selected file: {e}"))?;
            let pwstr: PWSTR = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|e| format!("Failed reading file path: {e}"))?;
            let path_str = pwstr
                .to_string()
                .map_err(|e| format!("Invalid UTF-16 path: {e}"))?;
            CoTaskMemFree(Some(pwstr.0.cast()));
            Ok(Some(path_str))
        }
    })();

    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }

    res
}

#[cfg(windows)]
fn pick_folder_native() -> Result<Option<String>, String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    let com_ok = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok()
    };

    let res = (|| -> Result<Option<String>, String> {
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL) }
                .map_err(|e| format!("Failed creating FolderDialog: {e}"))?;

        unsafe {
            let title: Vec<u16> = "Choose Export Folder\0".encode_utf16().collect();
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
            let opts = dialog.GetOptions().unwrap_or_default();
            let _ = dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);

            if let Err(err) = dialog.Show(None) {
                if err.code() == ERROR_CANCELLED.to_hresult() {
                    return Ok(None);
                }
                return Err(format!("Folder dialog failed: {err}"));
            }

            let item = dialog
                .GetResult()
                .map_err(|e| format!("Failed reading selected folder: {e}"))?;
            let pwstr: PWSTR = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|e| format!("Failed reading folder path: {e}"))?;
            let path_str = pwstr
                .to_string()
                .map_err(|e| format!("Invalid UTF-16 folder path: {e}"))?;
            CoTaskMemFree(Some(pwstr.0.cast()));
            Ok(Some(path_str))
        }
    })();

    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }

    res
}

#[cfg(not(windows))]
fn pick_wav_file_native() -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(not(windows))]
fn pick_folder_native() -> Result<Option<String>, String> {
    Ok(None)
}

struct HotkeyState(Mutex<Option<GlobalHotkeyGuard>>);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    capture::wgc::ensure_per_monitor_dpi_aware();

    let app = tauri::Builder::default()
        .manage(CaptureManager::new())
        .manage(Arc::new(ExportManager::new()))
        .manage(Arc::new(FfmpegSetupManager::new()))
        .manage(Arc::new(CountdownManager::new()))
        .setup(|app| {
            let guard = GlobalHotkeyGuard::start(app.handle().clone());
            app.manage(HotkeyState(Mutex::new(Some(guard))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            default_project_settings,
            generate_auto_zoom,
            detect_dead_air,
            suggest_trim_silence,
            evaluate_frame,
            evaluate_timeline,
            list_capture_targets,
            start_recording,
            stop_recording,
            get_recording_status,
            check_ffmpeg_status,
            download_ffmpeg,
            cancel_ffmpeg_download,
            get_virtual_screen_bounds,
            open_region_selector,
            confirm_region_selection,
            cancel_region_selection,
            run_recording_countdown,
            cancel_recording_countdown,
            load_default_settings,
            save_default_settings,
            reset_default_settings,
            set_countdown_default,
            set_language_default,
            start_export,
            cancel_export,
            copy_file_to_clipboard,
            reveal_in_explorer,
            set_exclude_from_capture,
            list_recent_projects,
            load_project,
            save_project_settings,
            default_export_path,
            read_click_sfx_bytes,
            read_zoom_sfx_bytes,
            pick_click_sfx_file,
            pick_export_folder,
            open_recordings_folder
        ])
        .build(tauri::generate_context!())
        .expect("error while building Silq");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(hk) = app_handle.try_state::<HotkeyState>() {
                if let Ok(mut guard) = hk.0.lock() {
                    if let Some(mut g) = guard.take() {
                        g.shutdown();
                    }
                }
            }
        }
    });
}
