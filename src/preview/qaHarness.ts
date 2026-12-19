import { playbackEngine } from "../store/playbackEngine";
import { useStudioStore } from "../store/studioStore";
import type { FrameState, LoadedProject, ProjectSettings } from "../types/project";
import { BACKGROUND_PRESETS } from "../webgl/types";

/**
 * Isolated non-Tauri browser preview harness strictly gated to `?qa=capture|editor|export`
 * when running outside Tauri (`!("__TAURI_INTERNALS__" in window)`).
 * Completely inert inside the native Tauri desktop binary.
 */
export function maybeHydrateQaPreview(): boolean {
  if (typeof window === "undefined" || "__TAURI_INTERNALS__" in window) {
    return false;
  }
  const params = new URLSearchParams(window.location.search);
  const qaMode = params.get("qa");
  if (!qaMode) {
    return false;
  }

  const obsidian = BACKGROUND_PRESETS[0].style;
  const project: ProjectSettings = {
    schema_version: 1,
    name: "Silq Product Launch Demo",
    aspect_ratio: "ratio16x9",
    background: { ...obsidian },
    frame: {
      padding: 0.065,
      border_radius: 18,
      shadow_intensity: 0.72,
      shadow_spread: 1.0,
      inset_border_opacity: 0.18,
    },
    motion: {
      preset: "silky",
      custom_spring: null,
      default_zoom: 2.0,
      look_ahead_ms: 200,
      deadzone_radius: 0.28,
      click_cluster_gap_sec: 2.2,
      click_hold_after_sec: 1.1,
      motion_blur_shutter: 0.55,
      dwell_zoom_enabled: true,
    },
    cursor: {
      visible: true,
      size: 1.05,
      style: "classic_dark",
      smooth_min_cutoff: 1.5,
      smooth_beta: 14.0,
      smooth_d_cutoff: 1.0,
      tilt_strength: 0.5,
      click_squish: true,
      click_ripple: true,
      ripple_color: [0.31, 0.55, 1.0, 0.78],
      auto_hide_idle_sec: 2.0,
      show_keystroke_hud: true,
    },
    audio: {
      click_sfx_enabled: true,
      click_sfx_volume: 0.45,
      click_sfx_humanize: true,
      click_sfx_double_accent: true,
      click_sfx_preset: "default",
      click_sfx_path: null,
      zoom_sfx_enabled: false,
      zoom_sfx_volume: 0.2,
      zoom_sfx_path: null,
    },
    trim: { in_sec: 0.6, out_sec: 11.4 },
    speed_segments: [],
    zoom_segments: [
      {
        id: "auto-zoom-0",
        start_sec: 1.4,
        end_sec: 4.2,
        target_x: 0.74,
        target_y: 0.29,
        zoom: 2.1,
        focus_points: [{ t_sec: 1.4, x: 0.74, y: 0.29 }],
        follow_cursor: true,
        auto_generated: true,
      },
      {
        id: "auto-zoom-1",
        start_sec: 5.5,
        end_sec: 8.1,
        target_x: 0.36,
        target_y: 0.62,
        zoom: 1.9,
        focus_points: [{ t_sec: 5.5, x: 0.36, y: 0.62 }],
        follow_cursor: true,
        auto_generated: true,
      },
      {
        id: "auto-zoom-2",
        start_sec: 9.0,
        end_sec: 10.7,
        target_x: 0.68,
        target_y: 0.48,
        zoom: 2.3,
        focus_points: [{ t_sec: 9.0, x: 0.68, y: 0.48 }],
        follow_cursor: true,
        auto_generated: true,
      },
    ],
  };

  const loaded: LoadedProject = {
    project_dir: "C:\\Users\\Studio\\AppData\\Local\\Silq\\Projects\\launch-demo",
    raw_video_path: "qa://synthetic",
    system_audio_path: "qa://sys.wav",
    mic_audio_path: "qa://mic.wav",
    events: {
      schema_version: 1,
      source_width: 1280,
      source_height: 720,
      fps: 60,
      duration_sec: 12.0,
      dpi_scale: 1.25,
      cursor_samples: [],
      click_events: [],
      keystroke_events: [],
      scroll_events: [],
    },
    project,
  };

  useStudioStore.setState({
    ffmpegStatus: {
      available: true,
      ffmpeg_path: "ffmpeg",
      ffprobe_path: "ffprobe",
      version: "ffmpeg 9.1",
      detected_encoder: "NVIDIA NVENC (h264_nvenc)",
      hardware_accelerated: true,
      setup_hint: null,
    },
    targets: {
      displays: [
        {
          id: "display:65537",
          hmonitor: 65537,
          name: "Display 1 (Primary) · 1920×1080",
          device_name: "\\\\.\\DISPLAY1",
          bounds: { x: 0, y: 0, width: 1920, height: 1080 },
          dpi_scale: 1.25,
          is_primary: true,
        },
        {
          id: "display:65539",
          hmonitor: 65539,
          name: "Display 2 · 2560×1440",
          device_name: "\\\\.\\DISPLAY2",
          bounds: { x: 1920, y: 0, width: 2560, height: 1440 },
          dpi_scale: 1.5,
          is_primary: false,
        },
      ],
      windows: [
        {
          id: "window:1001",
          hwnd: 1001,
          title: "silq — Visual Studio Code",
          process_name: "Code.exe",
          bounds: { x: 120, y: 60, width: 1680, height: 960 },
          dpi_scale: 1.25,
        },
        {
          id: "window:1002",
          hwnd: 1002,
          title: "Linear — Roadmap Q4",
          process_name: "chrome.exe",
          bounds: { x: 200, y: 90, width: 1480, height: 880 },
          dpi_scale: 1.25,
        },
      ],
      ffmpeg_available: true,
      ffmpeg_path: "ffmpeg",
      detected_encoder: "NVIDIA NVENC (h264_nvenc)",
    },
    selectedTarget: { kind: "display", hmonitor: 65537 },
    selectedTargetLabel: "Display 1 (Primary) · 1920×1080",
    recentProjects: [
      {
        project_dir: "C:\\Silq\\launch-demo",
        name: "Silq Product Launch",
        duration_sec: 12.0,
        source_width: 1920,
        source_height: 1080,
        aspect_ratio: "ratio16x9",
        zoom_count: 3,
        has_system_audio: true,
        has_mic_audio: true,
        modified_ms: Date.now(),
      },
      {
        project_dir: "C:\\Silq\\cli-walkthrough",
        name: "Rust CLI Walkthrough",
        duration_sec: 28.5,
        source_width: 1920,
        source_height: 1080,
        aspect_ratio: "ratio16x9",
        zoom_count: 5,
        has_system_audio: true,
        has_mic_audio: false,
        modified_ms: Date.now() - 3600_000,
      },
      {
        project_dir: "C:\\Silq\\reels-teaser",
        name: "9:16 Reels Teaser",
        duration_sec: 15.2,
        source_width: 1920,
        source_height: 1080,
        aspect_ratio: "ratio9x16",
        zoom_count: 4,
        has_system_audio: false,
        has_mic_audio: true,
        modified_ms: Date.now() - 7200_000,
      },
    ],
  });

  if (qaMode === "editor" || qaMode === "export") {
    const mockRgba = buildMockDesktopRgba(1280, 720);
    const frame: FrameState = {
      t_sec: 2.5,
      camera_x: 0.5,
      camera_y: 0.5,
      camera_zoom: 1.0,
      camera_vx: 0,
      camera_vy: 0,
      camera_vzoom: 0,
      cursor_x: 0.74,
      cursor_y: 0.29,
      cursor_vx: 0,
      cursor_vy: 0,
      cursor_scale: 1.0,
      cursor_tilt: 0.04,
      cursor_opacity: 1.0,
      cursor_kind: "arrow",
      ripple_progress: 0.32,
      ripple_x: 0.74,
      ripple_y: 0.29,
      active_ripples: [{ x: 0.74, y: 0.29, progress: 0.32, button: "left" }],
      raw_cursor_x: 0.74,
      raw_cursor_y: 0.29,
      camera_target_x: 0.74,
      camera_target_y: 0.29,
      active_zoom_id: "auto-zoom-0",
      trigger_reason: "click",
      active_keystroke: {
        keys: ["Ctrl", "K"],
        opacity: 1.0,
        scale: 1.0,
        progress: 0.35,
      },
    };
    const frames = Array.from({ length: 721 }, (_, idx) => ({
      ...frame,
      t_sec: idx / 60,
    }));

    playbackEngine.setProject(project);
    playbackEngine.setFrameCache(frames, 60, 12.0);
    playbackEngine.setSyntheticSource(mockRgba, 1280, 720);
    playbackEngine.seek(2.5);

    const tabParam = params.get("tab");
    const inspectorTab =
      tabParam === "frame" || tabParam === "motion" || tabParam === "cursor"
        ? tabParam
        : "background";

    useStudioStore.setState({
      mode: "editor",
      loaded,
      inspectorTab,
      selectedZoomId: qaMode === "editor" ? "auto-zoom-0" : null,
      exportModalOpen: qaMode === "export",
    });

    // Ensure WebGL2 renders after initial layout ResizeObserver settles
    setTimeout(() => {
      playbackEngine.seek(2.5);
    }, 180);
  } else if (qaMode === "recording") {
    useStudioStore.setState({
      mode: "capture",
      excludeApplied: true,
      recordingStatus: {
        is_recording: true,
        elapsed_sec: 42.4,
        frames_encoded: 2544,
        target_label: "Display 1 (Primary) · 1920×1080",
        encoder: "NVIDIA NVENC (h264_nvenc)",
        project_dir: "C:\\Silq\\live",
      },
    });
  } else {
    useStudioStore.setState({ mode: "capture" });
  }

  return true;
}

