use crate::project::schema::{AspectRatio, MotionPreset, SpringConfig};

/// Analytical second-order damped harmonic oscillator:
/// `m * x'' + c * x' + k * (x - target) = 0`
///
/// Closed-form stepping is unconditionally stable for any positive `dt`
/// and guarantees exact position and velocity continuity whenever `target`
/// changes mid-flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring1D {
    pub position: f64,
    pub velocity: f64,
    pub config: SpringConfig,
}

impl Spring1D {
    pub fn new(initial_position: f64, config: SpringConfig) -> Self {
        Self {
            position: initial_position,
            velocity: 0.0,
            config,
        }
    }

    pub fn with_velocity(initial_position: f64, initial_velocity: f64, config: SpringConfig) -> Self {
        Self {
            position: initial_position,
            velocity: initial_velocity,
            config,
        }
    }

    pub fn set_config(&mut self, config: SpringConfig) {
        self.config = config;
    }

    /// Evaluates the spring state after `dt` seconds toward `target` without mutating `self`.
    pub fn peek_step(&self, target: f64, dt: f64) -> (f64, f64) {
        if dt <= 0.0 {
            return (self.position, self.velocity);
        }

        let omega0 = self.config.natural_frequency();
        let zeta = self.config.damping_ratio();
        let u0 = self.position - target;
        let v0 = self.velocity;

        const CRITICAL_EPS: f64 = 1e-4;

        let (u, v) = if (zeta - 1.0).abs() <= CRITICAL_EPS {
            // Critically damped: u(t) = e^(-w0*t) * (A + B*t)
            let a = u0;
            let b = v0 + omega0 * u0;
            let decay = (-omega0 * dt).exp();
            let u_t = decay * (a + b * dt);
            let v_t = decay * (b - omega0 * (a + b * dt));
            (u_t, v_t)
        } else if zeta < 1.0 {
            // Underdamped: u(t) = e^(-zeta*w0*t) * (A*cos(wd*t) + B*sin(wd*t))
            let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
            let a = u0;
            let b = (v0 + zeta * omega0 * u0) / omega_d;
            let decay = (-zeta * omega0 * dt).exp();
            let (sin_t, cos_t) = (omega_d * dt).sin_cos();
            let u_t = decay * (a * cos_t + b * sin_t);
            let v_t = decay
                * ((b * omega_d - a * zeta * omega0) * cos_t
                    - (a * omega_d + b * zeta * omega0) * sin_t);
            (u_t, v_t)
        } else {
            // Overdamped: u(t) = c1*e^(r1*t) + c2*e^(r2*t)
            let gamma = omega0 * (zeta * zeta - 1.0).sqrt();
            let r1 = -zeta * omega0 + gamma;
            let r2 = -zeta * omega0 - gamma;
            let c1 = (v0 - r2 * u0) / (r1 - r2);
            let c2 = u0 - c1;
            let e1 = (r1 * dt).exp();
            let e2 = (r2 * dt).exp();
            let u_t = c1 * e1 + c2 * e2;
            let v_t = c1 * r1 * e1 + c2 * r2 * e2;
            (u_t, v_t)
        };

        (target + u, v)
    }

    /// Advances the spring in place by `dt` seconds toward `target`.
    pub fn step(&mut self, target: f64, dt: f64) -> (f64, f64) {
        let (next_pos, next_vel) = self.peek_step(target, dt);
        self.position = next_pos;
        self.velocity = next_vel;
        (next_pos, next_vel)
    }

    pub fn is_settled(&self, target: f64, pos_eps: f64, vel_eps: f64) -> bool {
        (self.position - target).abs() <= pos_eps && self.velocity.abs() <= vel_eps
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSnapshot {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub vx: f64,
    pub vy: f64,
    pub vzoom: f64,
}

/// Coupled 2D + Zoom camera spring solver maintaining velocity continuity across target changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSpring {
    pub x: Spring1D,
    pub y: Spring1D,
    pub zoom: Spring1D,
}

impl CameraSpring {
    pub fn from_preset(preset: MotionPreset) -> Self {
        Self::from_configs(preset.pan_spring(), preset.zoom_spring())
    }

    pub fn from_configs(pan: SpringConfig, zoom: SpringConfig) -> Self {
        Self {
            x: Spring1D::new(0.5, pan),
            y: Spring1D::new(0.5, pan),
            zoom: Spring1D::new(1.0, zoom),
        }
    }

    pub fn snapshot(&self) -> CameraSnapshot {
        CameraSnapshot {
            x: self.x.position,
            y: self.y.position,
            zoom: self.zoom.position,
            vx: self.x.velocity,
            vy: self.y.velocity,
            vzoom: self.zoom.velocity,
        }
    }

