use crate::motion::auto_zoom::apply_deadzone_in_rect;
use crate::motion::one_euro::OneEuroFilter2D;
use crate::motion::spline::{condition_idle_gaps, CatmullRomSpline2D};
use crate::motion::spring::{CameraSpring, Spring1D, WindowRect};
use crate::project::schema::{
    ActiveKeystroke, ActiveRipple, ClickKind, CursorKind, FrameState, KeystrokeEvent, MouseButton,
    ProjectSettings, RecordingEvents, SpringConfig, ZoomSegment, ZoomTriggerReason,
};

/// Internal fixed-rate spring simulation grid (240Hz => 4.16ms step).
/// Pre-solving once enables O(1) deterministic random-access scrubbing in `evaluate_frame(t_sec)`.
const SIM_HZ: f64 = 240.0;
const SIM_DT: f64 = 1.0 / SIM_HZ;

/// Click ripple animation lifetime in seconds.
pub const RIPPLE_DURATION_SEC: f64 = 0.50;
/// Keystroke HUD visibility window (smooth enter, crisp hold, smooth fade).
pub const KEYSTROKE_HUD_DURATION_SEC: f64 = 1.25;
const KEYSTROKE_ENTER_SEC: f64 = 0.14;
const KEYSTROKE_EXIT_START_SEC: f64 = 0.95;

/// Cursor squish hold pulse when a `ClickKind::Down` has no matching `Up` within range.
const DEFAULT_SQUISH_PULSE_SEC: f64 = 0.095;
const SQUISH_TARGET_SCALE: f64 = 0.84;
/// Idle fade transition durations.
const IDLE_FADE_OUT_SEC: f64 = 0.25;
const IDLE_FADE_IN_SEC: f64 = 0.12;
const IDLE_MOVE_EPSILON: f64 = 0.0025;
const MAX_CONCURRENT_RIPPLES: usize = 4;

#[derive(Debug, Clone, Copy)]
struct SquishWindow {
    start_sec: f64,
    end_sec: f64,
}

#[derive(Debug, Clone, Copy)]
struct RippleTrigger {
    t_sec: f64,
    x: f64,
    y: f64,
    button: MouseButton,
}

#[derive(Debug, Clone, Copy)]
struct SimTick {
    camera: CameraSpring,
    /// Reachable clamped spring target in video UV.
    target_x: f64,
    target_y: f64,
    target_zoom: f64,
    /// Desired unclamped focus point in video UV (for diagnostic overlay).
    desired_target_x: f64,
    desired_target_y: f64,
    /// Index into `segments` for active zoom metadata, if any.
    active_seg_index: Option<usize>,
    squish: Spring1D,
    squish_target: f64,
    tilt: Spring1D,
    tilt_target: f64,
    cursor_opacity: f64,
}

/// Deterministic post-recording motion evaluator.
/// Evaluates the full smoothness pipeline (Look-Ahead Auto-Zoom + Smart Deadzone +
/// Scene-Space Spring Physics Camera + 1-Euro/Catmull-Rom Vector Cursor + Tilt +
/// Click Squish + Click Ripples + Auto-Hide Idle + Keystroke HUD) at any timestamp `t_sec`.
#[derive(Debug, Clone)]
pub struct MotionEvaluator {
    duration_sec: f64,
    win_rect: WindowRect,
    cursor_visible: bool,
    click_ripple_enabled: bool,
    show_keystroke_hud: bool,
    cursor_spline: CatmullRomSpline2D,
    raw_cursor_samples: Vec<(f64, f64, f64)>,
    cursor_kinds: Vec<(f64, CursorKind)>,
    ripples: Vec<RippleTrigger>,
    shortcuts: Vec<KeystrokeEvent>,
    segment_meta: Vec<(String, ZoomTriggerReason)>,
    ticks: Vec<SimTick>,
}

