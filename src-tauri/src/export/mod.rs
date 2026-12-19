pub mod clipboard;
pub mod ffmpeg;
pub mod ffmpeg_setup;
pub mod pipeline;
pub mod presets;
pub mod sfx_mixer;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::project::schema::ProjectSettings;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("An export is already in progress")]
    AlreadyExporting,
    #[error("Export cancelled by user")]
    Cancelled,
    #[error("FFmpeg not available: {0}")]
    FfmpegMissing(String),
    #[error("FFmpeg command failed ({stage}): {detail}")]
    FfmpegFailed { stage: &'static str, detail: String },
    #[error("Invalid export configuration: {0}")]
    InvalidConfig(String),
    #[error("GPU compositor error: {0}")]
    Compositor(#[from] crate::render::CompositorError),
    #[error("Project storage error: {0}")]
    Storage(#[from] crate::project::storage::StorageError),
    #[error("Clipboard error: {0}")]
    Clipboard(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Mp4,
    GithubGif,
    Webp,
}

impl Default for ExportFormat {
    fn default() -> Self {
        Self::Mp4
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportResolution {
    #[serde(rename = "source")]
    Source,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "4k")]
    Uhd4K,
}

impl Default for ExportResolution {
    fn default() -> Self {
        Self::P1080
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportRequest {
    /// Local project bundle directory containing `raw.mp4`, `events.json`, `project.json`,
    /// and optional `system_audio.wav` / `mic_audio.wav`.
    pub project_dir: PathBuf,
    /// Destination file path for the exported artifact (`.mp4`, `.gif`, or `.webp`).
    pub output_path: PathBuf,
    pub format: ExportFormat,
    #[serde(default)]
    pub resolution: ExportResolution,
    /// Output FPS for MP4 (`60` or `30`) or animated WebP (`15..=30`). Ignored for GIF ladder.
    #[serde(default = "default_export_fps")]
    pub fps: u32,
    /// Quality `0..=100` for Animated WebP (default `82`).
    #[serde(default = "default_webp_quality")]
    pub webp_quality: u8,
    /// Include `system_audio.wav` when present (MP4 only).
    #[serde(default = "default_true")]
    pub include_system_audio: bool,
    /// Include `mic_audio.wav` when present (MP4 only).
    #[serde(default = "default_true")]
    pub include_mic_audio: bool,
    /// Optional unsaved in-memory `ProjectSettings` override from the Studio Editor UI.
    #[serde(default)]
    pub project_override: Option<ProjectSettings>,
}

fn default_export_fps() -> u32 {
    60
}

fn default_webp_quality() -> u8 {
    82
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportStage {
    Preparing,
    Compositing,
    EncodingGifPalette,
    EncodingGif,
    Finalizing,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportProgress {
    pub stage: ExportStage,
    /// `0.0..=100.0`
    pub percent: f64,
    pub current_frame: u64,
    pub total_frames: u64,
    pub fps: f64,
    pub eta_sec: f64,
    pub output_bytes: u64,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportResult {
    pub output_path: String,
    pub format: ExportFormat,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f64,
    pub frames_exported: u64,
    pub file_size_bytes: u64,
    pub elapsed_sec: f64,
    pub encoder_used: String,
    pub audio_tracks_muxed: usize,
    pub gif_budget_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FfmpegStatus {
    pub available: bool,
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    pub version: Option<String>,
    pub detected_encoder: String,
    pub hardware_accelerated: bool,
    pub setup_hint: Option<String>,
}

/// Manages active export lifecycle and atomic cancellation across Tauri commands.
#[derive(Default)]
pub struct ExportManager {
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl ExportManager {
    pub fn new() -> Self {
        Self {
            active_cancel: Mutex::new(None),
        }
    }

    pub fn begin(&self) -> Result<ExportGuard<'_>, ExportError> {
        let mut guard = self.active_cancel.lock().unwrap();
        if guard.is_some() {
            return Err(ExportError::AlreadyExporting);
        }
        let flag = Arc::new(AtomicBool::new(false));
        *guard = Some(Arc::clone(&flag));
        Ok(ExportGuard {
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

pub struct ExportGuard<'a> {
    manager: &'a ExportManager,
    cancel_flag: Arc<AtomicBool>,
}

impl ExportGuard<'_> {
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel_flag)
    }
}

impl Drop for ExportGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.manager.active_cancel.lock() {
            *guard = None;
        }
    }
}
