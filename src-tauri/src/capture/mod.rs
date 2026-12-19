pub mod audio;
pub mod countdown;
pub mod encoder;
pub mod input_hook;
pub mod pacer;
pub mod region;
pub mod session;
pub mod wgc;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("Recording is already in progress")]
    AlreadyRecording,
    #[error("No active recording session")]
    NotRecording,
    #[error("Capture target not found or invalid: {0}")]
    InvalidTarget(String),
    #[error("Windows API error during {context}: {detail}")]
    WindowsApi { context: &'static str, detail: String },
    #[error("FFmpeg error: {0}")]
    Ffmpeg(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Project storage error: {0}")]
    Storage(#[from] crate::project::storage::StorageError),
}

/// Physical pixel rectangle in Windows virtual-desktop space (Per-Monitor DPI Aware V2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl CaptureBounds {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x
            && py >= self.y
            && px < self.x.saturating_add(self.width as i32)
            && py < self.y.saturating_add(self.height as i32)
    }

    /// Normalizes a physical virtual-desktop point `(px, py)` into `[0.0, 1.0]`
    /// relative to these capture bounds.
    ///
    /// Note: Under Per-Monitor DPI Aware V2, `DWMWA_EXTENDED_FRAME_BOUNDS`,
    /// `EnumDisplayMonitors`, and `MSLLHOOKSTRUCT.pt` all share physical pixel coordinates,
    /// so subtracting `(bounds.x, bounds.y)` and dividing by `(bounds.width, bounds.height)`
    /// maps pixel-accurately onto the captured WGC texture across 100%/125%/150%/200% DPI.
    pub fn normalize_point(&self, px: i32, py: i32) -> (f64, f64) {
        self.normalize_point_for_frame(px, py, self.width, self.height)
    }

    /// Normalizes a physical virtual-desktop point `(px, py)` into `[0.0, 1.0]`
    /// relative to the actual encoded `raw.mp4` frame dimensions `(encoded_width, encoded_height)`.
    ///
    /// Accounts for:
    /// - Any 1px right/bottom even-dimension padding injected by `encoder.rs` for `yuv420p`
    ///   (since `pad=even_w:even_h:0:0:black` places live pixels at top-left `(0, 0)`).
    /// - Locked top-left blitting in `StagingCopier` if a captured window resizes mid-recording.
    pub fn normalize_point_for_frame(
        &self,
        px: i32,
        py: i32,
        encoded_width: u32,
        encoded_height: u32,
    ) -> (f64, f64) {
        let w = encoded_width.max(1) as f64;
        let h = encoded_height.max(1) as f64;
        let nx = ((px - self.x) as f64 / w).clamp(0.0, 1.0);
        let ny = ((py - self.y) as f64 / h).clamp(0.0, 1.0);
        (nx, ny)
    }

    /// Computes `(even_width, even_height)` rounded up to even integers required by H.264 `yuv420p`.
    pub fn even_dimensions(&self) -> (u32, u32) {
        round_up_even_dimensions(self.width, self.height)
    }
}

/// Rounds dimensions up to the nearest even positive integers (`>= 2`) required by `yuv420p`.
pub fn round_up_even_dimensions(width: u32, height: u32) -> (u32, u32) {
    let w = width.max(2);
    let h = height.max(2);
    let even_w = if w % 2 == 0 { w } else { w + 1 };
    let even_h = if h % 2 == 0 { h } else { h + 1 };
    (even_w, even_h)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayTarget {
    pub id: String,
    pub hmonitor: isize,
    pub name: String,
    pub device_name: String,
    pub bounds: CaptureBounds,
    pub dpi_scale: f64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowTarget {
    pub id: String,
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub bounds: CaptureBounds,
    pub dpi_scale: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureTargets {
    pub displays: Vec<DisplayTarget>,
    pub windows: Vec<WindowTarget>,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub detected_encoder: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CaptureTargetRequest {
    Display {
        hmonitor: isize,
    },
    Window {
        hwnd: isize,
    },
    Region {
        hmonitor: isize,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingConfig {
    pub target: CaptureTargetRequest,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub capture_system_audio: bool,
    #[serde(default)]
    pub capture_mic_audio: bool,
    #[serde(default)]
    pub output_dir: Option<PathBuf>,
    #[serde(default)]
    pub project_name: Option<String>,
}

fn default_fps() -> u32 {
    60
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingStatus {
    pub is_recording: bool,
    pub elapsed_sec: f64,
    pub frames_encoded: u64,
    pub target_label: Option<String>,
    pub encoder: Option<String>,
    pub project_dir: Option<String>,
}

impl Default for RecordingStatus {
    fn default() -> Self {
        Self {
            is_recording: false,
            elapsed_sec: 0.0,
            frames_encoded: 0,
            target_label: None,
            encoder: None,
            project_dir: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingResult {
    pub project_dir: String,
    pub raw_video_path: String,
    pub events_path: String,
    pub project_path: String,
    pub system_audio_path: Option<String>,
    pub mic_audio_path: Option<String>,
    pub duration_sec: f64,
    pub frames_encoded: u64,
    pub source_width: u32,
    pub source_height: u32,
    pub encoder_used: String,
    pub warnings: Vec<String>,
}