impl MotionEvaluator {
    pub fn new(events: &RecordingEvents, project: &ProjectSettings) -> Self {
        let win_rect = WindowRect::from_aspect(
            project.aspect_ratio,
            events.source_width,
            events.source_height,
            project.frame.padding as f64,
        );

        let inferred_duration = events
            .cursor_samples
            .last()
            .map(|s| s.t_sec)
            .unwrap_or(0.0)
            .max(events.click_events.last().map(|c| c.t_sec).unwrap_or(0.0))
            .max(
                project
                    .zoom_segments
                    .iter()
                    .map(|z| z.end_sec)
                    .fold(0.0_f64, f64::max),
            );
        let duration_sec = events.duration_sec.max(inferred_duration);

        // 1. Build smoothed vector cursor trajectory: idle-gap conditioning -> 1-Euro -> Catmull-Rom
        let conditioned = condition_idle_gaps(&events.cursor_samples, duration_sec);
        let mut euro = OneEuroFilter2D::new(
            project.cursor.smooth_min_cutoff,
            project.cursor.smooth_beta,
            project.cursor.smooth_d_cutoff,
        );
        let filtered_samples = euro.filter_samples(&conditioned);
        let cursor_spline = CatmullRomSpline2D::from_samples(&filtered_samples);

        let mut raw_cursor_samples: Vec<(f64, f64, f64)> = events
            .cursor_samples
            .iter()
            .map(|s| (s.t_sec, s.x.clamp(0.0, 1.0), s.y.clamp(0.0, 1.0)))
            .collect();
        raw_cursor_samples.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut cursor_kinds: Vec<(f64, CursorKind)> = events
            .cursor_samples
            .iter()
            .map(|s| (s.t_sec, s.cursor_kind))
            .collect();
        cursor_kinds.sort_by(|a, b| a.0.total_cmp(&b.0));

        // 2. Collect click squish windows, ripple triggers, and shortcut chord events
        let squish_windows = build_squish_windows(events);
        let mut ripples: Vec<RippleTrigger> = events
            .click_events
            .iter()
            .filter(|c| matches!(c.kind, ClickKind::Down | ClickKind::DoubleClick))
            .map(|c| RippleTrigger {
                t_sec: c.t_sec,
                x: c.x.clamp(0.0, 1.0),
                y: c.y.clamp(0.0, 1.0),
                button: c.button,
            })
            .collect();
        ripples.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

        let mut shortcuts: Vec<KeystrokeEvent> = events
            .keystroke_events
            .iter()
            .filter(|k| k.is_shortcut && !k.keys.is_empty())
            .cloned()
            .collect();
        shortcuts.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

        // 3. Sort zoom segments chronologically
        let mut segments = project.zoom_segments.clone();
        segments.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        let segment_meta: Vec<(String, ZoomTriggerReason)> = segments
            .iter()
            .map(|s| (s.id.clone(), s.trigger_reason))
            .collect();

        // 4. Simulate camera, squish, tilt, and idle opacity on deterministic 240Hz grid
        let num_ticks = ((duration_sec * SIM_HZ).ceil() as usize).max(1) + 1;
        let mut ticks = Vec::with_capacity(num_ticks);

        let mut camera = CameraSpring::from_configs(
            project.motion.effective_pan_spring(),
            project.motion.effective_zoom_spring(),
        );
        let squish_config = SpringConfig::new(1100.0, 42.0, 1.0);
        let mut squish = Spring1D::new(1.0, squish_config);

        let tilt_config = SpringConfig::new(260.0, 26.0, 1.0);
        let mut tilt = Spring1D::new(0.0, tilt_config);

        let look_ahead_sec = (project.motion.look_ahead_ms / 1000.0).clamp(0.0, 0.5);
        let deadzone_radius = project.motion.deadzone_radius.clamp(0.0, 0.85);
        let auto_hide_sec = project.cursor.auto_hide_idle_sec;
        let tilt_strength = project.cursor.tilt_strength.clamp(0.0, 1.5) as f64;
        let click_squish_enabled = project.cursor.click_squish;
        let has_cursor_samples = !events.cursor_samples.is_empty();

        // Track active zoom focus state for smart deadzone + immediate click deadzone bypass
        let mut active_seg_id: Option<String> = None;
        let mut active_fp_idx: Option<usize> = None;
        let mut deadzone_focus = (0.5_f64, 0.5_f64);
        let mut click_lock_until = -1.0_f64;

        // Track idle state for auto-hide cursor
        let initial_cursor = cursor_spline.evaluate(0.0);
        let mut last_active_pos = (initial_cursor.x, initial_cursor.y);
        let mut last_active_t = 0.0_f64;
        let mut cursor_opacity = if project.cursor.visible { 1.0 } else { 0.0 };

        let mut click_activity_cursor = 0usize;

        for step_idx in 0..num_ticks {
            let t = step_idx as f64 * SIM_DT;
            let cursor_eval = cursor_spline.evaluate(t);

            // Detect cursor movement or real click arrival at tick `t`
            let moved = (cursor_eval.x - last_active_pos.0).hypot(cursor_eval.y - last_active_pos.1)
                > IDLE_MOVE_EPSILON;
            let mut clicked_point_now: Option<(f64, f64)> = None;
            while click_activity_cursor < ripples.len() && ripples[click_activity_cursor].t_sec <= t {
                let r = ripples[click_activity_cursor];
                if t - r.t_sec <= SIM_DT * 2.0 {
                    clicked_point_now = Some((r.x, r.y));
                }
                click_activity_cursor += 1;
            }
            if moved || clicked_point_now.is_some() {
                last_active_pos = (cursor_eval.x, cursor_eval.y);
                last_active_t = t;
            }

            if !project.cursor.visible {
                cursor_opacity = 0.0;
            } else if auto_hide_sec > 0.0 {
                let idle_elapsed = (t - last_active_t).max(0.0);
                if idle_elapsed > auto_hide_sec {
                    let fade_step = SIM_DT / IDLE_FADE_OUT_SEC;
                    cursor_opacity = (cursor_opacity - fade_step).max(0.0);
                } else {
                    let fade_step = SIM_DT / IDLE_FADE_IN_SEC;
                    cursor_opacity = (cursor_opacity + fade_step).min(1.0);
                }
            } else {
                cursor_opacity = 1.0;
            }

            // Compute camera target from active ZoomSegment (or unzoomed full-frame view)
            let (target_x, target_y, target_zoom, desired_x, desired_y, active_seg_index) =
                if let Some((seg_idx, seg)) = find_active_segment(&segments, t) {
                    let seg_changed = active_seg_id.as_deref() != Some(seg.id.as_str());
                    let fp = resolve_segment_focus(seg, t);
                    let eff_zoom = fp.zoom.unwrap_or(seg.zoom).max(1.0);

                    if seg_changed || active_fp_idx != fp.idx {
                        // Entering a zoom segment or transitioning to the next sequential focus point:
                        // bypass deadzone immediately and drive straight onto the exact anchor!
                        active_seg_id = Some(seg.id.clone());
                        active_fp_idx = fp.idx;
                        deadzone_focus = (fp.x, fp.y);
                        click_lock_until = fp.t_sec + look_ahead_sec + 0.30;
                    } else if seg.follow_cursor {
                        if let Some((click_x, click_y)) = clicked_point_now {
                            // DEADZONE BYPASS ON CLICK: off-center clicks inside an active zoom
                            // always pull the camera directly onto the clicked button!
                            deadzone_focus = (click_x, click_y);
                            click_lock_until = t + 0.30;
                        } else if has_cursor_samples
                            && fp.is_drag
                            && fp.drag_end_sec.map(|end_t| t <= end_t).unwrap_or(false)
                        {
                            // Continuous live cursor tracking throughout an active drag gesture
                            deadzone_focus = (
                                cursor_eval.x.clamp(0.0, 1.0),
                                cursor_eval.y.clamp(0.0, 1.0),
                            );
                        } else if has_cursor_samples && t > click_lock_until {
                            // Calm scene-space elliptical deadzone prevents micro-shake between clicks
                            deadzone_focus = apply_deadzone_in_rect(
                                deadzone_focus,
                                (cursor_eval.x.clamp(0.0, 1.0), cursor_eval.y.clamp(0.0, 1.0)),
                                eff_zoom,
                                deadzone_radius,
                                win_rect,
                            );
                        }
                    }

                    // Scene-space clamp converted back to reachable video UV — exact parity with shader!
                    let (cx, cy) =
                        win_rect.clamp_video_camera(deadzone_focus.0, deadzone_focus.1, eff_zoom);
                    (
                        cx,
                        cy,
                        eff_zoom,
                        deadzone_focus.0,
                        deadzone_focus.1,
                        Some(seg_idx),
                    )
                } else {
                    active_seg_id = None;
                    active_fp_idx = None;
                    click_lock_until = -1.0;
                    deadzone_focus = (0.5, 0.5);
                    (0.5, 0.5, 1.0, 0.5, 0.5, None)
                };

            // Compute squish target
            let squish_target = if click_squish_enabled && is_in_squish_window(&squish_windows, t) {
                SQUISH_TARGET_SCALE
            } else {
                1.0
            };

            // Compute velocity-proportional motion tilt target (max ~0.35 rad ≈ 20°)
            let tilt_target = if tilt_strength > 0.0 {
                (cursor_eval.vx * 0.45).tanh() * 0.35 * tilt_strength
            } else {
                0.0
            };

            // Record pre-step state at exact tick timestamp `t`
            ticks.push(SimTick {
                camera,
                target_x,
                target_y,
                target_zoom,
                desired_target_x: desired_x,
                desired_target_y: desired_y,
                active_seg_index,
                squish,
                squish_target,
                tilt,
                tilt_target,
                cursor_opacity,
            });

            // Advance springs to next tick `t + SIM_DT`
            camera.step(target_x, target_y, target_zoom, SIM_DT);
            squish.step(squish_target, SIM_DT);
            tilt.step(tilt_target, SIM_DT);
        }

        Self {
            duration_sec,
            win_rect,
            cursor_visible: project.cursor.visible,
            click_ripple_enabled: project.cursor.click_ripple,
            show_keystroke_hud: project.cursor.show_keystroke_hud,
            cursor_spline,
            raw_cursor_samples,
            cursor_kinds,
            ripples,
            shortcuts,
            segment_meta,
            ticks,
        }
    }

