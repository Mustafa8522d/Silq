export type AspectRatio =
  | "ratio16x9"
  | "ratio4x3"
  | "ratio1x1"
  | "ratio9x16"
  | "native";

export type MotionPreset = "snappy" | "silky" | "bouncy";

export type MouseButton = "left" | "right" | "middle";

export type ClickKind = "down" | "up" | "double_click";

export type CursorKind =
  | "arrow"
  | "pointer"
  | "text_beam"
  | "crosshair"
  | "resize"
  | "hidden";

export type BackgroundKind =
  | "mesh_gradient"
  | "solid"
  | "wallpaper"
  | "transparent";

export type CursorVisualStyle =
  | "classic_dark"
  | "classic_light"
  | "minimal_ring";

export interface SpringConfig {
  stiffness: number;
  damping: number;
  mass: number;
}

export interface CursorSample {
  t_sec: number;
  x: number;
  y: number;
  button_down: boolean;
  cursor_kind: CursorKind;
}

export interface ClickEvent {
  t_sec: number;
  x: number;
  y: number;
  button: MouseButton;
  kind: ClickKind;
  drag_distance: number;
}

export interface KeystrokeEvent {
  t_sec: number;
  keys: string[];
  is_shortcut: boolean;
  is_text_input: boolean;
}

export interface ScrollEvent {
  t_sec: number;
  x: number;
  y: number;
  delta_x: number;
  delta_y: number;
}

export interface RecordingEvents {
  schema_version: number;
  source_width: number;
  source_height: number;
  fps: number;
  duration_sec: number;
  dpi_scale: number;
  cursor_samples: CursorSample[];
  click_events: ClickEvent[];
  keystroke_events: KeystrokeEvent[];
  scroll_events: ScrollEvent[];
}

export type ZoomTriggerReason =
  | "click"
  | "double_click"
  | "drag"
  | "typing"
  | "dwell"
  | "scroll"
  | "manual";

export interface ZoomFocusPoint {
  t_sec: number;
  x: number;
  y: number;
  zoom?: number | null;
  is_drag?: boolean;
  drag_end_sec?: number | null;
}

export interface ZoomSegment {
  id: string;
  start_sec: number;
  end_sec: number;
  target_x: number;
  target_y: number;
  zoom: number;
  focus_points: ZoomFocusPoint[];
  follow_cursor: boolean;
  auto_generated: boolean;
  trigger_reason?: ZoomTriggerReason;
  auto_target_x?: number | null;
  auto_target_y?: number | null;
}

export interface SpeedSegment {
  id: string;
  start_sec: number;
  end_sec: number;
  speed: number;
  auto_generated: boolean;
}

export interface BackgroundStyle {
  kind: BackgroundKind;
  preset_id: string;
  colors: [number, number, number, number][];
  angle_deg: number;
  noise_amount: number;
  wallpaper_path: string | null;
}

export interface FrameStyle {
  padding: number;
  border_radius: number;
  shadow_intensity: number;
  shadow_spread: number;
  inset_border_opacity: number;
}

export interface MotionSettings {
  preset: MotionPreset;
  custom_spring: SpringConfig | null;
  default_zoom: number;
  look_ahead_ms: number;
  deadzone_radius: number;
  click_cluster_gap_sec: number;
  click_hold_after_sec: number;
  motion_blur_shutter: number;
  dwell_zoom_enabled?: boolean;
}

export interface CursorSettings {
  visible: boolean;
  size: number;
  style: CursorVisualStyle;
  smooth_min_cutoff: number;
  smooth_beta: number;
  smooth_d_cutoff: number;
  tilt_strength: number;
  click_squish: boolean;
  click_ripple: boolean;
  ripple_color: [number, number, number, number];
  auto_hide_idle_sec: number;
  show_keystroke_hud?: boolean;
}

export interface TrimRange {
  in_sec: number;
  out_sec: number;
}

export type ClickSfxPreset = "default" | "sharp" | "deep";

export interface AudioSettings {
  click_sfx_enabled: boolean;
  click_sfx_volume: number;
  click_sfx_humanize: boolean;
  click_sfx_double_accent: boolean;
  click_sfx_preset: ClickSfxPreset;
  click_sfx_path: string | null;
  zoom_sfx_enabled?: boolean;
  zoom_sfx_volume?: number;
  zoom_sfx_path?: string | null;
}

export interface UserStyleDefaults {
  schema_version: number;
  aspect_ratio: AspectRatio;
  background: BackgroundStyle;
  frame: FrameStyle;
  motion: MotionSettings;
  cursor: CursorSettings;
  audio: AudioSettings;
  countdown_enabled: boolean;
  language?: string;
}

export interface ProjectSettings {
  schema_version: number;
  name: string;
  aspect_ratio: AspectRatio;
  background: BackgroundStyle;
  frame: FrameStyle;
  motion: MotionSettings;
  cursor: CursorSettings;
  audio?: AudioSettings;
  trim: TrimRange;
  zoom_segments: ZoomSegment[];
  speed_segments?: SpeedSegment[];
}

export interface ActiveKeystroke {
  keys: string[];
  opacity: number;
  scale: number;
  progress: number;
}

export interface ActiveRipple {
  x: number;
  y: number;
  progress: number;
  button: MouseButton;
}

export interface FrameState {
  t_sec: number;
  camera_x: number;
  camera_y: number;
  camera_zoom: number;
  camera_vx: number;
  camera_vy: number;
  camera_vzoom: number;
  cursor_x: number;
  cursor_y: number;
  cursor_vx: number;
  cursor_vy: number;
  cursor_scale: number;
  cursor_tilt: number;
  cursor_opacity: number;
  cursor_kind: CursorKind;
  ripple_progress: number;
  ripple_x: number;
  ripple_y: number;
  active_ripples: ActiveRipple[];
  raw_cursor_x?: number;
  raw_cursor_y?: number;
  camera_target_x?: number;
  camera_target_y?: number;
  active_zoom_id?: string | null;
  trigger_reason?: ZoomTriggerReason | null;
  active_keystroke?: ActiveKeystroke | null;
}

export interface RecentProjectSummary {
  project_dir: string;
  name: string;
  duration_sec: number;
  source_width: number;
  source_height: number;
  aspect_ratio: AspectRatio;
  zoom_count: number;
  has_system_audio: boolean;
  has_mic_audio: boolean;
  modified_ms: number;
}

export interface LoadedProject {
  project_dir: string;
  raw_video_path: string;
  system_audio_path: string | null;
  mic_audio_path: string | null;
  events: RecordingEvents;
  project: ProjectSettings;
}