    pub fn step(&mut self, target_x: f64, target_y: f64, target_zoom: f64, dt: f64) -> CameraSnapshot {
        let safe_zoom = target_zoom.max(1.0);
        self.x.step(target_x, dt);
        self.y.step(target_y, dt);
        self.zoom.step(safe_zoom, dt);
        if self.zoom.position < 1.0 {
            self.zoom.position = 1.0;
            if self.zoom.velocity < 0.0 {
                self.zoom.velocity = 0.0;
            }
        }
        self.snapshot()
    }

    pub fn peek_step(&self, target_x: f64, target_y: f64, target_zoom: f64, dt: f64) -> CameraSnapshot {
        let safe_zoom = target_zoom.max(1.0);
        let (x, vx) = self.x.peek_step(target_x, dt);
        let (y, vy) = self.y.peek_step(target_y, dt);
        let (mut zoom, mut vzoom) = self.zoom.peek_step(safe_zoom, dt);
        if zoom < 1.0 {
            zoom = 1.0;
            if vzoom < 0.0 {
                vzoom = 0.0;
            }
        }
        CameraSnapshot {
            x,
            y,
            zoom,
            vx,
            vy,
            vzoom,
        }
    }
}

/// Exact normalized `[0.0, 1.0]^2` scene-space rectangle occupied by the unzoomed
/// captured video window inside the target canvas (accounting for aspect ratio & padding).
///
/// Matches `composite.wgsl`, `composite.frag.glsl`, and `src/webgl/cameraMath.ts` bit-for-bit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowRect {
    pub win_min_x: f64,
    pub win_min_y: f64,
    pub win_size_x: f64,
    pub win_size_y: f64,
}

impl WindowRect {
    /// Computes the unzoomed window rect in normalized canvas space `[0, 1]^2`
    /// for explicit output & source pixel dimensions and padding fraction.
    pub fn from_dimensions(
        out_width: f64,
        out_height: f64,
        src_width: f64,
        src_height: f64,
        padding: f64,
    ) -> Self {
        let ow = out_width.max(2.0);
        let oh = out_height.max(2.0);
        let min_dim = ow.min(oh);
        let pad_px = padding.clamp(0.0, 0.25) * min_dim;
        let avail_w = (ow - 2.0 * pad_px).max(2.0);
        let avail_h = (oh - 2.0 * pad_px).max(2.0);

        let src_aspect = src_width.max(1.0) / src_height.max(1.0);
        let avail_aspect = avail_w / avail_h;

        let (card_w, card_h) = if avail_aspect > src_aspect {
            (avail_h * src_aspect, avail_h)
        } else {
            (avail_w, avail_w / src_aspect)
        };

        let win_size_x = (card_w / ow).clamp(1e-5, 1.0);
        let win_size_y = (card_h / oh).clamp(1e-5, 1.0);
        let win_min_x = 0.5 - win_size_x * 0.5;
        let win_min_y = 0.5 - win_size_y * 0.5;

        Self {
            win_min_x,
            win_min_y,
            win_size_x,
            win_size_y,
        }
    }

    /// Computes the scale-invariant unzoomed window rect for a `ProjectSettings.aspect_ratio`.
    pub fn from_aspect(
        aspect_ratio: AspectRatio,
        src_width: u32,
        src_height: u32,
        padding: f64,
    ) -> Self {
        let sw = src_width.max(2);
        let sh = src_height.max(2);
        let out_aspect = aspect_ratio.ratio(sw, sh).max(1e-3);
        // Scale-invariant reference dimensions preserving exact `out_aspect`
        let (ow, oh) = if out_aspect >= 1.0 {
            (1080.0 * out_aspect, 1080.0)
        } else {
            (1080.0, 1080.0 / out_aspect)
        };
        Self::from_dimensions(ow, oh, sw as f64, sh as f64, padding)
    }

    /// Maps normalized video UV `p_vid` in `[0, 1]^2` to normalized canvas scene UV `p_scene`.
    #[inline]
    pub fn video_to_scene(&self, vid_x: f64, vid_y: f64) -> (f64, f64) {
        (
            self.win_min_x + vid_x * self.win_size_x,
            self.win_min_y + vid_y * self.win_size_y,
        )
    }

    /// Inverse maps normalized canvas scene UV `p_scene` back to normalized video UV `p_vid`.
    #[inline]
    pub fn scene_to_video(&self, scene_x: f64, scene_y: f64) -> (f64, f64) {
        (
            (scene_x - self.win_min_x) / self.win_size_x.max(1e-6),
            (scene_y - self.win_min_y) / self.win_size_y.max(1e-6),
        )
    }

