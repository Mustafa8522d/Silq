use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, Command, Stdio};
use std::thread::{self, JoinHandle};

use crate::capture::encoder::{
    detect_ffmpeg, managed_ffmpeg_bin_dir, resolve_binary_by_priority, VideoEncoderKind,
};
use crate::export::{ExportError, FfmpegStatus};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows process creation flag preventing flashing CMD/console windows for GUI subprocesses.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Applies `CREATE_NO_WINDOW` on Windows to every FFmpeg / FFprobe subprocess.
#[cfg(windows)]
pub fn configure_no_window(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn configure_no_window(_cmd: &mut Command) {}

/// Locates `ffprobe` following the exact priority order:
/// `SILQ_FFPROBE_PATH` -> sibling of discovered `ffmpeg` -> sidecar next to `silq.exe`
/// -> `%LOCALAPPDATA%\Silq\bin\ffprobe.exe` -> system `PATH`.
pub fn find_ffprobe_binary(ffmpeg_path: Option<&Path>) -> Option<PathBuf> {
    let env_override = std::env::var("SILQ_FFPROBE_PATH")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    if let Some(p) = env_override.as_deref() {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }

    if let Some(ff) = ffmpeg_path {
        if let Some(dir) = ff.parent() {
            if !dir.as_os_str().is_empty() {
                for name in ["ffprobe.exe", "ffprobe"] {
                    let candidate = dir.join(name);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    let sidecar_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let managed_dir = managed_ffmpeg_bin_dir();

    resolve_binary_by_priority(
        None,
        sidecar_dir.as_deref(),
        Some(managed_dir.as_path()),
        "ffprobe",
        || {
            let mut cmd = Command::new("ffprobe");
            cmd.arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            configure_no_window(&mut cmd);
            if cmd.status().map(|s| s.success()).unwrap_or(false) {
                Some(PathBuf::from("ffprobe"))
            } else {
                None
            }
        },
    )
}

/// Checks FFmpeg + FFprobe availability, version line, and runtime-probed hardware encoder.
pub fn check_ffmpeg_status() -> FfmpegStatus {
    let Some(detected) = detect_ffmpeg() else {
        return FfmpegStatus {
            available: false,
            ffmpeg_path: None,
            ffprobe_path: find_ffprobe_binary(None).map(|p| p.to_string_lossy().into_owned()),
            version: None,
            detected_encoder: "Unavailable".to_string(),
            hardware_accelerated: false,
            setup_hint: Some(
                "FFmpeg is needed to record and export video. Install automatically or run `winget install Gyan.FFmpeg`."
                    .to_string(),
            ),
        };
    };

    let version = read_ffmpeg_version_line(&detected.binary_path);
    let ffprobe_path = find_ffprobe_binary(Some(&detected.binary_path))
        .map(|p| p.to_string_lossy().into_owned());
    let hw = detected.best_encoder != VideoEncoderKind::Libx264;

    FfmpegStatus {
        available: true,
        ffmpeg_path: Some(detected.binary_path.to_string_lossy().into_owned()),
        ffprobe_path,
        version,
        detected_encoder: detected.best_encoder.display_name().to_string(),
        hardware_accelerated: hw,
        setup_hint: None,
    }
}

fn read_ffmpeg_version_line(ffmpeg_bin: &Path) -> Option<String> {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    configure_no_window(&mut cmd);

    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string())
}

/// Continuously drains a child process's `stderr` on a dedicated thread so Windows OS pipe
/// buffers never fill up and deadlock FFmpeg, retaining the last 40 lines for diagnostics.
pub fn spawn_stderr_drainer(stderr: ChildStderr, label: &'static str) -> JoinHandle<String> {
    thread::Builder::new()
        .name(format!("silq-stderr-{label}"))
        .spawn(move || {
            let reader = BufReader::new(stderr);
            let mut tail: VecDeque<String> = VecDeque::with_capacity(40);
            for line in reader.lines().map_while(Result::ok) {
                if tail.len() >= 40 {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
            tail.into_iter().collect::<Vec<_>>().join("\n")
        })
        .expect("spawn stderr drainer thread")
}

#[derive(Debug, Clone)]
pub struct ProbedStream {
    pub codec_type: String,
    pub codec_name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ProbedMedia {
    pub duration_sec: f64,
    pub streams: Vec<ProbedStream>,
}

/// Runs `ffprobe -v error -show_entries ... -of json` cleanly with `CREATE_NO_WINDOW`.
pub fn probe_media_file(path: &Path) -> Result<ProbedMedia, ExportError> {
    let detected = detect_ffmpeg();
    let ffprobe = find_ffprobe_binary(detected.as_ref().map(|d| d.binary_path.as_path()))
        .ok_or_else(|| ExportError::FfmpegMissing("ffprobe binary not found".to_string()))?;

    let mut cmd = Command::new(ffprobe);
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format=duration:stream=codec_type,codec_name,width,height",
        "-of",
        "json",
    ])
    .arg(path)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    configure_no_window(&mut cmd);

    let out = cmd.output()?;
    if !out.status.success() {
        return Err(ExportError::FfmpegFailed {
            stage: "ffprobe",
            detail: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }

    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| ExportError::FfmpegFailed {
            stage: "ffprobe_parse",
            detail: e.to_string(),
        })?;

    let duration_sec = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| d.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let streams = val
        .get("streams")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .map(|st| ProbedStream {
                    codec_type: st
                        .get("codec_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    codec_name: st
                        .get("codec_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    width: st.get("width").and_then(|v| v.as_u64()).map(|n| n as u32),
                    height: st.get("height").and_then(|v| v.as_u64()).map(|n| n as u32),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(ProbedMedia {
        duration_sec,
        streams,
    })
}
