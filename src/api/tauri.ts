import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  CaptureBounds,
  CaptureTargets,
  MappedRegionTarget,
  RecordingConfig,
  RecordingResult,
  RecordingStatus,
} from "../types/capture";
import type {
  ExportFormat,
  ExportRequest,
  ExportResult,
  FfmpegStatus,
} from "../types/export";
import type {
  FrameState,
  LoadedProject,
  MotionSettings,
  ProjectSettings,
  RecentProjectSummary,
  RecordingEvents,
  SpeedSegment,
  TrimRange,
  UserStyleDefaults,
  ZoomSegment,
} from "../types/project";

export const HOTKEY_TOGGLE_RECORD_EVENT = "silq://hotkey-toggle-record";

export function toAssetUrl(localPath: string): string {
  return convertFileSrc(localPath);
}

export async function listCaptureTargets(): Promise<CaptureTargets> {
  return invoke<CaptureTargets>("list_capture_targets");
}

export async function startRecording(
  config: RecordingConfig
): Promise<RecordingStatus> {
  return invoke<RecordingStatus>("start_recording", { config });
}

export async function stopRecording(): Promise<RecordingResult> {
  return invoke<RecordingResult>("stop_recording");
}

export async function getRecordingStatus(): Promise<RecordingStatus> {
  return invoke<RecordingStatus>("get_recording_status");
}

export async function checkFfmpegStatus(): Promise<FfmpegStatus> {
  return invoke<FfmpegStatus>("check_ffmpeg_status");
}

export async function downloadFfmpeg(): Promise<FfmpegStatus> {
  return invoke<FfmpegStatus>("download_ffmpeg");
}

export async function cancelFfmpegDownload(): Promise<boolean> {
  return invoke<boolean>("cancel_ffmpeg_download");
}

export async function getVirtualScreenBounds(): Promise<CaptureBounds> {
  return invoke<CaptureBounds>("get_virtual_screen_bounds");
}

export async function openRegionSelector(): Promise<CaptureBounds> {
  return invoke<CaptureBounds>("open_region_selector");
}

export async function confirmRegionSelection(
  rect: CaptureBounds
): Promise<MappedRegionTarget> {
  return invoke<MappedRegionTarget>("confirm_region_selection", { rect });
}

export async function cancelRegionSelection(): Promise<void> {
  return invoke<void>("cancel_region_selection");
}

export async function runRecordingCountdown(
  seconds = 3,
  centerX?: number | null,
  centerY?: number | null
): Promise<boolean> {
  return invoke<boolean>("run_recording_countdown", {
    seconds,
    centerX: centerX ?? null,
    centerY: centerY ?? null,
  });
}

export async function cancelRecordingCountdown(): Promise<boolean> {
  return invoke<boolean>("cancel_recording_countdown");
}

export async function loadDefaultSettings(): Promise<UserStyleDefaults> {
  return invoke<UserStyleDefaults>("load_default_settings");
}

export async function saveDefaultSettings(
  project: ProjectSettings,
  countdownEnabled?: boolean,
  language?: string
): Promise<UserStyleDefaults> {
  return invoke<UserStyleDefaults>("save_default_settings", {
    project,
    countdownEnabled: countdownEnabled ?? null,
    language: language ?? null,
  });
}

export async function resetDefaultSettings(): Promise<UserStyleDefaults> {
  return invoke<UserStyleDefaults>("reset_default_settings");
}

export async function setCountdownDefault(
  enabled: boolean
): Promise<UserStyleDefaults> {
  return invoke<UserStyleDefaults>("set_countdown_default", { enabled });
}

export async function setLanguageDefault(
  language: string
): Promise<UserStyleDefaults> {
  return invoke<UserStyleDefaults>("set_language_default", { language });
}

export async function setExcludeFromCapture(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_exclude_from_capture", { enabled });
}

export async function listRecentProjects(): Promise<RecentProjectSummary[]> {
  return invoke<RecentProjectSummary[]>("list_recent_projects");
}

export async function loadProject(projectDir: string): Promise<LoadedProject> {
  return invoke<LoadedProject>("load_project", { projectDir });
}

export async function saveProjectSettings(
  projectDir: string,
  project: ProjectSettings
): Promise<void> {
  return invoke<void>("save_project_settings", { projectDir, project });
}

export async function generateAutoZoom(
  events: RecordingEvents,
  motion: MotionSettings
): Promise<ZoomSegment[]> {
  return invoke<ZoomSegment[]>("generate_auto_zoom", { events, motion });
}

export async function detectDeadAir(
  events: RecordingEvents,
  minIdleSec?: number,
  speed?: number
): Promise<SpeedSegment[]> {
  return invoke<SpeedSegment[]>("detect_dead_air", {
    events,
    minIdleSec: minIdleSec ?? null,
    speed: speed ?? null,
  });
}

export async function suggestTrimSilence(
  events: RecordingEvents
): Promise<TrimRange | null> {
  return invoke<TrimRange | null>("suggest_trim_silence", { events });
}

export async function evaluateTimeline(
  events: RecordingEvents,
  project: ProjectSettings,
  startSec: number,
  endSec: number,
  fps: number
): Promise<FrameState[]> {
  return invoke<FrameState[]>("evaluate_timeline", {
    events,
    project,
    startSec,
    endSec,
    fps,
  });
}

export async function defaultExportPath(
  projectName: string,
  format: ExportFormat
): Promise<string> {
  return invoke<string>("default_export_path", { projectName, format });
}

export async function startExport(request: ExportRequest): Promise<ExportResult> {
  return invoke<ExportResult>("start_export", { request });
}

export async function cancelExport(): Promise<boolean> {
  return invoke<boolean>("cancel_export");
}

export async function copyFileToClipboard(path: string): Promise<string> {
  return invoke<string>("copy_file_to_clipboard", { path });
}

export async function revealInExplorer(path: string): Promise<void> {
  return invoke<void>("reveal_in_explorer", { path });
}

export async function readClickSfxBytes(
  preset: string,
  customPath: string | null
): Promise<number[]> {
  return invoke<number[]>("read_click_sfx_bytes", {
    preset,
    customPath,
  });
}

export async function readZoomSfxBytes(
  customPath: string | null
): Promise<number[] | null> {
  return invoke<number[] | null>("read_zoom_sfx_bytes", { customPath });
}

export async function pickClickSfxFile(): Promise<string | null> {
  return invoke<string | null>("pick_click_sfx_file");
}

export async function pickExportFolder(): Promise<string | null> {
  return invoke<string | null>("pick_export_folder");
}

export async function openRecordingsFolder(): Promise<void> {
  return invoke<void>("open_recordings_folder");
}