    pub fn duration_sec(&self) -> f64 {
        self.duration_sec
    }

    pub fn window_rect(&self) -> WindowRect {
        self.win_rect
    }

    /// Deterministically evaluates the complete `FrameState` at any timestamp `t_sec`.
    /// Safe for sequential export rendering and arbitrary random-access timeline scrubbing.
    pub fn evaluate_frame(&self, t_sec: f64) -> FrameState {
        let t = t_sec.clamp(0.0, self.duration_sec.max(0.0));
        let raw_idx = (t * SIM_HZ).floor() as usize;
        let idx = raw_idx.min(self.ticks.len().saturating_sub(1));
        let tick = &self.ticks[idx];
        let frac_dt = (t - idx as f64 * SIM_DT).clamp(0.0, SIM_DT);

        let cam = tick
            .camera
            .peek_step(tick.target_x, tick.target_y, tick.target_zoom, frac_dt);
        let (cam_x, cam_y) = self.win_rect.clamp_video_camera(cam.x, cam.y, cam.zoom);

        let (cursor_scale, _) = tick.squish.peek_step(tick.squish_target, frac_dt);
        let (cursor_tilt, _) = tick.tilt.peek_step(tick.tilt_target, frac_dt);

        // Smooth opacity interpolation between adjacent ticks
        let cursor_opacity = if idx + 1 < self.ticks.len() {
            let next_op = self.ticks[idx + 1].cursor_opacity;
            let alpha = frac_dt / SIM_DT;
            tick.cursor_opacity + (next_op - tick.cursor_opacity) * alpha
        } else {
            tick.cursor_opacity
        };

        let cursor_eval = self.cursor_spline.evaluate(t);
        let (raw_cursor_x, raw_cursor_y) = self.lookup_raw_cursor(t, cursor_eval.x, cursor_eval.y);
        let cursor_kind = self.lookup_cursor_kind(t);

        let active_ripples = if self.click_ripple_enabled {
            self.collect_active_ripples(t)
        } else {
            Vec::new()
        };

        let (ripple_progress, ripple_x, ripple_y) = active_ripples
            .last()
            .map(|r| (r.progress, r.x, r.y))
            .unwrap_or((0.0, cursor_eval.x, cursor_eval.y));

        let (active_zoom_id, trigger_reason) = tick
            .active_seg_index
            .and_then(|i| self.segment_meta.get(i))
            .map(|(id, reason)| (Some(id.clone()), Some(*reason)))
            .unwrap_or((None, None));

        let active_keystroke = if self.show_keystroke_hud {
            self.evaluate_active_keystroke(t)
        } else {
            None
        };

        FrameState {
            t_sec: t,
            camera_x: cam_x,
            camera_y: cam_y,
            camera_zoom: cam.zoom,
            camera_vx: cam.vx,
            camera_vy: cam.vy,
            camera_vzoom: cam.vzoom,
            cursor_x: cursor_eval.x.clamp(0.0, 1.0),
            cursor_y: cursor_eval.y.clamp(0.0, 1.0),
            cursor_vx: cursor_eval.vx,
            cursor_vy: cursor_eval.vy,
            cursor_scale: cursor_scale.clamp(0.5, 1.5),
            cursor_tilt,
            cursor_opacity: if self.cursor_visible {
                cursor_opacity.clamp(0.0, 1.0)
            } else {
                0.0
            },
            cursor_kind,
            ripple_progress,
            ripple_x,
            ripple_y,
            active_ripples,
            raw_cursor_x,
            raw_cursor_y,
            camera_target_x: tick.desired_target_x.clamp(0.0, 1.0),
            camera_target_y: tick.desired_target_y.clamp(0.0, 1.0),
            active_zoom_id,
            trigger_reason,
            active_keystroke,
        }
    }

