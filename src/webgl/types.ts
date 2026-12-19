import type {
  BackgroundStyle,
  FrameState,
  ProjectSettings,
} from "../types/project";

/** Exact 256-byte (64 f32) std140 UBO layout mirroring `src-tauri/src/render/uniforms.rs`. */
export const COMPOSITOR_UNIFORM_FLOATS = 64;
export const COMPOSITOR_UNIFORM_BYTES = 256;

export interface BackgroundPresetOption {
  id: string;
  label: string;
  style: BackgroundStyle;
}

/** Curated anti-slop studio presets — exact RGBA match with `schema.rs`. */
export const BACKGROUND_PRESETS: BackgroundPresetOption[] = [
  {
    id: "obsidian_mist",
    label: "Obsidian Mist",
    style: {
      kind: "mesh_gradient",
      preset_id: "obsidian_mist",
      colors: [
        [0.059, 0.067, 0.09, 1.0],
        [0.11, 0.137, 0.188, 1.0],
        [0.043, 0.051, 0.071, 1.0],
        [0.157, 0.192, 0.255, 1.0],
      ],
      angle_deg: 132.0,
      noise_amount: 1.0,
      wallpaper_path: null,
    },
  },
  {
    id: "warm_alabaster",
    label: "Warm Alabaster",
    style: {
      kind: "mesh_gradient",
      preset_id: "warm_alabaster",
      colors: [
        [0.925, 0.918, 0.894, 1.0],
        [0.863, 0.851, 0.816, 1.0],
        [0.961, 0.957, 0.941, 1.0],
        [0.816, 0.796, 0.757, 1.0],
      ],
      angle_deg: 135.0,
      noise_amount: 1.0,
      wallpaper_path: null,
    },
  },
  {
    id: "midnight_slate",
    label: "Midnight Slate",
    style: {
      kind: "mesh_gradient",
      preset_id: "midnight_slate",
      colors: [
        [0.051, 0.075, 0.129, 1.0],
        [0.114, 0.176, 0.267, 1.0],
        [0.039, 0.059, 0.102, 1.0],
        [0.169, 0.247, 0.361, 1.0],
      ],
      angle_deg: 140.0,
      noise_amount: 1.0,
      wallpaper_path: null,
    },
  },
  {
    id: "nordic_dusk",
    label: "Nordic Dusk",
    style: {
      kind: "mesh_gradient",
      preset_id: "nordic_dusk",
      colors: [
        [0.106, 0.141, 0.196, 1.0],
        [0.18, 0.243, 0.329, 1.0],
        [0.071, 0.094, 0.133, 1.0],
        [0.231, 0.302, 0.388, 1.0],
      ],
      angle_deg: 125.0,
      noise_amount: 1.0,
      wallpaper_path: null,
    },
  },
  {
    id: "graphite_carbon",
    label: "Graphite Carbon",
    style: {
      kind: "mesh_gradient",
      preset_id: "graphite_carbon",
      colors: [
        [0.078, 0.086, 0.098, 1.0],
        [0.137, 0.153, 0.18, 1.0],
        [0.055, 0.063, 0.071, 1.0],
        [0.176, 0.196, 0.231, 1.0],
      ],
      angle_deg: 130.0,
      noise_amount: 1.0,
      wallpaper_path: null,
    },
  },
  {
    id: "soft_sand",
    label: "Soft Sand",
    style: {
      kind: "mesh_gradient",
      preset_id: "soft_sand",
      colors: [
        [0.165, 0.145, 0.129, 1.0],
        [0.243, 0.212, 0.184, 1.0],
        [0.106, 0.094, 0.086, 1.0],
        [0.322, 0.278, 0.243, 1.0],
      ],
      angle_deg: 120.0,
      noise_amount: 1.0,
      wallpaper_path: null,
    },
  },
  {
    id: "matte_charcoal",
    label: "Matte Charcoal",
    style: {
      kind: "solid",
      preset_id: "matte_charcoal",
      colors: [
        [0.078, 0.082, 0.094, 1.0],
        [0.078, 0.082, 0.094, 1.0],
        [0.078, 0.082, 0.094, 1.0],
        [0.078, 0.082, 0.094, 1.0],
      ],
      angle_deg: 0.0,
      noise_amount: 0.7,
      wallpaper_path: null,
    },
  },
  {
    id: "transparent",
    label: "Transparent",
    style: {
      kind: "transparent",
      preset_id: "transparent",
      colors: [
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
      ],
      angle_deg: 0.0,
      noise_amount: 0.0,
      wallpaper_path: null,
    },
  },
];

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