function buildMockDesktopRgba(w: number, h: number): Uint8Array {
  const buf = new Uint8Array(w * h * 4);
  const fill = (
    x0: number,
    y0: number,
    x1: number,
    y1: number,
    r: number,
    g: number,
    b: number
  ) => {
    const sx = Math.max(0, Math.round(x0));
    const ex = Math.min(w, Math.round(x1));
    const sy = Math.max(0, Math.round(y0));
    const ey = Math.min(h, Math.round(y1));
    for (let y = sy; y < ey; y++) {
      for (let x = sx; x < ex; x++) {
        const i = (y * w + x) * 4;
        buf[i] = r;
        buf[i + 1] = g;
        buf[i + 2] = b;
        buf[i + 3] = 255;
      }
    }
  };

  fill(0, 0, w, h, 11, 14, 20);
  fill(0, 0, w, 38, 17, 22, 32);
  fill(0, 38, w, 39, 36, 46, 64);
  fill(0, 39, 205, h, 14, 18, 27);
  fill(205, 39, 206, h, 30, 39, 56);

  for (let i = 0; i < 6; i++) {
    const ry = 62 + i * 42;
    fill(16, ry, 188, ry + 26, i === 1 ? 27 : 20, i === 1 ? 46 : 26, i === 1 ? 82 : 38);
    fill(30, ry + 11, 105 + (i % 3) * 24, ry + 15, i === 1 ? 216 : 120, i === 1 ? 226 : 132, i === 1 ? 240 : 152);
  }

  // Metric cards
  fill(248, 80, 480, 96, 216, 226, 240);
  fill(248, 106, 560, 114, 114, 126, 148);
  fill(248, 142, 725, 290, 18, 25, 39);
  fill(748, 142, 1232, 290, 18, 25, 39);

  for (let b = 0; b < 14; b++) {
    const bx = 274 + b * 31;
    const bh = 28 + ((b * 31) % 86);
    fill(bx, 272 - bh, bx + 16, 272, b === 10 ? 79 : 46, b === 10 ? 140 : 59, b === 10 ? 255 : 84);
  }

  // Primary CTA button at (0.74, 0.29)
  const cx = w * 0.74;
  const cy = h * 0.29;
  fill(cx - 82, cy - 20, cx + 82, cy + 20, 79, 140, 255);
  fill(cx - 42, cy - 3, cx + 42, cy + 3, 245, 248, 255);

  // Code panel
  fill(248, 314, 1232, 682, 15, 20, 31);
  for (let l = 0; l < 9; l++) {
    const ly = 342 + l * 32;
    const indent = 274 + (l % 4) * 24;
    fill(indent, ly, indent + 72 + (l % 3) * 28, ly + 6, 116, 168, 255);
    fill(indent + 114 + (l % 3) * 28, ly, Math.min(1190, indent + 290 + (l * 41) % 180), ly + 6, 198, 208, 224);
  }

  return buf;
}