    /// Evaluates a uniformly spaced sequence of frames for preview caching or export.
    pub fn evaluate_range(&self, start_sec: f64, end_sec: f64, fps: f64) -> Vec<FrameState> {
        let rate = fps.max(1.0);
        let start = start_sec.clamp(0.0, self.duration_sec.max(0.0));
        let end = end_sec.clamp(start, self.duration_sec.max(start));
        let span = (end - start).max(0.0);
        let frame_count = ((span * rate).floor() as usize) + 1;
        let mut out = Vec::with_capacity(frame_count);
        for i in 0..frame_count {
            let t = (start + i as f64 / rate).min(end);
            out.push(self.evaluate_frame(t));
        }
        out
    }

    fn lookup_raw_cursor(&self, t_sec: f64, fallback_x: f64, fallback_y: f64) -> (f64, f64) {
        if self.raw_cursor_samples.is_empty() {
            return (fallback_x.clamp(0.0, 1.0), fallback_y.clamp(0.0, 1.0));
        }
        let idx = self.raw_cursor_samples.partition_point(|(t, _, _)| *t <= t_sec);
        if idx == 0 {
            let s = self.raw_cursor_samples[0];
            return (s.1, s.2);
        }
        if idx >= self.raw_cursor_samples.len() {
            let s = *self.raw_cursor_samples.last().unwrap();
            return (s.1, s.2);
        }
        let a = self.raw_cursor_samples[idx - 1];
        let b = self.raw_cursor_samples[idx];
        let dt = b.0 - a.0;
        if dt <= 1e-6 || dt > 0.25 {
            (a.1, a.2)
        } else {
            let alpha = ((t_sec - a.0) / dt).clamp(0.0, 1.0);
            (a.1 + (b.1 - a.1) * alpha, a.2 + (b.2 - a.2) * alpha)
        }
    }