/**
 * Packs `FrameState` + `ProjectSettings` directly into a reusable 64-float
 * std140 buffer (zero heap allocation per frame).
 */
export function packCompositorUniforms(
  out: Float32Array,
  outputWidth: number,
  outputHeight: number,
  sourceWidth: number,
  sourceHeight: number,
  frame: FrameState,
  project: ProjectSettings
): void {
  const bgKind =
    project.background.kind === "transparent"
      ? 2.0
      : project.background.kind === "solid"
        ? 1.0
        : 0.0;

  const cursorKind =
    frame.cursor_kind === "pointer"
      ? 1.0
      : frame.cursor_kind === "text_beam"
        ? 2.0
        : frame.cursor_kind === "hidden"
          ? 3.0
          : 0.0;

  const cursorStyle =
    project.cursor.style === "classic_light"
      ? 1.0
      : project.cursor.style === "minimal_ring"
        ? 2.0
        : 0.0;

  const effectiveOpacity =
    project.cursor.visible && frame.cursor_kind !== "hidden"
      ? clamp(frame.cursor_opacity, 0.0, 1.0)
      : 0.0;

  // [0] resolution
  out[0] = Math.max(1, outputWidth);
  out[1] = Math.max(1, outputHeight);
  out[2] = Math.max(1, sourceWidth);
  out[3] = Math.max(1, sourceHeight);

  // [1] camera
  out[4] = frame.camera_x;
  out[5] = frame.camera_y;
  out[6] = Math.max(1.0, frame.camera_zoom);
  out[7] = clamp(project.motion.motion_blur_shutter, 0.0, 1.5);

  // [2] camera_vel
  out[8] = frame.camera_vx;
  out[9] = frame.camera_vy;
  out[10] = frame.camera_vzoom;
  out[11] = frame.t_sec;

  // [3] frame_style
  out[12] = clamp(project.frame.padding, 0.0, 0.25);
  out[13] = clamp(project.frame.border_radius, 0.0, 64.0);
  out[14] = clamp(project.frame.shadow_intensity, 0.0, 1.0);
  out[15] = clamp(project.frame.shadow_spread, 0.25, 2.5);

  // [4] style_flags
  out[16] = clamp(project.frame.inset_border_opacity, 0.0, 1.0);
  out[17] = bgKind;
  out[18] = (project.background.angle_deg * Math.PI) / 180.0;
  out[19] = clamp(project.background.noise_amount, 0.0, 2.0);

  // [5..9] bg_color0..3
  const fallbackColor: [number, number, number, number] = [0.06, 0.07, 0.09, 1.0];
  for (let c = 0; c < 4; c++) {
    const col = project.background.colors[c] ?? fallbackColor;
    const base = 20 + c * 4;
    out[base] = col[0];
    out[base + 1] = col[1];
    out[base + 2] = col[2];
    out[base + 3] = col[3];
  }

  // [9] cursor_pose
  out[36] = frame.cursor_x;
  out[37] = frame.cursor_y;
  out[38] = clamp(frame.cursor_scale, 0.5, 1.5);
  out[39] = frame.cursor_tilt;

  // [10] cursor_meta
  out[40] = effectiveOpacity;
  out[41] = clamp(project.cursor.size, 0.4, 3.0);
  out[42] = cursorKind;
  out[43] = cursorStyle;

  // [11] ripple_color
  out[44] = project.cursor.ripple_color[0];
  out[45] = project.cursor.ripple_color[1];
  out[46] = project.cursor.ripple_color[2];
  out[47] = project.cursor.ripple_color[3];

  // [12..16] ripples[0..4]
  for (let i = 0; i < 16; i++) {
    out[48 + i] = 0.0;
  }
  if (project.cursor.click_ripple) {
    if (frame.active_ripples.length > 0) {
      const count = Math.min(4, frame.active_ripples.length);
      for (let i = 0; i < count; i++) {
        const r = frame.active_ripples[i];
        const base = 48 + i * 4;
        out[base] = r.x;
        out[base + 1] = r.y;
        out[base + 2] = r.progress;
        out[base + 3] = 1.0;
      }
    } else if (frame.ripple_progress > 0.0) {
      out[48] = frame.ripple_x;
      out[49] = frame.ripple_y;
      out[50] = frame.ripple_progress;
      out[51] = 1.0;
    }
  }
}