    /// Maps a video-space camera target `(cam_vid_x, cam_vid_y)` to its exact clamped
    /// scene-space camera pivot in `[0.5 / zoom, 1.0 - 0.5 / zoom]^2` so zooming NEVER
    /// exposes black void outside `[0, 1]^2` while preserving full corner reach.
    #[inline]
    pub fn camera_pivot_scene(&self, cam_vid_x: f64, cam_vid_y: f64, zoom: f64) -> (f64, f64) {
        let z = zoom.max(1.0);
        let half = (0.5 / z).clamp(0.0, 0.5);
        let (sx, sy) = self.video_to_scene(cam_vid_x.clamp(0.0, 1.0), cam_vid_y.clamp(0.0, 1.0));
        (sx.clamp(half, 1.0 - half), sy.clamp(half, 1.0 - half))
    }

    /// Returns the exact reachable video-space camera coordinates matching `camera_pivot_scene`.
    /// Passing this to the spring solver guarantees zero dead-velocity fighting against shader bounds.
    #[inline]
    pub fn clamp_video_camera(&self, cam_vid_x: f64, cam_vid_y: f64, zoom: f64) -> (f64, f64) {
        let (px, py) = self.camera_pivot_scene(cam_vid_x, cam_vid_y, zoom);
        let (vx, vy) = self.scene_to_video(px, py);
        (vx.clamp(0.0, 1.0), vy.clamp(0.0, 1.0))
    }

    /// Forward transform: normalized video UV -> normalized output screen UV `[0, 1]^2`.
    /// Identical to cursor/ripple projection in `composite.wgsl` and `composite.frag.glsl`.
    #[inline]
    pub fn video_to_screen(
        &self,
        vid_x: f64,
        vid_y: f64,
        cam_vid_x: f64,
        cam_vid_y: f64,
        zoom: f64,
    ) -> (f64, f64) {
        let z = zoom.max(1.0);
        let (piv_x, piv_y) = self.camera_pivot_scene(cam_vid_x, cam_vid_y, z);
        let (sx, sy) = self.video_to_scene(vid_x, vid_y);
        ((sx - piv_x) * z + 0.5, (sy - piv_y) * z + 0.5)
    }

    /// Inverse transform: normalized output screen UV -> normalized video UV.
    /// Exact inverse of `video_to_screen` (used for click/drag-to-aim and shader video sampling).
    #[inline]
    pub fn screen_to_video(
        &self,
        screen_x: f64,
        screen_y: f64,
        cam_vid_x: f64,
        cam_vid_y: f64,
        zoom: f64,
    ) -> (f64, f64) {
        let z = zoom.max(1.0);
        let (piv_x, piv_y) = self.camera_pivot_scene(cam_vid_x, cam_vid_y, z);
        let scene_x = (screen_x - 0.5) / z + piv_x;
        let scene_y = (screen_y - 0.5) / z + piv_y;
        self.scene_to_video(scene_x, scene_y)
    }
}

/// Clamps camera center `(x, y)` so the zoomed viewport `[1/zoom, 1/zoom]`
/// stays strictly inside normalized source bounds `[0.0, 1.0]^2` (zero-padding special case).
pub fn clamp_camera_center(x: f64, y: f64, zoom: f64) -> (f64, f64) {
    let z = zoom.max(1.0);
    let half = (0.5 / z).clamp(0.0, 0.5);
    (x.clamp(half, 1.0 - half), y.clamp(half, 1.0 - half))
}

/// Aspect-ratio-aware viewport clamp (retained for compatibility; prefer `WindowRect::clamp_video_camera`).
pub fn clamp_camera_center_for_aspect(
    x: f64,
    y: f64,
    zoom: f64,
    source_aspect: f64,
    target_aspect: f64,
) -> (f64, f64) {
    let z = zoom.max(1.0);
    let src_a = source_aspect.max(1e-3);
    let dst_a = target_aspect.max(1e-3);

    let (vis_w, vis_h) = if dst_a < src_a {
        ((dst_a / src_a) / z, 1.0 / z)
    } else {
        (1.0 / z, (src_a / dst_a) / z)
    };

    let half_w = (vis_w * 0.5).clamp(0.0, 0.5);
    let half_h = (vis_h * 0.5).clamp(0.0, 0.5);
    (x.clamp(half_w, 1.0 - half_w), y.clamp(half_h, 1.0 - half_h))
}