    fn lookup_cursor_kind(&self, t_sec: f64) -> CursorKind {
        if self.cursor_kinds.is_empty() {
            return CursorKind::Arrow;
        }
        let idx = self.cursor_kinds.partition_point(|(t, _)| *t <= t_sec);
        if idx == 0 {
            self.cursor_kinds[0].1
        } else {
            self.cursor_kinds[idx - 1].1
        }
    }

    fn collect_active_ripples(&self, t_sec: f64) -> Vec<ActiveRipple> {
        if self.ripples.is_empty() {
            return Vec::new();
        }
        let end_idx = self.ripples.partition_point(|r| r.t_sec <= t_sec);
        let mut found = Vec::new();
        for r in self.ripples[..end_idx].iter().rev() {
            let elapsed = t_sec - r.t_sec;
            if elapsed > RIPPLE_DURATION_SEC {
                break;
            }
            let progress = (elapsed / RIPPLE_DURATION_SEC).clamp(0.0, 1.0);
            if progress > 0.0 || elapsed >= 0.0 {
                found.push(ActiveRipple {
                    x: r.x,
                    y: r.y,
                    progress: progress.max(1e-4),
                    button: r.button,
                });
                if found.len() >= MAX_CONCURRENT_RIPPLES {
                    break;
                }
            }
        }
        found.reverse();
        found
    }

