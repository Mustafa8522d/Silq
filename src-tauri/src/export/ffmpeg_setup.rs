use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use crate::capture::encoder::{invalidate_ffmpeg_cache, managed_ffmpeg_bin_dir};
use crate::export::ffmpeg::{check_ffmpeg_status, configure_no_window};
use crate::export::FfmpegStatus;

pub const FFMPEG_SETUP_PROGRESS_EVENT: &str = "silq://ffmpeg-setup-progress";

/// Official Windows FFmpeg essentials zip URLs (primary + reliable GitHub fallback).
pub const FFMPEG_DOWNLOAD_URLS: &[&str] = &[
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FfmpegSetupProgress {
    /// `"downloading"` | `"extracting"` | `"verifying"` | `"completed"` | `"cancelled"`
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f64,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedFfmpegBinaries {
    pub ffmpeg_path: PathBuf,
    pub ffprobe_path: PathBuf,
}

/// Manages single-flight 1-click FFmpeg installation with atomic cancellation.
#[derive(Default)]
pub struct FfmpegSetupManager {
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl FfmpegSetupManager {
    pub fn new() -> Self {
        Self {
            active_cancel: Mutex::new(None),
        }
    }

    pub fn begin(&self) -> Result<FfmpegSetupGuard<'_>, String> {
        let mut guard = self.active_cancel.lock().unwrap();
        if guard.is_some() {
            return Err("FFmpeg installation is already in progress".to_string());
        }
        let flag = Arc::new(AtomicBool::new(false));
        *guard = Some(Arc::clone(&flag));
        Ok(FfmpegSetupGuard {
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

pub struct FfmpegSetupGuard<'a> {
    manager: &'a FfmpegSetupManager,
    cancel_flag: Arc<AtomicBool>,
}

impl FfmpegSetupGuard<'_> {
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel_flag)
    }
}

impl Drop for FfmpegSetupGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.manager.active_cancel.lock() {
            *guard = None;
        }
    }
}

struct FileCleanupGuard(Option<PathBuf>);

impl FileCleanupGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }
}

impl Drop for FileCleanupGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}

