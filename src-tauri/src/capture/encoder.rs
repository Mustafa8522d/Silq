use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use crate::capture::{round_up_even_dimensions, CaptureError};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoderKind {
    Nvenc,
    Amf,
    Qsv,
    Libx264,
}

impl VideoEncoderKind {
    pub fn codec_name(&self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Amf => "h264_amf",
            Self::Qsv => "h264_qsv",
            Self::Libx264 => "libx264",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Nvenc => "NVIDIA NVENC (h264_nvenc)",
            Self::Amf => "AMD AMF (h264_amf)",
            Self::Qsv => "Intel QuickSync (h264_qsv)",
            Self::Libx264 => "Software x264 (libx264 ultrafast)",
        }
    }

    /// Low-latency, near-lossless capture encoding arguments optimized for raw master capture.
    pub fn capture_codec_args(&self) -> Vec<&'static str> {
        match self {
            Self::Nvenc => vec![
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p2",
                "-tune",
                "ll",
                "-rc",
                "constqp",
                "-qp",
                "18",
                "-pix_fmt",
                "yuv420p",
            ],
            Self::Amf => vec![
                "-c:v",
                "h264_amf",
                "-usage",
                "ultralowlatency",
                "-quality",
                "speed",
                "-rc",
                "cqp",
                "-qp_i",
                "18",
                "-qp_p",
                "18",
                "-pix_fmt",
                "yuv420p",
            ],
            Self::Qsv => vec![
                "-c:v",
                "h264_qsv",
                "-preset",
                "veryfast",
                "-global_quality",
                "18",
                "-pix_fmt",
                "yuv420p",
            ],
            Self::Libx264 => vec![
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "18",
                "-tune",
                "zerolatency",
                "-pix_fmt",
                "yuv420p",
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectedFfmpeg {
    pub binary_path: PathBuf,
    pub best_encoder: VideoEncoderKind,
}

static FFMPEG_PROBE_CACHE: OnceLock<Mutex<Option<Option<DetectedFfmpeg>>>> = OnceLock::new();

/// Managed local FFmpeg binary directory: `%LOCALAPPDATA%\Silq\bin`.
pub fn managed_ffmpeg_bin_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Silq")
        .join("bin")
}

/// Clears the cached FFmpeg binary + hardware encoder probe result (e.g. after 1-click install).
pub fn invalidate_ffmpeg_cache() {
    if let Some(lock) = FFMPEG_PROBE_CACHE.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
}

/// Pure, testable binary discovery enforcing exact priority order:
/// 0. Explicit env override (`SILQ_FFMPEG_PATH` / `SILQ_FFPROBE_PATH`)
/// 1. Bundled sidecar next to `silq.exe` (`<sidecar>/name.exe`, `<sidecar>/binaries/name.exe`, `<sidecar>/name`)
/// 2. Managed local install directory (`%LOCALAPPDATA%\Silq\bin\name.exe`)
/// 3. System `PATH` probe callback
pub fn resolve_binary_by_priority<F>(
    env_override: Option<&Path>,
    sidecar_dir: Option<&Path>,
    managed_dir: Option<&Path>,
    binary_stem: &str,
    path_probe: F,
) -> Option<PathBuf>
where
    F: FnOnce() -> Option<PathBuf>,
{
    if let Some(p) = env_override {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }

    let exe_name = format!("{binary_stem}.exe");
    let binaries_exe = format!("binaries/{binary_stem}.exe");

    // Priority 1: Bundled sidecar next to silq.exe
    if let Some(dir) = sidecar_dir {
        for rel in [exe_name.as_str(), binaries_exe.as_str(), binary_stem] {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // Priority 2: Managed local install directory (%LOCALAPPDATA%\Silq\bin)
    if let Some(dir) = managed_dir {
        for rel in [exe_name.as_str(), binary_stem] {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // Priority 3: System PATH
    path_probe()
}

/// Locates `ffmpeg` (sidecar -> `%LOCALAPPDATA%\Silq\bin` -> `PATH`)
/// and probes actual runtime hardware encoder support via a 1-frame null test encode.
pub fn detect_ffmpeg() -> Option<DetectedFfmpeg> {
    let lock = FFMPEG_PROBE_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }

    let fresh = find_ffmpeg_binary().map(|binary_path| {
        let best_encoder = probe_best_hardware_encoder(&binary_path);
        DetectedFfmpeg {
            binary_path,
            best_encoder,
        }
    });

    if let Ok(mut guard) = lock.lock() {
        *guard = Some(fresh.clone());
    }
    fresh
}

pub fn find_ffmpeg_binary() -> Option<PathBuf> {
    let env_override = std::env::var("SILQ_FFMPEG_PATH")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let sidecar_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let managed_dir = managed_ffmpeg_bin_dir();

    resolve_binary_by_priority(
        env_override.as_deref(),
        sidecar_dir.as_deref(),
        Some(managed_dir.as_path()),
        "ffmpeg",
        || {
            let mut cmd = Command::new("ffmpeg");
            cmd.arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            configure_no_window(&mut cmd);

            if cmd.status().map(|s| s.success()).unwrap_or(false) {
                Some(PathBuf::from("ffmpeg"))
            } else {
                None
            }
        },
    )
}

fn probe_best_hardware_encoder(ffmpeg_bin: &Path) -> VideoEncoderKind {
    // Test each hardware encoder with an actual tiny 1-frame null encode so broken/absent
    // GPU drivers are never chosen just because FFmpeg was compiled with their headers.
    for candidate in [
        VideoEncoderKind::Nvenc,
        VideoEncoderKind::Amf,
        VideoEncoderKind::Qsv,
    ] {
        if probe_encoder_works(ffmpeg_bin, candidate) {
            return candidate;
        }
    }
    VideoEncoderKind::Libx264
}

fn probe_encoder_works(ffmpeg_bin: &Path, kind: VideoEncoderKind) -> bool {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=256x256:r=30:d=0.05",
        "-frames:v",
        "1",
    ])
    .args(kind.capture_codec_args())
    .args(["-f", "null", "-"])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    configure_no_window(&mut cmd);

    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// Builds exact FFmpeg raw BGRA -> CFR MP4 command-line arguments.
/// Automatically injects an even-dimension pad filter if `width` or `height` is odd
/// so `yuv420p` encoding never fails on odd-sized Windows windows.
pub fn build_raw_capture_ffmpeg_args(
    width: u32,
    height: u32,
    fps: u32,
    encoder: VideoEncoderKind,
    output_path: &Path,
) -> Vec<String> {
    let (even_w, even_h) = round_up_even_dimensions(width, height);
    let mut args = vec![
        "-y".to_string(),
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pixel_format".to_string(),
        "bgra".to_string(),
        "-video_size".to_string(),
        format!("{width}x{height}"),
        "-framerate".to_string(),
        fps.to_string(),
        "-i".to_string(),
        "pipe:0".to_string(),
    ];

    if even_w != width || even_h != height {
        args.push("-vf".to_string());
        args.push(format!("pad={even_w}:{even_h}:0:0:black"));
    }

    for a in encoder.capture_codec_args() {
        args.push(a.to_string());
    }

    args.extend([
        "-r".to_string(),
        fps.to_string(),
        "-movflags".to_string(),
        "+faststart".to_string(),
        output_path.to_string_lossy().into_owned(),
    ]);

    args
}

/// Live streaming FFmpeg rawvideo stdin pipe encoder for `raw.mp4`.
pub struct RawVideoPipeEncoder {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr_thread: Option<JoinHandle<String>>,
    expected_frame_bytes: usize,
    encoder_kind: VideoEncoderKind,
    frames_written: u64,
}

impl RawVideoPipeEncoder {
    pub fn spawn(
        width: u32,
        height: u32,
        fps: u32,
        output_path: &Path,
    ) -> Result<Self, CaptureError> {
        let detected = detect_ffmpeg().ok_or_else(|| {
            CaptureError::Ffmpeg(
                "FFmpeg binary not found on PATH or SILQ_FFMPEG_PATH. Install FFmpeg to record."
                    .to_string(),
            )
        })?;

        match Self::spawn_with_encoder(
            &detected.binary_path,
            width,
            height,
            fps,
            detected.best_encoder,
            output_path,
        ) {
            Ok(enc) => Ok(enc),
            Err(_) if detected.best_encoder != VideoEncoderKind::Libx264 => {
                // Automatic runtime fallback to software libx264 if hardware encoder fails
                Self::spawn_with_encoder(
                    &detected.binary_path,
                    width,
                    height,
                    fps,
                    VideoEncoderKind::Libx264,
                    output_path,
                )
            }
            Err(e) => Err(e),
        }
    }

    fn spawn_with_encoder(
        ffmpeg_bin: &Path,
        width: u32,
        height: u32,
        fps: u32,
        encoder: VideoEncoderKind,
        output_path: &Path,
    ) -> Result<Self, CaptureError> {
        let args = build_raw_capture_ffmpeg_args(width, height, fps, encoder, output_path);
        let mut cmd = Command::new(ffmpeg_bin);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        configure_no_window(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| CaptureError::Ffmpeg(format!("Failed to spawn ffmpeg: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| CaptureError::Ffmpeg("Failed to acquire ffmpeg stdin".to_string()))?;
        let stderr_thread = child.stderr.take().map(|err| {
            thread::Builder::new()
                .name("silq-capture-ffmpeg-stderr".to_string())
                .spawn(move || {
                    let reader = BufReader::new(err);
                    let mut lines = Vec::new();
                    for line in reader.lines().map_while(Result::ok) {
                        if lines.len() >= 30 {
                            lines.remove(0);
                        }
                        lines.push(line);
                    }
                    lines.join("\n")
                })
                .expect("spawn capture stderr drainer")
        });

        Ok(Self {
            child,
            stdin: Some(stdin),
            stderr_thread,
            expected_frame_bytes: (width as usize) * (height as usize) * 4,
            encoder_kind: encoder,
            frames_written: 0,
        })
    }

    pub fn encoder_kind(&self) -> VideoEncoderKind {
        self.encoder_kind
    }

    pub fn frames_written(&self) -> u64 {
        self.frames_written
    }

    pub fn write_bgra_frame(&mut self, bgra: &[u8]) -> Result<(), CaptureError> {
        if bgra.len() != self.expected_frame_bytes {
            return Err(CaptureError::Ffmpeg(format!(
                "BGRA frame size mismatch: expected {} bytes, got {}",
                self.expected_frame_bytes,
                bgra.len()
            )));
        }
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| CaptureError::Ffmpeg("FFmpeg stdin already closed".to_string()))?;
        stdin
            .write_all(bgra)
            .map_err(|e| CaptureError::Ffmpeg(format!("Failed writing frame to ffmpeg: {e}")))?;
        self.frames_written += 1;
        Ok(())
    }

    /// Closes FFmpeg stdin (`EOF`) and waits cleanly for the MP4 `moov` atom to finalize.
    pub fn finish(mut self) -> Result<u64, CaptureError> {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.flush();
            drop(stdin);
        }

        let status = self
            .child
            .wait()
            .map_err(|e| CaptureError::Ffmpeg(format!("Failed waiting for ffmpeg exit: {e}")))?;

        let stderr_tail = self
            .stderr_thread
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();

        if !status.success() {
            return Err(CaptureError::Ffmpeg(format!(
                "FFmpeg exited with status {}: {}",
                status,
                stderr_tail.trim()
            )));
        }

        Ok(self.frames_written)
    }
}

#[cfg(windows)]
fn configure_no_window(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn configure_no_window(_cmd: &mut Command) {}
