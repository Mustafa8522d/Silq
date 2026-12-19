use crate::project::schema::{RecordingEvents, SpeedSegment, TrimRange};

const MOVE_ACTIVITY_EPS: f64 = 0.004;
const INTERIOR_BREATHING_BUFFER_SEC: f64 = 0.35;
const MIN_SPEED_SEGMENT_SEC: f64 = 0.80;

/// Detects long motionless dead-air spans (`> min_idle_sec`, default `2.5s`) where
/// there is no meaningful mouse movement, click, scroll, or keyboard activity,
/// returning non-destructive speed-up segments (e.g. `2.5×`).
pub fn detect_dead_air_segments(
    events: &RecordingEvents,
    min_idle_sec: f64,
    speed: f64,
) -> Vec<SpeedSegment> {
    let duration = events.duration_sec.max(0.0);
    let threshold = min_idle_sec.max(1.0);
    let clamped_speed = speed.clamp(1.25, 4.0);
    if duration < threshold + 0.5 {
        return Vec::new();
    }

    let activity = collect_activity_timestamps(events, duration);
    if activity.is_empty() {
        return Vec::new();
    }

    let mut segments = Vec::new();
    let mut prev_t = 0.0_f64;

    // Check leading idle gap, interior gaps, and trailing idle gap
    for (idx, &act_t) in activity.iter().enumerate() {
        let gap = act_t - prev_t;
        if gap > threshold {
            let start = if idx == 0 {
                0.0
            } else {
                prev_t + INTERIOR_BREATHING_BUFFER_SEC
            };
            let end = act_t - INTERIOR_BREATHING_BUFFER_SEC;
            if end - start >= MIN_SPEED_SEGMENT_SEC {
                segments.push(SpeedSegment {
                    id: format!("dead-air-{}", segments.len()),
                    start_sec: start,
                    end_sec: end,
                    speed: clamped_speed,
                    auto_generated: true,
                });
            }
        }
        prev_t = act_t;
    }

    let tail_gap = duration - prev_t;
    if tail_gap > threshold {
        let start = prev_t + INTERIOR_BREATHING_BUFFER_SEC;
        let end = duration;
        if end - start >= MIN_SPEED_SEGMENT_SEC {
            segments.push(SpeedSegment {
                id: format!("dead-air-{}", segments.len()),
                start_sec: start,
                end_sec: end,
                speed: clamped_speed,
                auto_generated: true,
            });
        }
    }

    segments
}

/// Suggests a non-destructive `TrimRange` that removes leading and trailing motionless dead air
/// while keeping crisp breathing buffers (`0.35s` lead-in, `0.55s` tail-out).
pub fn suggest_dead_air_trim(events: &RecordingEvents, min_edge_idle_sec: f64) -> Option<TrimRange> {
    let duration = events.duration_sec.max(0.0);
    if duration < 1.5 {
        return None;
    }
    let activity = collect_activity_timestamps(events, duration);
    let first = *activity.first()?;
    let last = *activity.last()?;
    let edge_thresh = min_edge_idle_sec.max(0.5);

    let in_sec = if first > edge_thresh {
        (first - 0.35).max(0.0)
    } else {
        0.0
    };
    let out_sec = if (duration - last) > edge_thresh {
        (last + 0.55).min(duration)
    } else {
        duration
    };

    if out_sec - in_sec < 0.5 {
        return None;
    }
    // Only suggest trimming if it meaningfully removes >= 0.4s of dead air
    if (in_sec + (duration - out_sec)) < 0.4 {
        return None;
    }
    Some(TrimRange { in_sec, out_sec })
}

