use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectRatio {
    Ratio16x9,
    Ratio4x3,
    Ratio1x1,
    Ratio9x16,
    Native,
}

impl Default for AspectRatio {
    fn default() -> Self {
        Self::Ratio16x9
    }
}

impl AspectRatio {
    /// Returns the numeric width/height aspect ratio.
    pub fn ratio(&self, source_width: u32, source_height: u32) -> f64 {
        match self {
            Self::Ratio16x9 => 16.0 / 9.0,
            Self::Ratio4x3 => 4.0 / 3.0,
            Self::Ratio1x1 => 1.0,
            Self::Ratio9x16 => 9.0 / 16.0,
            Self::Native => {
                if source_height == 0 {
                    16.0 / 9.0
                } else {
                    source_width as f64 / source_height as f64
                }
            }
        }
    }

    /// Computes even pixel output dimensions fitting within `target_long_edge`
    /// while matching the chosen aspect ratio (even dimensions required by H.264/YUV420p).
    pub fn output_dimensions(&self, source_width: u32, source_height: u32, base_height: u32) -> (u32, u32) {
        let base_h = base_height.max(240);
        let (w, h) = match self {
            Self::Ratio16x9 => ((base_h as f64 * 16.0 / 9.0).round() as u32, base_h),
            Self::Ratio4x3 => ((base_h as f64 * 4.0 / 3.0).round() as u32, base_h),
            Self::Ratio1x1 => (base_h, base_h),
            Self::Ratio9x16 => {
                // For vertical video, keep crisp 1080x1920 when base_height is 1080
                let w = base_h;
                let h = (w as f64 * 16.0 / 9.0).round() as u32;
                (w, h)
            }
            Self::Native => {
                let r = self.ratio(source_width, source_height);
                ((base_h as f64 * r).round() as u32, base_h)
            }
        };
        (make_even(w), make_even(h))
    }
}

fn make_even(v: u32) -> u32 {
    let clamped = v.max(2);
    if clamped % 2 == 0 {
        clamped
    } else {
        clamped + 1
    }
}

/// Physical spring parameters for a second-order damped harmonic oscillator:
/// `m * x'' + c * x' + k * (x - target) = 0`
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringConfig {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
}

impl SpringConfig {
    pub fn new(stiffness: f64, damping: f64, mass: f64) -> Self {
        Self {
            stiffness: stiffness.max(1.0),
            damping: damping.max(0.1),
            mass: mass.max(0.05),
        }
    }

    /// Natural angular frequency `omega_0 = sqrt(k / m)` in rad/s.
    pub fn natural_frequency(&self) -> f64 {
        (self.stiffness / self.mass).sqrt()
    }

