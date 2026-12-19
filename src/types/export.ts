import type { ProjectSettings } from "./project";

export const EXPORT_PROGRESS_EVENT = "silq://export-progress";
export const FFMPEG_SETUP_PROGRESS_EVENT = "silq://ffmpeg-setup-progress";

export interface FfmpegSetupProgress {
  stage: "downloading" | "extracting" | "verifying" | "completed" | "cancelled";
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number;
  detail: string;
}

export type ExportFormat = "mp4" | "github_gif" | "webp";

export type ExportResolution = "source" | "1080p" | "4k";

export type ExportStage =
  | "preparing"
  | "compositing"
  | "encoding_gif_palette"
  | "encoding_gif"
  | "finalizing"
  | "completed"
  | "cancelled";

export interface ExportRequest {
  project_dir: string;
  output_path: string;
  format: ExportFormat;
  resolution?: ExportResolution;
  fps?: number;
  webp_quality?: number;
  include_system_audio?: boolean;
  include_mic_audio?: boolean;
  project_override?: ProjectSettings | null;
}

export interface ExportProgress {
  stage: ExportStage;
  percent: number;
  current_frame: number;
  total_frames: number;
  fps: number;
  eta_sec: number;
  output_bytes: number;
  detail: string | null;
}

export interface ExportResult {
  output_path: string;
  format: ExportFormat;
  width: number;
  height: number;
  fps: number;
  duration_sec: number;
  frames_exported: number;
  file_size_bytes: number;
  elapsed_sec: number;
  encoder_used: string;
  audio_tracks_muxed: number;
  gif_budget_note: string | null;
}

export interface FfmpegStatus {
  available: boolean;
  ffmpeg_path: string | null;
  ffprobe_path: string | null;
  version: string | null;
  detected_encoder: string;
  hardware_accelerated: boolean;
  setup_hint: string | null;
}
