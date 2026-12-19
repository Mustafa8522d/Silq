use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::export::ExportFormat;
use crate::motion::plan_auto_zoom;
use crate::project::schema::{AspectRatio, ProjectSettings, RecordingEvents, TrimRange};

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error accessing project file '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON serialization/deserialization error for '{path}': {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentProjectSummary {
    pub project_dir: String,
    pub name: String,
    pub duration_sec: f64,
    pub source_width: u32,
    pub source_height: u32,
    pub aspect_ratio: AspectRatio,
    pub zoom_count: usize,
    pub has_system_audio: bool,
    pub has_mic_audio: bool,
    pub modified_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadedProject {
    pub project_dir: String,
    pub raw_video_path: String,
    pub system_audio_path: Option<String>,
    pub mic_audio_path: Option<String>,
    pub events: RecordingEvents,
    pub project: ProjectSettings,
}

/// Default root directory where Silq stores local non-destructive project bundles.
pub fn default_projects_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Silq")
        .join("Projects")
}

/// Non-destructive local project bundle directory:
/// - `raw.mp4`          (raw WGC capture without OS cursor)
/// - `events.json`      (high-precision synchronized mouse/click/shortcut events)
/// - `project.json`     (editable framing, motion, trim, and zoom segments)
/// - `system_audio.wav` (optional WASAPI loopback track)
/// - `mic_audio.wav`    (optional microphone track)
#[derive(Debug, Clone)]
pub struct ProjectBundle {
    root: PathBuf,
}

impl ProjectBundle {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn ensure_dir(&self) -> Result<(), StorageError> {
        fs::create_dir_all(&self.root).map_err(|source| StorageError::Io {
            path: self.root.clone(),
            source,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn raw_video_path(&self) -> PathBuf {
        self.root.join("raw.mp4")
    }

    pub fn events_path(&self) -> PathBuf {
        self.root.join("events.json")
    }

    pub fn project_path(&self) -> PathBuf {
        self.root.join("project.json")
    }

    pub fn system_audio_path(&self) -> PathBuf {
        self.root.join("system_audio.wav")
    }

    pub fn mic_audio_path(&self) -> PathBuf {
        self.root.join("mic_audio.wav")
    }

    pub fn save_events(&self, events: &RecordingEvents) -> Result<(), StorageError> {
        self.ensure_dir()?;
        write_json_atomic(&self.events_path(), events)
    }

    pub fn load_events(&self) -> Result<RecordingEvents, StorageError> {
        read_json(&self.events_path())
    }

    pub fn save_project(&self, settings: &ProjectSettings) -> Result<(), StorageError> {
        self.ensure_dir()?;
        write_json_atomic(&self.project_path(), settings)
    }

    pub fn load_project(&self) -> Result<ProjectSettings, StorageError> {
        read_json(&self.project_path())
    }

    /// Loads the complete non-destructive project bundle for the Studio Editor.
    pub fn load_full(&self) -> Result<LoadedProject, StorageError> {
        let events = self.load_events()?;
        let project = match self.load_project() {
            Ok(p) => p,
            Err(_) => {
                let mut p = ProjectSettings::default();
                p.trim = TrimRange {
                    in_sec: 0.0,
                    out_sec: events.duration_sec,
                };
                p.zoom_segments = plan_auto_zoom(&events, &p.motion);
                p
            }
        };

        let sys_wav = self.system_audio_path();
        let mic_wav = self.mic_audio_path();

        Ok(LoadedProject {
            project_dir: self.root.to_string_lossy().into_owned(),
            raw_video_path: self.raw_video_path().to_string_lossy().into_owned(),
            system_audio_path: sys_wav
                .is_file()
                .then(|| sys_wav.to_string_lossy().into_owned()),
            mic_audio_path: mic_wav
                .is_file()
                .then(|| mic_wav.to_string_lossy().into_owned()),
            events,
            project,
        })
    }
}

/// Lists up to 24 recent project bundles inside `%LOCALAPPDATA%\Silq\Projects`, newest first.
pub fn list_recent_projects() -> Result<Vec<RecentProjectSummary>, StorageError> {
    let root = default_projects_root();
    if !root.is_dir() {
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(&root).map_err(|source| StorageError::Io {
        path: root.clone(),
        source,
    })?;

    let mut summaries = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let bundle = ProjectBundle::new(&path);
        if !bundle.raw_video_path().is_file() || !bundle.events_path().is_file() {
            continue;
        }
        let Ok(events) = bundle.load_events() else {
            continue;
        };
        let project = bundle.load_project().unwrap_or_default();
        let modified_ms = fs::metadata(bundle.project_path())
            .or_else(|_| fs::metadata(bundle.raw_video_path()))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        summaries.push(RecentProjectSummary {
            project_dir: path.to_string_lossy().into_owned(),
            name: project.name,
            duration_sec: events.duration_sec,
            source_width: events.source_width,
            source_height: events.source_height,
            aspect_ratio: project.aspect_ratio,
            zoom_count: project.zoom_segments.len(),
            has_system_audio: bundle.system_audio_path().is_file(),
            has_mic_audio: bundle.mic_audio_path().is_file(),
            modified_ms,
        });
    }

    summaries.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    summaries.truncate(24);
    Ok(summaries)
}

/// Suggests a clean default export path inside `Videos\Silq` (with sanitized filename).
pub fn suggest_export_path(project_name: &str, format: ExportFormat) -> PathBuf {
    let base_dir = dirs::video_dir()
        .or_else(dirs::desktop_dir)
        .unwrap_or_else(default_projects_root)
        .join("Silq");
    let sanitized: String = project_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches(|c| c == '-' || c == '_')
        .chars()
        .take(48)
        .collect();
    let stem = if sanitized.is_empty() {
        "silq-demo".to_string()
    } else {
        sanitized.to_lowercase()
    };
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ext = match format {
        ExportFormat::Mp4 => "mp4",
        ExportFormat::GithubGif => "gif",
        ExportFormat::Webp => "webp",
    };
    base_dir.join(format!("{stem}-{ts}.{ext}"))
}

pub(crate) fn write_json_atomic<T: serde::Serialize>(
    path: &Path,
    value: &T,
) -> Result<(), StorageError> {
    let payload = serde_json::to_vec_pretty(value).map_err(|source| StorageError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, payload).map_err(|source| StorageError::Io {
        path: tmp_path.clone(),
        source,
    })?;
    // On Windows, fs::rename fails if target already exists; remove first when present.
    if path.exists() {
        fs::remove_file(path).map_err(|source| StorageError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }
    fs::rename(&tmp_path, path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, StorageError> {
    let bytes = fs::read(path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| StorageError::Json {
        path: path.to_path_buf(),
        source,
    })
}
