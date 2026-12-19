use std::time::Duration;

/// Deterministic Constant Frame Rate (CFR) frame pacer anchored to a single
/// monotonic recording origin `t0 = Instant::now()`.
///
/// Windows Graphics Capture is event-driven (VFR) and emits zero `FrameArrived`
/// callbacks when the screen is static. This pacer computes exact tick deadlines
/// (`frame_index / fps`) and tracks how many frames must be emitted at any
/// elapsed duration so `raw.mp4` duration and PTS match `events.json` bit-for-bit.
#[derive(Debug, Clone)]
pub struct CfrFramePacer {
    fps: u32,
    frames_emitted: u64,
    max_catchup_per_tick: u64,
}

impl CfrFramePacer {
    pub fn new(fps: u32) -> Self {
        Self {
            fps: fps.max(1),
            frames_emitted: 0,
            max_catchup_per_tick: 6,
        }
    }

    pub fn fps(&self) -> u32 {
        self.fps
    }

    pub fn frames_emitted(&self) -> u64 {
        self.frames_emitted
    }

    /// Exact wall-clock offset from `t0` for the given zero-based frame index.
    pub fn deadline_for_frame(&self, frame_index: u64) -> Duration {
        let nanos = (frame_index as u128 * 1_000_000_000u128) / (self.fps as u128);
        Duration::from_nanos(nanos as u64)
    }

    /// Exact wall-clock offset from `t0` for the next un-emitted frame.
    pub fn next_deadline(&self) -> Duration {
        self.deadline_for_frame(self.frames_emitted)
    }

    /// Given the current elapsed time since `t0`, returns how many frames are
    /// now due to be piped to FFmpeg (duplicating the latest WGC frame when the
    /// screen is static or catching up cleanly after brief scheduler jitter).
    pub fn frames_due_at(&self, elapsed: Duration) -> u64 {
        let elapsed_nanos = elapsed.as_nanos();
        // Frame k is due once elapsed >= k / fps  <=>  floor(elapsed * fps) + 1 total frames
        let target_total = ((elapsed_nanos * self.fps as u128) / 1_000_000_000u128) as u64 + 1;
        if target_total <= self.frames_emitted {
            0
        } else {
            (target_total - self.frames_emitted).min(self.max_catchup_per_tick)
        }
    }

    /// Records `count` emitted frames and returns the new total.
    pub fn mark_emitted(&mut self, count: u64) -> u64 {
        self.frames_emitted += count;
        self.frames_emitted
    }

    /// Final exact CFR duration in seconds corresponding to emitted frames.
    pub fn encoded_duration_sec(&self) -> f64 {
        self.frames_emitted as f64 / self.fps as f64
    }
}
