use crate::motion::spring::{clamp_camera_center, WindowRect};
use crate::project::schema::{
    ClickKind, CursorSample, MotionSettings, RecordingEvents, ZoomFocusPoint, ZoomSegment,
    ZoomTriggerReason,
};

/// Minimum out-to-in separation between distinct zoom segments; closer segments
/// merge smoothly so the camera never bounces out and immediately back in.
const SAFE_MIN_SEPARATION_SEC: f64 = 0.65;
const DRAG_MIN_DISTANCE: f64 = 0.045;
const DRAG_MIN_HOLD_SEC: f64 = 0.22;
const DWELL_MIN_DURATION_SEC: f64 = 0.70;
const DWELL_MAX_RADIUS: f64 = 0.016;
const DWELL_MIN_APPROACH_DIST: f64 = 0.07;

#[derive(Debug, Clone)]
struct ZoomTrigger {
    t_sec: f64,
    end_hint_sec: f64,
    x: f64,
    y: f64,
    zoom: f64,
    reason: ZoomTriggerReason,
    is_drag: bool,
    drag_end_sec: Option<f64>,
}

/// Analyzes the complete post-recording `events.json` timeline to synthesize
/// smooth, pixel-accurate `ZoomSegment`s across multiple user-intent signals:
/// - **Primary / Right / Middle clicks** (`default_zoom`) with look-ahead anticipation
/// - **Double-clicks & rapid focus taps** (tighter emphasis zoom `min(default_zoom + 0.35, 2.8)`)
/// - **Drag / selection gestures** (gentler zoom `max(default_zoom * 0.78, 1.45)` + live cursor follow)
/// - **Privacy-safe typing bursts** (`is_text_input` timestamps sustaining or focusing on active inputs)
/// - **Deliberate scroll bursts** & optional **intentional hover dwells** (`1.55×`)
/// - **Sequential cluster panning** (NEVER averages two clicks into an empty midpoint!)
/// - **Safe minimum separation (`0.65s`)** and **edge-of-clip clamping** so early/late clicks are never dropped.
pub fn plan_auto_zoom(events: &RecordingEvents, settings: &MotionSettings) -> Vec<ZoomSegment> {
    let base_zoom = settings.default_zoom.clamp(1.1, 4.0);
    let double_click_zoom = (base_zoom + 0.35).min(2.8).max(base_zoom);
    let drag_zoom = (base_zoom * 0.78).clamp(1.45, 1.85).min(base_zoom);
    let typing_zoom = (base_zoom + 0.15).min(2.5).max(base_zoom);
    let scroll_zoom = (base_zoom * 0.78).clamp(1.45, 1.75).min(base_zoom);
    let dwell_zoom = 1.55_f64.min(base_zoom).max(1.2);

    let mut triggers: Vec<ZoomTrigger> = Vec::new();

    // 1. Pair ClickKind::Down / DoubleClick with matching Up events to classify clicks vs drags
    let mut sorted_clicks = events.click_events.clone();
    sorted_clicks.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

    for (i, click) in sorted_clicks.iter().enumerate() {
        if !matches!(click.kind, ClickKind::Down | ClickKind::DoubleClick) {
            continue;
        }
        let cx = click.x.clamp(0.0, 1.0);
        let cy = click.y.clamp(0.0, 1.0);

        let matched_up = sorted_clicks[i + 1..].iter().find(|next| {
            next.kind == ClickKind::Up
                && next.button == click.button
                && next.t_sec >= click.t_sec
                && next.t_sec - click.t_sec <= 6.0
        });

        let (is_drag, drag_end_sec, end_hint_sec) = if let Some(up) = matched_up {
            let hold_dur = up.t_sec - click.t_sec;
            let travel = up
                .drag_distance
                .max((up.x - click.x).hypot(up.y - click.y));
            if travel >= DRAG_MIN_DISTANCE && hold_dur >= 0.08
                || (hold_dur >= DRAG_MIN_HOLD_SEC && travel >= 0.035)
            {
                (true, Some(up.t_sec), up.t_sec)
            } else {
                (false, None, click.t_sec)
            }
        } else {
            (false, None, click.t_sec)
        };

        if is_drag {
            triggers.push(ZoomTrigger {
                t_sec: click.t_sec,
                end_hint_sec,
                x: cx,
                y: cy,
                zoom: drag_zoom,
                reason: ZoomTriggerReason::Drag,
                is_drag: true,
                drag_end_sec,
            });
        } else if click.kind == ClickKind::DoubleClick {
            triggers.push(ZoomTrigger {
                t_sec: click.t_sec,
                end_hint_sec: click.t_sec,
                x: cx,
                y: cy,
                zoom: double_click_zoom,
                reason: ZoomTriggerReason::DoubleClick,
                is_drag: false,
                drag_end_sec: None,
            });
        } else {
            triggers.push(ZoomTrigger {
                t_sec: click.t_sec,
                end_hint_sec: click.t_sec,
                x: cx,
                y: cy,
                zoom: base_zoom,
                reason: ZoomTriggerReason::Click,
                is_drag: false,
                drag_end_sec: None,
            });
        }
    }

    // 2. Typing bursts (`is_text_input == true`, timestamp-only privacy-safe pulses)
    let mut typing_times: Vec<f64> = events
        .keystroke_events
        .iter()
        .filter(|ks| ks.is_text_input)
        .map(|ks| ks.t_sec)
        .collect();
    typing_times.sort_by(|a, b| a.total_cmp(b));

    let mut typing_bursts: Vec<(f64, f64, usize)> = Vec::new();
    for t in typing_times {
        match typing_bursts.last_mut() {
            Some((_, end, count)) if t - *end <= 1.2 => {
                *end = t;
                *count += 1;
            }
            _ => typing_bursts.push((t, t, 1)),
        }
    }

    for (burst_start, burst_end, _count) in typing_bursts {
        // If typing immediately follows a click into an input/editor (<= 2.2s), sustain that click's zoom
        if let Some(prev) = triggers
            .iter_mut()
            .rev()
            .find(|tr| tr.t_sec <= burst_start && (burst_start - tr.end_hint_sec) <= 2.2)
        {
            prev.end_hint_sec = prev.end_hint_sec.max(burst_end);
            continue;
        }

        // Otherwise open a focused zoom anchored at the last click (within 4s) or current cursor position
        let anchor = sorted_clicks
            .iter()
            .rev()
            .find(|c| {
                matches!(c.kind, ClickKind::Down | ClickKind::DoubleClick)
                    && c.t_sec <= burst_start
                    && burst_start - c.t_sec <= 4.0
            })
            .map(|c| (c.x.clamp(0.0, 1.0), c.y.clamp(0.0, 1.0)))
            .or_else(|| sample_cursor_near(&events.cursor_samples, burst_start));

        if let Some((ax, ay)) = anchor {
            triggers.push(ZoomTrigger {
                t_sec: burst_start,
                end_hint_sec: burst_end,
                x: ax.clamp(0.0, 1.0),
                y: ay.clamp(0.0, 1.0),
                zoom: typing_zoom,
                reason: ZoomTriggerReason::Typing,
                is_drag: false,
                drag_end_sec: None,
            });
        }
    }

    // 3. Deliberate scroll bursts (when no click/drag/typing trigger is nearby)
    if !events.scroll_events.is_empty() {
        let mut scrolls = events.scroll_events.clone();
        scrolls.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

        let mut scroll_bursts: Vec<(f64, f64, f64, f64, usize, f64)> = Vec::new();
        for sc in &scrolls {
            let mag = sc.delta_x.abs() + sc.delta_y.abs();
            match scroll_bursts.last_mut() {
                Some((_, end, _, _, cnt, total_mag)) if sc.t_sec - *end <= 0.65 => {
                    *end = sc.t_sec;
                    *cnt += 1;
                    *total_mag += mag;
                }
                _ => scroll_bursts.push((
                    sc.t_sec,
                    sc.t_sec,
                    sc.x.clamp(0.0, 1.0),
                    sc.y.clamp(0.0, 1.0),
                    1,
                    mag,
                )),
            }
        }

        for (b_start, b_end, sx, sy, cnt, total_mag) in scroll_bursts {
            if cnt < 3 && total_mag < 2.5 {
                continue;
            }
            let near_existing = triggers
                .iter()
                .any(|tr| b_start <= tr.end_hint_sec + 1.2 && b_end >= tr.t_sec - 1.2);
            if !near_existing {
                triggers.push(ZoomTrigger {
                    t_sec: b_start,
                    end_hint_sec: b_end,
                    x: sx,
                    y: sy,
                    zoom: scroll_zoom,
                    reason: ZoomTriggerReason::Scroll,
                    is_drag: false,
                    drag_end_sec: None,
                });
            }
        }
    }

    // 4. Intentional Hover Dwell (optional, enriches explanation spans that lack clicks)
    if settings.dwell_zoom_enabled && events.cursor_samples.len() >= 2 {
        let dwells = detect_intentional_dwells(&events.cursor_samples, events.duration_sec);
        for (d_start, d_end, dx, dy) in dwells {
            let near_existing = triggers
                .iter()
                .any(|tr| d_start <= tr.end_hint_sec + 1.6 && d_end >= tr.t_sec - 1.6);
            if !near_existing {
                triggers.push(ZoomTrigger {
                    t_sec: d_start,
                    end_hint_sec: d_end,
                    x: dx,
                    y: dy,
                    zoom: dwell_zoom,
                    reason: ZoomTriggerReason::Dwell,
                    is_drag: false,
                    drag_end_sec: None,
                });
            }
        }
    }

    if triggers.is_empty() {
        return Vec::new();
    }

    triggers.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

    // Deduplicate rapid micro-clicks at essentially the same point (e.g., down + double-click pair),
    // upgrading rapid double-taps to DoubleClick emphasis zoom while never averaging distinct targets.
    let mut cleaned: Vec<ZoomTrigger> = Vec::with_capacity(triggers.len());
    for tr in triggers {
        if let Some(last) = cleaned.last_mut() {
            let dt = tr.t_sec - last.t_sec;
            let dist = (tr.x - last.x).hypot(tr.y - last.y);
            if dt <= 0.18 && dist <= 0.04 {
                last.zoom = last.zoom.max(tr.zoom);
                last.end_hint_sec = last.end_hint_sec.max(tr.end_hint_sec);
                if tr.is_drag {
                    last.is_drag = true;
                    last.drag_end_sec = tr.drag_end_sec;
                    last.reason = ZoomTriggerReason::Drag;
                } else if tr.reason == ZoomTriggerReason::DoubleClick {
                    last.reason = ZoomTriggerReason::DoubleClick;
                    last.zoom = last.zoom.max(double_click_zoom);
                }
                continue;
            }
            // Rapid repeated click at the same button within 0.55s -> focus emphasis
            if dt <= 0.55
                && dist <= 0.045
                && matches!(last.reason, ZoomTriggerReason::Click)
                && matches!(tr.reason, ZoomTriggerReason::Click)
            {
                last.zoom = last.zoom.max(double_click_zoom);
                last.reason = ZoomTriggerReason::DoubleClick;
                last.end_hint_sec = last.end_hint_sec.max(tr.end_hint_sec);
                continue;
            }
        }
        cleaned.push(tr);
    }

    let look_ahead_sec = (settings.look_ahead_ms / 1000.0).clamp(0.0, 0.5);
    let cluster_gap = settings.click_cluster_gap_sec.max(0.1);
    let hold_after = settings.click_hold_after_sec.max(0.2);
    let inferred_max = cleaned
        .iter()
        .map(|t| t.end_hint_sec + hold_after)
        .fold(0.0_f64, f64::max);
    let max_duration = if events.duration_sec > 0.0 {
        events.duration_sec
    } else {
        inferred_max
    };

    // Group triggers into continuous clusters (measuring gap from previous trigger's end_hint)
    let mut clusters: Vec<Vec<ZoomTrigger>> = Vec::new();
    let mut cluster_ends: Vec<f64> = Vec::new();
    for tr in cleaned {
        match (clusters.last_mut(), cluster_ends.last_mut()) {
            (Some(cluster), Some(c_end)) if tr.t_sec - *c_end <= cluster_gap => {
                *c_end = (*c_end).max(tr.end_hint_sec);
                cluster.push(tr);
            }
            _ => {
                cluster_ends.push(tr.end_hint_sec);
                clusters.push(vec![tr]);
            }
        }
    }

    // Build initial ZoomSegments with look-ahead anticipation & discrete sequential focus_points
    let mut segments: Vec<ZoomSegment> = Vec::with_capacity(clusters.len());
    for (idx, cluster) in clusters.into_iter().enumerate() {
        let first = &cluster[0];
        let last_end_hint = cluster
            .iter()
            .map(|c| c.end_hint_sec)
            .fold(first.end_hint_sec, f64::max);

        // Edge-of-clip safe clamping: never drop early/late clicks and never exceed [0, max_duration]
        let end_sec = (last_end_hint + hold_after).min(max_duration);
        let raw_start = (first.t_sec - look_ahead_sec).max(0.0);
        let start_sec = if end_sec - raw_start < 0.25 {
            (end_sec - 0.25).max(0.0)
        } else {
            raw_start
        };

        let seg_zoom = cluster
            .iter()
            .map(|c| c.zoom)
            .fold(first.zoom, f64::max)
            .clamp(1.1, 4.0);

        // Sequential timed focus_points: Click A -> Click B (NEVER averaged into an empty midpoint!)
        let mut focus_points: Vec<ZoomFocusPoint> = Vec::with_capacity(cluster.len());
        for c in &cluster {
            let fp_t = (c.t_sec - look_ahead_sec).max(start_sec).min(end_sec);
            if let Some(prev) = focus_points.last_mut() {
                if (fp_t - prev.t_sec).abs() < 1e-4 {
                    prev.x = c.x;
                    prev.y = c.y;
                    prev.zoom = Some(c.zoom);
                    prev.is_drag = prev.is_drag || c.is_drag;
                    if c.drag_end_sec.is_some() {
                        prev.drag_end_sec = c.drag_end_sec;
                    }
                    continue;
                }
            }
            focus_points.push(ZoomFocusPoint {
                t_sec: fp_t,
                x: c.x,
                y: c.y,
                zoom: Some(c.zoom),
                is_drag: c.is_drag,
                drag_end_sec: c.drag_end_sec,
            });
        }

        segments.push(ZoomSegment {
            id: format!("auto-zoom-{idx}"),
            start_sec,
            end_sec,
            target_x: first.x,
            target_y: first.y,
            zoom: seg_zoom,
            focus_points,
            follow_cursor: true,
            auto_generated: true,
            trigger_reason: first.reason,
            auto_target_x: Some(first.x),
            auto_target_y: Some(first.y),
        });
    }

    // Safe Minimum Separation: merge segments whose out-to-in gap is < 0.65s so the camera
    // never performs an awkward zoom-out-then-immediately-zoom-in bounce.
    let mut merged: Vec<ZoomSegment> = Vec::with_capacity(segments.len());
    for seg in segments {
        if let Some(prev) = merged.last_mut() {
            if seg.start_sec <= prev.end_sec + SAFE_MIN_SEPARATION_SEC {
                prev.end_sec = prev.end_sec.max(seg.end_sec);
                prev.zoom = prev.zoom.max(seg.zoom);
                prev.focus_points.extend(seg.focus_points);
                continue;
            }
        }
        merged.push(seg);
    }

    // Re-index deterministic IDs after merging
    for (idx, seg) in merged.iter_mut().enumerate() {
        seg.id = format!("auto-zoom-{idx}");
    }

    merged
}

