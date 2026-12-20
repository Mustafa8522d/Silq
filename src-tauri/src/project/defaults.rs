use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::schema::{
    AspectRatio, AudioSettings, BackgroundStyle, CursorSettings, FrameStyle, MotionSettings,
    ProjectSettings, SCHEMA_VERSION,
};
use crate::project::storage::{read_json, write_json_atomic, StorageError};

/// Persistent user studio style defaults stored at `%LOCALAPPDATA%\Silq\defaults.json`.
/// Every new recording inherits these preferences automatically (falling back to factory defaults).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserStyleDefaults {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub aspect_ratio: AspectRatio,
    #[serde(default)]
    pub background: BackgroundStyle,
    #[serde(default)]
    pub frame: FrameStyle,
    #[serde(default)]
    pub motion: MotionSettings,
    #[serde(default)]
    pub cursor: CursorSettings,
    #[serde(default)]
    pub audio: AudioSettings,
    /// Pre-recording `3 · 2 · 1` countdown toggle (default `true`).
    #[serde(default = "default_true")]
    pub countdown_enabled: bool,
    /// Preferred UI language code (`"en"` | `"ar"` | `"de"` | `"fr"` | `"zh"` | `"hi"`).
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

fn default_true() -> bool {
    true
}

fn default_language() -> String {
    "en".to_string()
}

impl Default for UserStyleDefaults {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            aspect_ratio: AspectRatio::default(),
            background: BackgroundStyle::default(),
            frame: FrameStyle::default(),
            motion: MotionSettings::default(),
            cursor: CursorSettings::default(),
            audio: AudioSettings::default(),
            countdown_enabled: true,
            language: default_language(),
        }
    }
}

impl UserStyleDefaults {
    /// Extracts reusable studio style settings from an existing project (omitting per-clip
    /// name, trim range, zoom segments, and speed segments).
    pub fn from_project(project: &ProjectSettings, countdown_enabled: bool) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            aspect_ratio: project.aspect_ratio,
            background: project.background.clone(),
            frame: project.frame.clone(),
            motion: project.motion.clone(),
            cursor: project.cursor.clone(),
            audio: project.audio.clone(),
            countdown_enabled,
            language: default_language(),
        }
    }

    /// Applies saved style defaults onto a project without disturbing clip name, trim, or zooms.
    pub fn apply_to_project(&self, project: &mut ProjectSettings) {
        project.aspect_ratio = self.aspect_ratio;
        project.background = self.background.clone();
        project.frame = self.frame.clone();
        project.motion = self.motion.clone();
        project.cursor = self.cursor.clone();
        project.audio = self.audio.clone();
    }
}

/// Canonical path to user defaults: `%LOCALAPPDATA%\Silq\defaults.json`.
pub fn default_user_defaults_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Silq")
        .join("defaults.json")
}

/// Loads saved user defaults from `path`, falling back cleanly to factory defaults if missing or corrupt.
pub fn load_user_defaults_at(path: &Path) -> UserStyleDefaults {
    if !path.is_file() {
        return UserStyleDefaults::default();
    }
    read_json::<UserStyleDefaults>(path).unwrap_or_default()
}

/// Atomically writes user defaults to `path` (creating parent directories as needed).
pub fn save_user_defaults_at(path: &Path, defaults: &UserStyleDefaults) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|source| StorageError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
    }
    write_json_atomic(path, defaults)
}

/// Removes `defaults.json` if present and returns fresh factory defaults.
pub fn reset_user_defaults_at(path: &Path) -> Result<UserStyleDefaults, StorageError> {
    if path.exists() {
        fs::remove_file(path).map_err(|source| StorageError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }
    Ok(UserStyleDefaults::default())
}

pub fn load_user_defaults() -> UserStyleDefaults {
    load_user_defaults_at(&default_user_defaults_path())
}

pub fn save_user_defaults(defaults: &UserStyleDefaults) -> Result<(), StorageError> {
    save_user_defaults_at(&default_user_defaults_path(), defaults)
}

pub fn reset_user_defaults() -> Result<UserStyleDefaults, StorageError> {
    reset_user_defaults_at(&default_user_defaults_path())
}