/// Extracts ONLY `ffmpeg.exe` and `ffprobe.exe` from a Windows FFmpeg release archive
/// atomically (writes `.tmp` sibling -> replaces destination), cleaning up partial `.tmp` files on error/cancel.
pub fn extract_ffmpeg_binaries_from_zip<F>(
    zip_path: &Path,
    dest_dir: &Path,
    cancel_flag: &AtomicBool,
    mut on_progress: F,
) -> Result<ExtractedFfmpegBinaries, String>
where
    F: FnMut(&str, f64),
{
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed creating FFmpeg directory '{}': {e}", dest_dir.display()))?;

    let file = File::open(zip_path)
        .map_err(|e| format!("Failed opening FFmpeg archive '{}': {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Downloaded FFmpeg archive is corrupt or invalid ZIP: {e}"))?;

    let mut ffmpeg_entry_idx: Option<usize> = None;
    let mut ffprobe_entry_idx: Option<usize> = None;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry #{i}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let normalized = entry.name().replace('\\', "/").to_ascii_lowercase();
        let file_name = normalized.rsplit('/').next().unwrap_or("");
        if file_name == "ffmpeg.exe" && ffmpeg_entry_idx.is_none() {
            ffmpeg_entry_idx = Some(i);
        } else if file_name == "ffprobe.exe" && ffprobe_entry_idx.is_none() {
            ffprobe_entry_idx = Some(i);
        }
    }

    let ffmpeg_idx = ffmpeg_entry_idx
        .ok_or_else(|| "FFmpeg ZIP archive does not contain ffmpeg.exe".to_string())?;
    let ffprobe_idx = ffprobe_entry_idx
        .ok_or_else(|| "FFmpeg ZIP archive does not contain ffprobe.exe".to_string())?;

    let targets = [
        (ffmpeg_idx, "ffmpeg.exe", 84.0),
        (ffprobe_idx, "ffprobe.exe", 92.0),
    ];

    let mut extracted_paths: Vec<PathBuf> = Vec::with_capacity(2);
    for (entry_idx, bin_name, pct) in targets {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err("FFmpeg installation cancelled".to_string());
        }
        on_progress(&format!("Extracting {bin_name}…"), pct);

        let dest_path = dest_dir.join(bin_name);
        let tmp_path = dest_dir.join(format!("{bin_name}.tmp"));
        let mut tmp_guard = FileCleanupGuard::new(tmp_path.clone());

        {
            let mut zip_entry = archive
                .by_index(entry_idx)
                .map_err(|e| format!("Failed reading {bin_name} from ZIP: {e}"))?;
            let mut out_file = File::create(&tmp_path)
                .map_err(|e| format!("Failed creating temp file '{}': {e}", tmp_path.display()))?;

            let mut buf = [0u8; 64 * 1024];
            loop {
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err("FFmpeg installation cancelled".to_string());
                }
                let n = zip_entry
                    .read(&mut buf)
                    .map_err(|e| format!("Failed decompressing {bin_name}: {e}"))?;
                if n == 0 {
                    break;
                }
                out_file
                    .write_all(&buf[..n])
                    .map_err(|e| format!("Failed writing {bin_name}: {e}"))?;
            }
            out_file
                .flush()
                .map_err(|e| format!("Failed flushing {bin_name}: {e}"))?;
        }

        // Atomic swap into destination (Windows rename requires target absent)
        if dest_path.exists() {
            fs::remove_file(&dest_path)
                .map_err(|e| format!("Failed replacing existing '{}': {e}", dest_path.display()))?;
        }
        fs::rename(&tmp_path, &dest_path).map_err(|e| {
            format!(
                "Failed moving '{}' into '{}': {e}",
                tmp_path.display(),
                dest_path.display()
            )
        })?;
        // Disarm cleanup guard after rename succeeded
        tmp_guard.0 = None;
        extracted_paths.push(dest_path);
    }

    Ok(ExtractedFfmpegBinaries {
        ffmpeg_path: extracted_paths[0].clone(),
        ffprobe_path: extracted_paths[1].clone(),
    })
}

/// Verifies an installed `ffmpeg.exe` binary runs cleanly (`-version`) without spawning a console window.
pub fn verify_ffmpeg_binary(ffmpeg_bin: &Path) -> Result<String, String> {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_no_window(&mut cmd);

    let out = cmd
        .output()
        .map_err(|e| format!("Failed executing '{}': {e}", ffmpeg_bin.display()))?;
    if !out.status.success() {
        return Err(format!(
            "FFmpeg verification exited with status {}",
            out.status
        ));
    }
    let first_line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("ffmpeg")
        .trim()
        .to_string();
    Ok(first_line)
}