/// Detects deliberate hover dwells: cursor travels `>= 0.07` to a destination and then
/// stays within `radius <= 0.016` for at least `0.70s`.
fn detect_intentional_dwells(
    samples: &[CursorSample],
    duration_sec: f64,
) -> Vec<(f64, f64, f64, f64)> {
    let mut sorted: Vec<&CursorSample> = samples.iter().collect();
    sorted.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));
    if sorted.len() < 2 {
        return Vec::new();
    }

    let mut dwells = Vec::new();
    let n = sorted.len();
    let mut i = 0usize;

    while i < n {
        let anchor = sorted[i];
        let mut j = i + 1;
        while j < n {
            let d = (sorted[j].x - anchor.x).hypot(sorted[j].y - anchor.y);
            if d > DWELL_MAX_RADIUS {
                break;
            }
            j += 1;
        }

        let dwell_end_t = if j < n {
            // Cursor stayed near anchor right up until it began moving toward `sorted[j]`
            sorted[j - 1].t_sec.max(anchor.t_sec)
        } else {
            duration_sec.max(sorted[n - 1].t_sec)
        };
        let dwell_dur = dwell_end_t - anchor.t_sec;

        if dwell_dur >= DWELL_MIN_DURATION_SEC {
            // Verify deliberate cursor approach during the 1.2s before the pause
            let approach_dist = sorted[..i]
                .iter()
                .rev()
                .take_while(|s| anchor.t_sec - s.t_sec <= 1.2)
                .map(|s| (anchor.x - s.x).hypot(anchor.y - s.y))
                .fold(0.0_f64, f64::max);

            if approach_dist >= DWELL_MIN_APPROACH_DIST {
                // Start the highlight slightly into the pause so intent is confirmed
                let start_t = anchor.t_sec + 0.15;
                let end_t = dwell_end_t.min(anchor.t_sec + 2.6).max(start_t + 0.4);
                dwells.push((
                    start_t,
                    end_t,
                    anchor.x.clamp(0.0, 1.0),
                    anchor.y.clamp(0.0, 1.0),
                ));
            }
        }

        i = j;
    }

    dwells
}

