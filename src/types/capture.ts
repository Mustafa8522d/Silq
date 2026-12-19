export const REGION_SELECTED_EVENT = "silq://region-selected";
export const REGION_CANCELLED_EVENT = "silq://region-cancelled";
export const COUNTDOWN_TICK_EVENT = "silq://countdown-tick";

export interface MappedRegionTarget {
  target: CaptureTargetRequest;
  bounds: CaptureBounds;
  crop_offset_x: number;
  crop_offset_y: number;
  display_name: string;
  dpi_scale: number;
  label: string;
}

export interface CountdownTick {
  remaining: number;
  total: number;
}

export interface CaptureBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DisplayTarget {
  id: string;
  hmonitor: number;
  name: string;
  device_name: string;
  bounds: CaptureBounds;
  dpi_scale: number;
  is_primary: boolean;
}

export interface WindowTarget {
  id: string;
  hwnd: number;
  title: string;
  process_name: string;
  bounds: CaptureBounds;
  dpi_scale: number;
}

export interface CaptureTargets {
  displays: DisplayTarget[];
  windows: WindowTarget[];
  ffmpeg_available: boolean;
  ffmpeg_path: string | null;
  detected_encoder: string;
}

export type CaptureTargetRequest =
  | { kind: "display"; hmonitor: number }
  | { kind: "window"; hwnd: number }
  | {
      kind: "region";
      hmonitor: number;
      x: number;
      y: number;
      width: number;
      height: number;
    };

export interface RecordingConfig {
  target: CaptureTargetRequest;
  fps?: number;
  capture_system_audio?: boolean;
  capture_mic_audio?: boolean;
  output_dir?: string | null;
  project_name?: string | null;
}

export interface RecordingStatus {
  is_recording: boolean;
  elapsed_sec: number;
  frames_encoded: number;
  target_label: string | null;
  encoder: string | null;
  project_dir: string | null;
}

export interface RecordingResult {
  project_dir: string;
  raw_video_path: string;
  events_path: string;
  project_path: string;
  system_audio_path: string | null;
  mic_audio_path: string | null;
  duration_sec: number;
  frames_encoded: number;
  source_width: number;
  source_height: number;
  encoder_used: string;
  warnings: string[];
}
