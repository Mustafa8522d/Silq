use bytemuck::{Pod, Zeroable};

use crate::project::schema::{
    BackgroundKind, CursorKind, CursorVisualStyle, FrameState, ProjectSettings,
};

/// Canonical 256-byte `vec4`-aligned GPU uniform buffer shared 1:1 between
/// `src-tauri/src/render/shaders/composite.wgsl` (Rust `wgpu` export) and
/// `src/webgl/composite.frag.glsl` (React WebGL2 60fps live preview).
///
/// Every color input is supplied in standard sRGB `[0.0, 1.0]` and decoded to
/// linear light inside the shaders so both backends match with zero gamma drift.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct CompositorUniforms {
    /// `[output_width, output_height, source_width, source_height]` in pixels.
    pub resolution: [f32; 4],
    /// `[camera_x, camera_y, camera_zoom, motion_blur_shutter]`.
    pub camera: [f32; 4],
    /// `[camera_vx, camera_vy, camera_vzoom, time_sec]`.
    pub camera_vel: [f32; 4],
    /// `[padding_frac, border_radius_px_at_1080p, shadow_intensity, shadow_spread]`.
    pub frame_style: [f32; 4],
    /// `[inset_border_opacity, bg_kind (0=mesh,1=solid,2=transparent), bg_angle_rad, bg_noise]`.
    pub style_flags: [f32; 4],
    /// Background sRGB RGBA control colors `0..=3`.
    pub bg_color0: [f32; 4],
    pub bg_color1: [f32; 4],
    pub bg_color2: [f32; 4],
    pub bg_color3: [f32; 4],
    /// `[cursor_x, cursor_y, cursor_scale, cursor_tilt_rad]`.
    pub cursor_pose: [f32; 4],
    /// `[cursor_opacity, cursor_size, cursor_kind_idx, cursor_style_idx]`.
    pub cursor_meta: [f32; 4],
    /// Click ripple sRGB RGBA color.
    pub ripple_color: [f32; 4],
    /// Up to 4 simultaneous click ripples: `[x, y, progress, active_flag]`.
    pub ripples: [[f32; 4]; 4],
}

impl CompositorUniforms {
    pub fn from_frame(
        output_width: u32,
        output_height: u32,
        source_width: u32,
        source_height: u32,
        frame: &FrameState,
        project: &ProjectSettings,
    ) -> Self {
        let bg_kind_idx = match project.background.kind {
            BackgroundKind::MeshGradient | BackgroundKind::Wallpaper => 0.0,
            BackgroundKind::Solid => 1.0,
            BackgroundKind::Transparent => 2.0,
        };

        let cursor_kind_idx = match frame.cursor_kind {
            CursorKind::Arrow | CursorKind::Crosshair | CursorKind::Resize => 0.0,
            CursorKind::Pointer => 1.0,
            CursorKind::TextBeam => 2.0,
            CursorKind::Hidden => 3.0,
        };

        let cursor_style_idx = match project.cursor.style {
            CursorVisualStyle::ClassicDark => 0.0,
            CursorVisualStyle::ClassicLight => 1.0,
            CursorVisualStyle::MinimalRing => 2.0,
        };

        let mut ripples = [[0.0_f32; 4]; 4];
        if project.cursor.click_ripple {
            if !frame.active_ripples.is_empty() {
                for (slot, r) in ripples.iter_mut().zip(frame.active_ripples.iter().take(4)) {
                    *slot = [r.x as f32, r.y as f32, r.progress as f32, 1.0];
                }
            } else if frame.ripple_progress > 0.0 {
                ripples[0] = [
                    frame.ripple_x as f32,
                    frame.ripple_y as f32,
                    frame.ripple_progress as f32,
                    1.0,
                ];
            }
        }

        let effective_opacity = if project.cursor.visible && frame.cursor_kind != CursorKind::Hidden
        {
            frame.cursor_opacity.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        Self {
            resolution: [
                output_width.max(1) as f32,
                output_height.max(1) as f32,
                source_width.max(1) as f32,
                source_height.max(1) as f32,
            ],
            camera: [
                frame.camera_x as f32,
                frame.camera_y as f32,
                frame.camera_zoom.max(1.0) as f32,
                project.motion.motion_blur_shutter.clamp(0.0, 1.5),
            ],
            camera_vel: [
                frame.camera_vx as f32,
                frame.camera_vy as f32,
                frame.camera_vzoom as f32,
                frame.t_sec as f32,
            ],
            frame_style: [
                project.frame.padding.clamp(0.0, 0.25),
                project.frame.border_radius.clamp(0.0, 64.0),
                project.frame.shadow_intensity.clamp(0.0, 1.0),
                project.frame.shadow_spread.clamp(0.25, 2.5),
            ],
            style_flags: [
                project.frame.inset_border_opacity.clamp(0.0, 1.0),
                bg_kind_idx,
                project.background.angle_deg.to_radians(),
                project.background.noise_amount.clamp(0.0, 2.0),
            ],
            bg_color0: project.background.colors[0],
            bg_color1: project.background.colors[1],
            bg_color2: project.background.colors[2],
            bg_color3: project.background.colors[3],
            cursor_pose: [
                frame.cursor_x as f32,
                frame.cursor_y as f32,
                frame.cursor_scale.clamp(0.5, 1.5) as f32,
                frame.cursor_tilt as f32,
            ],
            cursor_meta: [
                effective_opacity,
                project.cursor.size.clamp(0.4, 3.0),
                cursor_kind_idx,
                cursor_style_idx,
            ],
            ripple_color: project.cursor.ripple_color,
            ripples,
        }
    }
}

const _: () = assert!(std::mem::size_of::<CompositorUniforms>() == 256);