/// Applies an elliptical smart deadzone centered on `current_focus` inside the
/// zoomed viewport (`half_extent = 0.5 / zoom`) in video space (zero-padding special case).
pub fn apply_deadzone(
    current_focus: (f64, f64),
    cursor: (f64, f64),
    zoom: f64,
    deadzone_radius: f64,
) -> (f64, f64) {
    let z = zoom.max(1.0);
    let r = deadzone_radius.clamp(0.0, 0.85);
    let half_extent = 0.5 / z;

    if half_extent <= 1e-6 {
        return clamp_camera_center(cursor.0, cursor.1, z);
    }

    let dx = cursor.0 - current_focus.0;
    let dy = cursor.1 - current_focus.1;

    // Normalized offset in units of zoomed half-viewport
    let nx = dx / half_extent;
    let ny = dy / half_extent;
    let dist = nx.hypot(ny);

    if dist <= r || dist <= 1e-9 {
        return current_focus;
    }

    let excess_ratio = (dist - r) / dist;
    let shifted_x = current_focus.0 + dx * excess_ratio;
    let shifted_y = current_focus.1 + dy * excess_ratio;

    clamp_camera_center(shifted_x, shifted_y, z)
}

/// Scene-space elliptical smart deadzone matching `WindowRect` and the shader's exact
/// visible zoomed canvas `[1/zoom, 1/zoom]` with zero premature corner blocking.
pub fn apply_deadzone_in_rect(
    current_focus_vid: (f64, f64),
    cursor_vid: (f64, f64),
    zoom: f64,
    deadzone_radius: f64,
    win_rect: WindowRect,
) -> (f64, f64) {
    let z = zoom.max(1.0);
    let r = deadzone_radius.clamp(0.0, 0.85);
    let half_extent = 0.5 / z;

    if half_extent <= 1e-6 {
        return win_rect.clamp_video_camera(cursor_vid.0, cursor_vid.1, z);
    }

    let (fx, fy) = win_rect.video_to_scene(current_focus_vid.0, current_focus_vid.1);
    let (cx, cy) = win_rect.video_to_scene(cursor_vid.0, cursor_vid.1);
    let dx = cx - fx;
    let dy = cy - fy;

    let nx = dx / half_extent;
    let ny = dy / half_extent;
    let dist = nx.hypot(ny);

    if dist <= r || dist <= 1e-9 {
        return current_focus_vid;
    }

    let excess_ratio = (dist - r) / dist;
    let next_scene_x = fx + dx * excess_ratio;
    let next_scene_y = fy + dy * excess_ratio;
    let (vid_x, vid_y) = win_rect.scene_to_video(next_scene_x, next_scene_y);
    win_rect.clamp_video_camera(vid_x, vid_y, z)
}

fn sample_cursor_near(samples: &[CursorSample], t_sec: f64) -> Option<(f64, f64)> {
    if samples.is_empty() {
        return None;
    }
    let idx = samples.partition_point(|s| s.t_sec <= t_sec);
    if idx == 0 {
        return Some((samples[0].x, samples[0].y));
    }
    let s = &samples[idx - 1];
    Some((s.x, s.y))
}