fn collect_activity_timestamps(events: &RecordingEvents, duration: f64) -> Vec<f64> {
    let mut times: Vec<f64> = Vec::new();

    // Cursor motion events (ignore microscopic sensor noise <= 0.004)
    let mut sorted_cursor: Vec<(f64, f64, f64)> = events
        .cursor_samples
        .iter()
        .map(|s| (s.t_sec.clamp(0.0, duration), s.x, s.y))
        .collect();
    sorted_cursor.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut anchor: Option<(f64, f64)> = None;
    for (t, x, y) in sorted_cursor {
        match anchor {
            None => {
                anchor = Some((x, y));
            }
            Some((ax, ay)) => {
                if (x - ax).hypot(y - ay) > MOVE_ACTIVITY_EPS {
                    times.push(t);
                    anchor = Some((x, y));
                }
            }
        }
    }

    for c in &events.click_events {
        times.push(c.t_sec.clamp(0.0, duration));
    }
    for s in &events.scroll_events {
        times.push(s.t_sec.clamp(0.0, duration));
    }
    for k in &events.keystroke_events {
        times.push(k.t_sec.clamp(0.0, duration));
    }

    times.sort_by(|a, b| a.total_cmp(b));
    times.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    times
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeMapSpan {
    pub src_start: f64,
    pub src_end: f64,
    pub speed: f64,
    pub out_start: f64,
    pub out_end: f64,
}

/// Deterministic piecewise-linear time map converting between trimmed+sped-up output time
/// and original source recording time (`raw.mp4` / `events.json`).
#[derive(Debug, Clone)]
pub struct TimelineTimeMap {
    trim_start: f64,
    trim_end: f64,
    spans: Vec<TimeMapSpan>,
    output_duration: f64,
    has_speed_changes: bool,
}

impl TimelineTimeMap {
    pub fn new(trim_start: f64, trim_end: f64, speed_segments: &[SpeedSegment]) -> Self {
        let t_start = trim_start.max(0.0);
        let t_end = trim_end.max(t_start);

        // Clip and sort valid speed segments inside [t_start, t_end]
        let mut clipped: Vec<(f64, f64, f64)> = speed_segments
            .iter()
            .filter_map(|seg| {
                let s = seg.start_sec.max(t_start);
                let e = seg.end_sec.min(t_end);
                let spd = seg.speed.clamp(0.25, 8.0);
                if e > s + 1e-4 && (spd - 1.0).abs() > 1e-3 {
                    Some((s, e, spd))
                } else {
                    None
                }
            })
            .collect();
        clipped.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Merge any accidental overlaps cleanly
        let mut merged: Vec<(f64, f64, f64)> = Vec::with_capacity(clipped.len());
        for (s, e, spd) in clipped {
            if let Some(prev) = merged.last_mut() {
                if s <= prev.1 {
                    prev.1 = prev.1.max(e);
                    prev.2 = prev.2.max(spd);
                    continue;
                }
            }
            merged.push((s, e, spd));
        }

        let mut spans = Vec::new();
        let mut cursor = t_start;
        let mut out_cursor = 0.0_f64;

        for (s, e, spd) in merged {
            if s > cursor + 1e-5 {
                let dur = s - cursor;
                spans.push(TimeMapSpan {
                    src_start: cursor,
                    src_end: s,
                    speed: 1.0,
                    out_start: out_cursor,
                    out_end: out_cursor + dur,
                });
                out_cursor += dur;
            }
            let out_dur = (e - s) / spd;
            spans.push(TimeMapSpan {
                src_start: s,
                src_end: e,
                speed: spd,
                out_start: out_cursor,
                out_end: out_cursor + out_dur,
            });
            out_cursor += out_dur;
            cursor = e;
        }

        if t_end > cursor + 1e-5 || spans.is_empty() {
            let dur = (t_end - cursor).max(0.0);
            spans.push(TimeMapSpan {
                src_start: cursor,
                src_end: t_end,
                speed: 1.0,
                out_start: out_cursor,
                out_end: out_cursor + dur,
            });
            out_cursor += dur;
        }

        let has_speed_changes = spans.iter().any(|sp| (sp.speed - 1.0).abs() > 1e-3);

        Self {
            trim_start: t_start,
            trim_end: t_end,
            spans,
            output_duration: out_cursor,
            has_speed_changes,
        }
    }

    pub fn trim_start(&self) -> f64 {
        self.trim_start
    }

    pub fn trim_end(&self) -> f64 {
        self.trim_end
    }

    pub fn output_duration_sec(&self) -> f64 {
        self.output_duration
    }

    pub fn has_speed_changes(&self) -> bool {
        self.has_speed_changes
    }

    pub fn spans(&self) -> &[TimeMapSpan] {
        &self.spans
    }

    /// Maps an output timeline timestamp `out_t` (`0..=output_duration`) to
    /// `(source_time_sec, active_speed)`.
    pub fn output_to_source(&self, out_t: f64) -> (f64, f64) {
        let clamped = out_t.clamp(0.0, self.output_duration.max(0.0));
        for sp in &self.spans {
            if clamped <= sp.out_end + 1e-9 {
                let local_out = (clamped - sp.out_start).max(0.0);
                let src_t = (sp.src_start + local_out * sp.speed).min(sp.src_end);
                return (src_t, sp.speed);
            }
        }
        (self.trim_end, 1.0)
    }

    /// Maps an original source timestamp `src_t` to its exact output timestamp in
    /// `[0.0, output_duration]`, returning `None` if `src_t` lies outside `[trim_start, trim_end]`.
    pub fn source_to_output(&self, src_t: f64) -> Option<f64> {
        if src_t < self.trim_start - 1e-6 || src_t > self.trim_end + 1e-6 {
            return None;
        }
        let clamped = src_t.clamp(self.trim_start, self.trim_end);
        for sp in &self.spans {
            if clamped <= sp.src_end + 1e-9 {
                let local_src = (clamped - sp.src_start).max(0.0);
                return Some((sp.out_start + local_src / sp.speed).min(self.output_duration));
            }
        }
        Some(self.output_duration)
    }
}