    fn evaluate_active_keystroke(&self, t_sec: f64) -> Option<ActiveKeystroke> {
        if self.shortcuts.is_empty() {
            return None;
        }
        let idx = self.shortcuts.partition_point(|k| k.t_sec <= t_sec);
        if idx == 0 {
            return None;
        }
        let ks = &self.shortcuts[idx - 1];
        let elapsed = t_sec - ks.t_sec;
        if !(0.0..=KEYSTROKE_HUD_DURATION_SEC).contains(&elapsed) {
            return None;
        }

        let (opacity, scale) = if elapsed < KEYSTROKE_ENTER_SEC {
            let u = (elapsed / KEYSTROKE_ENTER_SEC).clamp(0.0, 1.0);
            // Smooth spring-like ease-out with subtle crisp settle
            let ease_op = 1.0 - (1.0 - u).powi(3);
            let c1 = 1.4;
            let c3 = c1 + 1.0;
            let ease_sc = 1.0 + c3 * (u - 1.0).powi(3) + c1 * (u - 1.0).powi(2);
            (ease_op, 0.90 + 0.10 * ease_sc)
        } else if elapsed <= KEYSTROKE_EXIT_START_SEC {
            (1.0, 1.0)
        } else {
            let u = ((elapsed - KEYSTROKE_EXIT_START_SEC)
                / (KEYSTROKE_HUD_DURATION_SEC - KEYSTROKE_EXIT_START_SEC))
                .clamp(0.0, 1.0);
            let ease = u * u * (3.0 - 2.0 * u);
            (1.0 - ease, 1.0 - 0.04 * ease)
        };

        if opacity <= 0.005 {
            return None;
        }

        Some(ActiveKeystroke {
            keys: ks.keys.clone(),
            opacity: opacity.clamp(0.0, 1.0),
            scale: scale.clamp(0.85, 1.06),
            progress: (elapsed / KEYSTROKE_HUD_DURATION_SEC).clamp(0.0, 1.0),
        })
    }
}

struct ResolvedFocus {
    idx: Option<usize>,
    t_sec: f64,
    x: f64,
    y: f64,
    zoom: Option<f64>,
    is_drag: bool,
    drag_end_sec: Option<f64>,
}

fn find_active_segment<'a>(
    segments: &'a [ZoomSegment],
    t_sec: f64,
) -> Option<(usize, &'a ZoomSegment)> {
    segments
        .iter()
        .enumerate()
        .find(|(_, seg)| t_sec >= seg.start_sec && t_sec <= seg.end_sec)
}

fn resolve_segment_focus(seg: &ZoomSegment, t_sec: f64) -> ResolvedFocus {
    if seg.focus_points.is_empty() {
        return ResolvedFocus {
            idx: None,
            t_sec: seg.start_sec,
            x: seg.target_x.clamp(0.0, 1.0),
            y: seg.target_y.clamp(0.0, 1.0),
            zoom: None,
            is_drag: false,
            drag_end_sec: None,
        };
    }
    let idx = seg.focus_points.partition_point(|fp| fp.t_sec <= t_sec);
    let chosen = idx.saturating_sub(1);
    let fp = &seg.focus_points[chosen];
    ResolvedFocus {
        idx: Some(chosen),
        t_sec: fp.t_sec,
        x: fp.x.clamp(0.0, 1.0),
        y: fp.y.clamp(0.0, 1.0),
        zoom: fp.zoom,
        is_drag: fp.is_drag,
        drag_end_sec: fp.drag_end_sec,
    }
}

fn build_squish_windows(events: &RecordingEvents) -> Vec<SquishWindow> {
    let mut sorted = events.click_events.clone();
    sorted.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

    let mut windows = Vec::new();
    for (i, click) in sorted.iter().enumerate() {
        if !matches!(click.kind, ClickKind::Down | ClickKind::DoubleClick) {
            continue;
        }
        // Pair with the next matching Up event if within a reasonable click duration
        let matched_up = sorted[i + 1..]
            .iter()
            .find(|next| {
                next.kind == ClickKind::Up
                    && next.button == click.button
                    && next.t_sec >= click.t_sec
                    && next.t_sec - click.t_sec <= 0.40
            })
            .map(|up| up.t_sec);

        let end_sec = match matched_up {
            Some(up_t) => up_t.max(click.t_sec + 0.065),
            None => click.t_sec + DEFAULT_SQUISH_PULSE_SEC,
        };
        windows.push(SquishWindow {
            start_sec: click.t_sec,
            end_sec,
        });
    }
    windows
}

fn is_in_squish_window(windows: &[SquishWindow], t_sec: f64) -> bool {
    windows
        .iter()
        .any(|w| t_sec >= w.start_sec && t_sec <= w.end_sec)
}