/// Downloads and installs FFmpeg (`ffmpeg.exe` + `ffprobe.exe`) into `%LOCALAPPDATA%\Silq\bin`,
/// streaming live progress, cleaning up the archive unconditionally, and refreshing encoder detection.
pub fn download_and_install_ffmpeg<F>(
    cancel_flag: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<FfmpegStatus, String>
where
    F: FnMut(FfmpegSetupProgress),
{
    let dest_dir = managed_ffmpeg_bin_dir();
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Failed creating '{}': {e}", dest_dir.display()))?;

    let unique = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let zip_path = dest_dir.join(format!(".silq_ffmpeg_download_{unique}.zip"));
    let _zip_cleanup = FileCleanupGuard::new(zip_path.clone());

    on_progress(FfmpegSetupProgress {
        stage: "downloading".to_string(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 0.0,
        detail: "Connecting to FFmpeg mirror…".to_string(),
    });

    let mut last_download_err = String::new();
    let mut downloaded_ok = false;

    for (idx, url) in FFMPEG_DOWNLOAD_URLS.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            on_progress(FfmpegSetupProgress {
                stage: "cancelled".to_string(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: 0.0,
                detail: "Installation cancelled".to_string(),
            });
            return Err("FFmpeg installation cancelled".to_string());
        }

        match download_file_streaming(url, &zip_path, &cancel_flag, |done, total| {
            let pct = match total {
                Some(t) if t > 0 => ((done as f64 / t as f64) * 80.0).min(80.0),
                _ => 25.0,
            };
            let mb_done = done as f64 / (1024.0 * 1024.0);
            let detail = match total {
                Some(t) if t > 0 => {
                    let mb_total = t as f64 / (1024.0 * 1024.0);
                    format!("Downloading FFmpeg · {mb_done:.1} / {mb_total:.1} MB")
                }
                _ => format!("Downloading FFmpeg · {mb_done:.1} MB"),
            };
            on_progress(FfmpegSetupProgress {
                stage: "downloading".to_string(),
                downloaded_bytes: done,
                total_bytes: total,
                percent: pct,
                detail,
            });
        }) {
            Ok(()) => {
                downloaded_ok = true;
                break;
            }
            Err(e) => {
                if cancel_flag.load(Ordering::Relaxed) {
                    on_progress(FfmpegSetupProgress {
                        stage: "cancelled".to_string(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: 0.0,
                        detail: "Installation cancelled".to_string(),
                    });
                    return Err("FFmpeg installation cancelled".to_string());
                }
                last_download_err = e;
                let _ = fs::remove_file(&zip_path);
                if idx + 1 < FFMPEG_DOWNLOAD_URLS.len() {
                    on_progress(FfmpegSetupProgress {
                        stage: "downloading".to_string(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: 0.0,
                        detail: "Primary mirror unavailable, switching to fallback…".to_string(),
                    });
                }
            }
        }
    }

    if !downloaded_ok {
        return Err(format!("Failed downloading FFmpeg: {last_download_err}"));
    }

    on_progress(FfmpegSetupProgress {
        stage: "extracting".to_string(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 82.0,
        detail: "Extracting ffmpeg.exe and ffprobe.exe…".to_string(),
    });

    let extracted =
        extract_ffmpeg_binaries_from_zip(&zip_path, &dest_dir, &cancel_flag, |detail, pct| {
            on_progress(FfmpegSetupProgress {
                stage: "extracting".to_string(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: pct,
                detail: detail.to_string(),
            });
        })?;

    // Delete zip archive immediately after extraction before verification
    let _ = fs::remove_file(&zip_path);

    on_progress(FfmpegSetupProgress {
        stage: "verifying".to_string(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 95.0,
        detail: "Verifying FFmpeg and hardware encoders…".to_string(),
    });

    verify_ffmpeg_binary(&extracted.ffmpeg_path)?;

    // Invalidate cached FFmpeg discovery and re-probe hardware encoders (NVENC/AMF/QSV/x264)
    invalidate_ffmpeg_cache();
    let status = check_ffmpeg_status();
    if !status.available {
        return Err("FFmpeg installed but could not be detected after verification".to_string());
    }

    on_progress(FfmpegSetupProgress {
        stage: "completed".to_string(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 100.0,
        detail: format!("Ready · {}", status.detected_encoder),
    });

    Ok(status)
}

fn download_file_streaming<F>(
    url: &str,
    dest_path: &Path,
    cancel_flag: &AtomicBool,
    mut on_chunk: F,
) -> Result<(), String>
where
    F: FnMut(u64, Option<u64>),
{
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(45))
        .user_agent("Silq/1.0 (Windows)")
        .build();

    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("HTTP request failed for {url}: {e}"))?;

    let total_bytes = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok());

    let mut reader = resp.into_reader();
    let mut out = File::create(dest_path)
        .map_err(|e| format!("Failed creating download file '{}': {e}", dest_path.display()))?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err("FFmpeg installation cancelled".to_string());
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out.write_all(&buf[..n])
                    .map_err(|e| format!("Failed writing download chunk: {e}"))?;
                downloaded += n as u64;
                if last_emit.elapsed() >= Duration::from_millis(80) {
                    last_emit = Instant::now();
                    on_chunk(downloaded, total_bytes);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Network stream interrupted: {e}")),
        }
    }

    out.flush()
        .map_err(|e| format!("Failed flushing downloaded archive: {e}"))?;
    on_chunk(downloaded, total_bytes);
    Ok(())
}