    /// Damping ratio `zeta = c / (2 * sqrt(k * m))`.
    /// `< 1.0` underdamped (bouncy), `== 1.0` critically damped, `> 1.0` overdamped.
    pub fn damping_ratio(&self) -> f64 {
        self.damping / (2.0 * (self.stiffness * self.mass).sqrt())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionPreset {
    /// Fast, crisp, critically damped — ideal for code & technical demos.
    Snappy,
    /// Smooth, cinematic, gently damped glide — ideal for SaaS launches.
    Silky,
    /// Lively, lightly underdamped with subtle natural overshoot — ideal for social clips.
    Bouncy,
}

impl Default for MotionPreset {
    fn default() -> Self {
        Self::Silky
    }
}

impl MotionPreset {
    /// Returns tuned spring parameters `(stiffness, damping, mass)` for camera X/Y pan.
    pub fn pan_spring(&self) -> SpringConfig {
        match self {
            // omega_0 ≈ 17.89, zeta ≈ 1.00 (critically damped, settles ~0.35s)
            Self::Snappy => SpringConfig::new(320.0, 35.8, 1.0),
            // omega_0 ≈ 11.83, zeta ≈ 1.035 (luxurious critically-to-slightly-overdamped glide, settles ~0.65s)
            Self::Silky => SpringConfig::new(140.0, 24.5, 1.0),
            // omega_0 ≈ 14.83, zeta ≈ 0.71 (underdamped with ~4% controlled natural overshoot)
            Self::Bouncy => SpringConfig::new(220.0, 21.0, 1.0),
        }
    }

    /// Returns tuned spring parameters for camera zoom.
    /// Harmonized with pan so zoom and pan arrive together cleanly.
    pub fn zoom_spring(&self) -> SpringConfig {
        match self {
            Self::Snappy => SpringConfig::new(300.0, 34.6, 1.0),
            Self::Silky => SpringConfig::new(130.0, 23.6, 1.0),
            Self::Bouncy => SpringConfig::new(200.0, 20.5, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl Default for MouseButton {
    fn default() -> Self {
        Self::Left
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickKind {
    Down,
    Up,
    DoubleClick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorKind {
    Arrow,
    Pointer,
    TextBeam,
    Crosshair,
    Resize,
    Hidden,
}

impl Default for CursorKind {
    fn default() -> Self {
        Self::Arrow
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CursorSample {
    /// Monotonic timestamp in seconds relative to recording start (`t = 0.0`).
    pub t_sec: f64,
    /// Normalized horizontal coordinate in `[0.0, 1.0]` relative to captured region.
    pub x: f64,
    /// Normalized vertical coordinate in `[0.0, 1.0]` relative to captured region.
    pub y: f64,
    #[serde(default)]
    pub button_down: bool,
    #[serde(default)]
    pub cursor_kind: CursorKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClickEvent {
    pub t_sec: f64,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub button: MouseButton,
    pub kind: ClickKind,
    #[serde(default)]
    pub drag_distance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeystrokeEvent {
    pub t_sec: f64,
    pub keys: Vec<String>,
    #[serde(default)]
    pub is_shortcut: bool,
    #[serde(default)]
    pub is_text_input: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScrollEvent {
    pub t_sec: f64,
    pub x: f64,
    pub y: f64,
    pub delta_x: f64,
    pub delta_y: f64,
}

/// Complete post-recording timeline input data (`events.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingEvents {
    pub schema_version: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub fps: f64,
    pub duration_sec: f64,
    pub dpi_scale: f64,
    pub cursor_samples: Vec<CursorSample>,
    pub click_events: Vec<ClickEvent>,
    #[serde(default)]
    pub keystroke_events: Vec<KeystrokeEvent>,
    #[serde(default)]
    pub scroll_events: Vec<ScrollEvent>,
}

impl Default for RecordingEvents {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            source_width: 1920,
            source_height: 1080,
            fps: 60.0,
            duration_sec: 0.0,
            dpi_scale: 1.0,
            cursor_samples: Vec::new(),
            click_events: Vec::new(),
            keystroke_events: Vec::new(),
            scroll_events: Vec::new(),
        }
    }
}

/// Classification of what user intent created a `ZoomSegment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoomTriggerReason {
    Click,
    DoubleClick,
    Drag,
    Typing,
    Dwell,
    Scroll,
    Manual,
}

impl Default for ZoomTriggerReason {
    fn default() -> Self {
        Self::Click
    }
}

/// A timed camera focus anchor within a clustered zoom segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoomFocusPoint {
    /// Timestamp (already look-ahead adjusted) when the camera begins targeting `(x, y)`.
    pub t_sec: f64,
    pub x: f64,
    pub y: f64,
    /// Optional per-anchor zoom override (e.g. gentler zoom during drags, tighter on double-click).
    #[serde(default)]
    pub zoom: Option<f64>,
    /// True when this focus point represents an active drag/selection gesture.
    #[serde(default)]
    pub is_drag: bool,
    /// End timestamp of the drag gesture (when `is_drag == true`) for continuous cursor tracking.
    #[serde(default)]
    pub drag_end_sec: Option<f64>,
}

/// A continuous zoom interval on the Studio Timeline.
/// Clustered nearby clicks produce a single segment with multiple `focus_points`
/// so the camera pans smoothly across clicks rather than zooming in/out repeatedly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoomSegment {
    pub id: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub target_x: f64,
    pub target_y: f64,
    pub zoom: f64,
    #[serde(default)]
    pub focus_points: Vec<ZoomFocusPoint>,
    #[serde(default = "default_true")]
    pub follow_cursor: bool,
    #[serde(default = "default_true")]
    pub auto_generated: bool,
    #[serde(default)]
    pub trigger_reason: ZoomTriggerReason,
    /// Original auto-planned target X preserved for one-click "Reset to Auto".
    #[serde(default)]
    pub auto_target_x: Option<f64>,
    /// Original auto-planned target Y preserved for one-click "Reset to Auto".
    #[serde(default)]
    pub auto_target_y: Option<f64>,
}

/// Non-destructive playback/export speed-up segment (e.g. 2.5× fast-forward over dead air).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeedSegment {
    pub id: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub speed: f64,
    #[serde(default = "default_true")]
    pub auto_generated: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundKind {
    MeshGradient,
    Solid,
    Wallpaper,
    Transparent,
}

impl Default for BackgroundKind {
    fn default() -> Self {
        Self::MeshGradient
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackgroundStyle {
    pub kind: BackgroundKind,
    pub preset_id: String,
    /// Four linear/sRGB RGBA control colors used identically by WGSL and WebGL2.
    pub colors: [[f32; 4]; 4],
    pub angle_deg: f32,
    pub noise_amount: f32,
    pub wallpaper_path: Option<String>,
}

impl BackgroundStyle {
    /// Curated studio-grade (anti-slop) background presets shared identically between
    /// Rust `wgpu` export and the WebGL2 live preview.
    pub fn preset(id: &str) -> Self {
        match id {
            "warm_alabaster" => Self {
                kind: BackgroundKind::MeshGradient,
                preset_id: "warm_alabaster".to_string(),
                colors: [
                    [0.925, 0.918, 0.894, 1.0],
                    [0.863, 0.851, 0.816, 1.0],
                    [0.961, 0.957, 0.941, 1.0],
                    [0.816, 0.796, 0.757, 1.0],
                ],
                angle_deg: 135.0,
                noise_amount: 1.0,
                wallpaper_path: None,
            },
            "midnight_slate" => Self {
                kind: BackgroundKind::MeshGradient,
                preset_id: "midnight_slate".to_string(),
                colors: [
                    [0.051, 0.075, 0.129, 1.0],
                    [0.114, 0.176, 0.267, 1.0],
                    [0.039, 0.059, 0.102, 1.0],
                    [0.169, 0.247, 0.361, 1.0],
                ],
                angle_deg: 140.0,
                noise_amount: 1.0,
                wallpaper_path: None,
            },
            "nordic_dusk" => Self {
                kind: BackgroundKind::MeshGradient,
                preset_id: "nordic_dusk".to_string(),
                colors: [
                    [0.106, 0.141, 0.196, 1.0],
                    [0.180, 0.243, 0.329, 1.0],
                    [0.071, 0.094, 0.133, 1.0],
                    [0.231, 0.302, 0.388, 1.0],
                ],
                angle_deg: 125.0,
                noise_amount: 1.0,
                wallpaper_path: None,
            },
            "graphite_carbon" => Self {
                kind: BackgroundKind::MeshGradient,
                preset_id: "graphite_carbon".to_string(),
                colors: [
                    [0.078, 0.086, 0.098, 1.0],
                    [0.137, 0.153, 0.180, 1.0],
                    [0.055, 0.063, 0.071, 1.0],
                    [0.176, 0.196, 0.231, 1.0],
                ],
                angle_deg: 130.0,
                noise_amount: 1.0,
                wallpaper_path: None,
            },
            "soft_sand" => Self {
                kind: BackgroundKind::MeshGradient,
                preset_id: "soft_sand".to_string(),
                colors: [
                    [0.165, 0.145, 0.129, 1.0],
                    [0.243, 0.212, 0.184, 1.0],
                    [0.106, 0.094, 0.086, 1.0],
                    [0.322, 0.278, 0.243, 1.0],
                ],
                angle_deg: 120.0,
                noise_amount: 1.0,
                wallpaper_path: None,
            },
            "matte_charcoal" => Self {
                kind: BackgroundKind::Solid,
                preset_id: "matte_charcoal".to_string(),
                colors: [
                    [0.078, 0.082, 0.094, 1.0],
                    [0.078, 0.082, 0.094, 1.0],
                    [0.078, 0.082, 0.094, 1.0],
                    [0.078, 0.082, 0.094, 1.0],
                ],
                angle_deg: 0.0,
                noise_amount: 0.7,
                wallpaper_path: None,
            },
            "transparent" => Self {
                kind: BackgroundKind::Transparent,
                preset_id: "transparent".to_string(),
                colors: [
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                ],
                angle_deg: 0.0,
                noise_amount: 0.0,
                wallpaper_path: None,
            },
            // Default: "obsidian_mist"
            _ => Self {
                kind: BackgroundKind::MeshGradient,
                preset_id: "obsidian_mist".to_string(),
                colors: [
                    [0.059, 0.067, 0.090, 1.0],
                    [0.110, 0.137, 0.188, 1.0],
                    [0.043, 0.051, 0.071, 1.0],
                    [0.157, 0.192, 0.255, 1.0],
                ],
                angle_deg: 132.0,
                noise_amount: 1.0,
                wallpaper_path: None,
            },
        }
    }

    pub fn preset_ids() -> &'static [&'static str] {
        &[
            "obsidian_mist",
            "warm_alabaster",
            "midnight_slate",
            "nordic_dusk",
            "graphite_carbon",
            "soft_sand",
            "matte_charcoal",
            "transparent",
        ]
    }
}

impl Default for BackgroundStyle {
    fn default() -> Self {
        Self::preset("obsidian_mist")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameStyle {
    /// Normalized padding fraction of output min dimension (`0.0..=0.25`).
    pub padding: f32,
    /// Rounded corner radius in reference pixels at 1080p.
    pub border_radius: f32,
    /// Multi-layer soft drop shadow opacity (`0.0..=1.0`).
    pub shadow_intensity: f32,
    /// Shadow spread multiplier (`0.25..=2.0`).
    pub shadow_spread: f32,
    /// Subtle 1px light rim opacity highlighting dark-mode windows (`0.0..=1.0`).
    pub inset_border_opacity: f32,
}

impl Default for FrameStyle {
    fn default() -> Self {
        Self {
            padding: 0.06,
            border_radius: 16.0,
            shadow_intensity: 0.65,
            shadow_spread: 1.0,
            inset_border_opacity: 0.14,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionSettings {
    pub preset: MotionPreset,
    #[serde(default)]
    pub custom_spring: Option<SpringConfig>,
    /// Default zoom factor generated for auto-zoom segments (e.g. `2.0`).
    pub default_zoom: f64,
    /// Look-ahead anticipation before clicks in milliseconds (recommended 180–220ms).
    pub look_ahead_ms: f64,
    /// Smart deadzone radius as a fraction of zoomed half-viewport (`0.0..=0.8`).
    pub deadzone_radius: f64,
    /// Maximum gap (seconds) between consecutive clicks to merge into one continuous zoom segment.
    pub click_cluster_gap_sec: f64,
    /// Duration (seconds) to hold zoom after the last click in a cluster before zooming back out.
    pub click_hold_after_sec: f64,
    /// Directional velocity motion blur shutter strength (`0.0` = off, `0.5` = 180° cinema shutter, `1.0` = 360°).
    pub motion_blur_shutter: f32,
    /// Enable intentional hover-dwell highlight zooms (`1.55×`) when cursor pauses deliberately with no nearby click.
    #[serde(default = "default_true")]
    pub dwell_zoom_enabled: bool,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            preset: MotionPreset::Silky,
            custom_spring: None,
            default_zoom: 2.0,
            look_ahead_ms: 200.0,
            deadzone_radius: 0.28,
            click_cluster_gap_sec: 2.4,
            click_hold_after_sec: 1.15,
            motion_blur_shutter: 0.5,
            dwell_zoom_enabled: true,
        }
    }
}

impl MotionSettings {
    pub fn effective_pan_spring(&self) -> SpringConfig {
        self.custom_spring.unwrap_or_else(|| self.preset.pan_spring())
    }

    pub fn effective_zoom_spring(&self) -> SpringConfig {
        self.custom_spring.unwrap_or_else(|| self.preset.zoom_spring())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorVisualStyle {
    ClassicDark,
    ClassicLight,
    MinimalRing,
}

impl Default for CursorVisualStyle {
    fn default() -> Self {
        Self::ClassicDark
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CursorSettings {
    pub visible: bool,
    pub size: f32,
    pub style: CursorVisualStyle,
    /// 1-Euro Filter minimum cutoff frequency (Hz) when cursor is slow/steady.
    pub smooth_min_cutoff: f64,
    /// 1-Euro Filter speed coefficient (in normalized `[0, 1]` coordinate space).
    pub smooth_beta: f64,
    /// 1-Euro Filter derivative low-pass cutoff frequency (Hz).
    pub smooth_d_cutoff: f64,
    /// Horizontal-velocity tilt intensity (`0.0..=1.0`).
    pub tilt_strength: f32,
    /// Enable click squish spring (`1.0 -> 0.84 -> 1.0`).
    pub click_squish: bool,
    /// Enable expanding circular click ripple rings.
    pub click_ripple: bool,
    pub ripple_color: [f32; 4],
    /// Seconds of inactivity before cursor smoothly fades out (`<= 0.0` disables).
    pub auto_hide_idle_sec: f64,
    /// Show frosted studio keystroke shortcut HUD pill (e.g. `Ctrl + K`) in Preview & Export.
    #[serde(default = "default_true")]
    pub show_keystroke_hud: bool,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            visible: true,
            size: 1.0,
            style: CursorVisualStyle::ClassicDark,
            smooth_min_cutoff: 1.5,
            smooth_beta: 14.0,
            smooth_d_cutoff: 1.0,
            tilt_strength: 0.5,
            click_squish: true,
            click_ripple: true,
            ripple_color: [0.31, 0.55, 1.0, 0.75],
            auto_hide_idle_sec: 2.0,
            show_keystroke_hud: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrimRange {
    pub in_sec: f64,
    pub out_sec: f64,
}

impl Default for TrimRange {
    fn default() -> Self {
        Self {
            in_sec: 0.0,
            out_sec: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioSettings {
    /// Enable sample-accurate click Foley SFX in Preview and MP4 Export.
    #[serde(default = "default_true")]
    pub click_sfx_enabled: bool,
    /// Click SFX volume scalar (`0.0..=1.0`, default `0.45`).
    #[serde(default = "default_click_sfx_volume")]
    pub click_sfx_volume: f32,
    /// Deterministic per-click micro-pitch (`±3%`) & gain (`±1.5 dB`) humanization.
    #[serde(default = "default_true")]
    pub click_sfx_humanize: bool,
    /// Subtle crisp emphasis on double-clicks.
    #[serde(default = "default_true")]
    pub click_sfx_double_accent: bool,
    /// Built-in Foley preset (`"default"` | `"sharp"` | `"deep"`).
    #[serde(default = "default_click_sfx_preset")]
    pub click_sfx_preset: String,
    /// Optional custom `.wav` file path overriding bundled presets (`None` = bundled).
    #[serde(default)]
    pub click_sfx_path: Option<String>,
    /// Optional subtle studio air whoosh Foley on zoom-in / zoom-out transitions (default `false`).
    #[serde(default)]
    pub zoom_sfx_enabled: bool,
    /// Zoom whoosh volume scalar (`0.0..=1.0`, default `0.20` — ultra-subtle).
    #[serde(default = "default_zoom_sfx_volume")]
    pub zoom_sfx_volume: f32,
    /// Optional custom `.wav` override for zoom whoosh (`None` = synthesized warm studio air swell).
    #[serde(default)]
    pub zoom_sfx_path: Option<String>,
}

fn default_click_sfx_volume() -> f32 {
    0.45
}

fn default_click_sfx_preset() -> String {
    "default".to_string()
}

fn default_zoom_sfx_volume() -> f32 {
    0.20
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            click_sfx_enabled: true,
            click_sfx_volume: default_click_sfx_volume(),
            click_sfx_humanize: true,
            click_sfx_double_accent: true,
            click_sfx_preset: default_click_sfx_preset(),
            click_sfx_path: None,
            zoom_sfx_enabled: false,
            zoom_sfx_volume: default_zoom_sfx_volume(),
            zoom_sfx_path: None,
        }
    }
}

/// Complete non-destructive project configuration (`project.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSettings {
    pub schema_version: u32,
    pub name: String,
    pub aspect_ratio: AspectRatio,
    pub background: BackgroundStyle,
    pub frame: FrameStyle,
    pub motion: MotionSettings,
    pub cursor: CursorSettings,
    #[serde(default)]
    pub audio: AudioSettings,
    pub trim: TrimRange,
    pub zoom_segments: Vec<ZoomSegment>,
    #[serde(default)]
    pub speed_segments: Vec<SpeedSegment>,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: "Untitled Recording".to_string(),
            aspect_ratio: AspectRatio::default(),
            background: BackgroundStyle::default(),
            frame: FrameStyle::default(),
            motion: MotionSettings::default(),
            cursor: CursorSettings::default(),
            audio: AudioSettings::default(),
            trim: TrimRange::default(),
            zoom_segments: Vec::new(),
            speed_segments: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveKeystroke {
    pub keys: Vec<String>,
    pub opacity: f64,
    pub scale: f64,
    pub progress: f64,
}

fn default_half() -> f64 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveRipple {
    pub x: f64,
    pub y: f64,
    /// Normalized animation progress in `(0.0, 1.0]`.
    pub progress: f64,
    pub button: MouseButton,
}

/// Deterministic per-frame motion evaluation output consumed identically by
/// the React WebGL2/WebGPU live preview and the headless Rust `wgpu` exporter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameState {
    pub t_sec: f64,
    /// Camera viewport center X in normalized source coordinates `[0.0, 1.0]`.
    pub camera_x: f64,
    /// Camera viewport center Y in normalized source coordinates `[0.0, 1.0]`.
    pub camera_y: f64,
    /// Camera magnification (`>= 1.0`).
    pub camera_zoom: f64,
    /// Camera center X velocity (normalized source units/sec) for directional motion blur.
    pub camera_vx: f64,
    /// Camera center Y velocity (normalized source units/sec) for directional motion blur.
    pub camera_vy: f64,
    /// Camera zoom velocity (zoom units/sec) for radial/zoom motion blur.
    pub camera_vzoom: f64,
    /// Smoothed vector cursor X in normalized source coordinates `[0.0, 1.0]`.
    pub cursor_x: f64,
    /// Smoothed vector cursor Y in normalized source coordinates `[0.0, 1.0]`.
    pub cursor_y: f64,
    /// Cursor velocity X (normalized units/sec).
    pub cursor_vx: f64,
    /// Cursor velocity Y (normalized units/sec).
    pub cursor_vy: f64,
    /// Click squish scale (`1.0` resting, dips to `~0.84` on click).
    pub cursor_scale: f64,
    /// Motion tilt angle in radians proportional to horizontal velocity.
    pub cursor_tilt: f64,
    /// Smooth idle fade opacity in `[0.0, 1.0]`.
    pub cursor_opacity: f64,
    pub cursor_kind: CursorKind,
    /// Most recent active click ripple progress (`0.0` when inactive, `(0.0, 1.0]` while expanding).
    pub ripple_progress: f64,
    pub ripple_x: f64,
    pub ripple_y: f64,
    /// All concurrently expanding click ripples (up to 4 most recent).
    pub active_ripples: Vec<ActiveRipple>,
    /// Unsmoothed raw recorded cursor X in video UV `[0.0, 1.0]` (for accuracy diagnostics).
    #[serde(default = "default_half")]
    pub raw_cursor_x: f64,
    /// Unsmoothed raw recorded cursor Y in video UV `[0.0, 1.0]` (for accuracy diagnostics).
    #[serde(default = "default_half")]
    pub raw_cursor_y: f64,
    /// Desired unclamped camera focus target X in video UV `[0.0, 1.0]` (for accuracy diagnostics).
    #[serde(default = "default_half")]
    pub camera_target_x: f64,
    /// Desired unclamped camera focus target Y in video UV `[0.0, 1.0]` (for accuracy diagnostics).
    #[serde(default = "default_half")]
    pub camera_target_y: f64,
    /// Active ZoomSegment ID at `t_sec`, if zoomed.
    #[serde(default)]
    pub active_zoom_id: Option<String>,
    /// Trigger reason of the active ZoomSegment, if any.
    #[serde(default)]
    pub trigger_reason: Option<ZoomTriggerReason>,
    /// Currently visible frosted shortcut HUD chord, if any.
    #[serde(default)]
    pub active_keystroke: Option<ActiveKeystroke>,
}

impl Default for FrameState {
    fn default() -> Self {
        Self {
            t_sec: 0.0,
            camera_x: 0.5,
            camera_y: 0.5,
            camera_zoom: 1.0,
            camera_vx: 0.0,
            camera_vy: 0.0,
            camera_vzoom: 0.0,
            cursor_x: 0.5,
            cursor_y: 0.5,
            cursor_vx: 0.0,
            cursor_vy: 0.0,
            cursor_scale: 1.0,
            cursor_tilt: 0.0,
            cursor_opacity: 1.0,
            cursor_kind: CursorKind::Arrow,
            ripple_progress: 0.0,
            ripple_x: 0.5,
            ripple_y: 0.5,
            active_ripples: Vec::new(),
            raw_cursor_x: 0.5,
            raw_cursor_y: 0.5,
            camera_target_x: 0.5,
            camera_target_y: 0.5,
            active_zoom_id: None,
            trigger_reason: None,
            active_keystroke: None,
        }
    }
}
