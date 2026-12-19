use std::f64::consts::PI;

use crate::project::schema::CursorSample;

#[derive(Debug, Clone, Copy)]
struct LowPassFilter {
    initialized: bool,
    y_prev: f64,
}

impl LowPassFilter {
    fn new() -> Self {
        Self {
            initialized: false,
            y_prev: 0.0,
        }
    }

    fn reset(&mut self) {
        self.initialized = false;
        self.y_prev = 0.0;
    }

    fn filter(&mut self, value: f64, alpha: f64) -> f64 {
        if !self.initialized {
            self.initialized = true;
            self.y_prev = value;
            return value;
        }
        let a = alpha.clamp(0.0, 1.0);
        let y = a * value + (1.0 - a) * self.y_prev;
        self.y_prev = y;
        y
    }

    fn last(&self) -> f64 {
        self.y_prev
    }
}

#[inline]
fn smoothing_factor(cutoff_hz: f64, dt: f64) -> f64 {
    let r = 2.0 * PI * cutoff_hz.max(1e-4) * dt.max(1e-6);
    r / (r + 1.0)
}

/// 1-Euro adaptive low-pass filter (Casiez et al., CHI 2012).
/// Suppresses high-frequency micro-jitter when stationary/slow while increasing
/// cutoff frequency dynamically during rapid movements to eliminate floaty lag.
#[derive(Debug, Clone, Copy)]
pub struct OneEuroFilter1D {
    pub min_cutoff: f64,
    pub beta: f64,
    pub d_cutoff: f64,
    x_filter: LowPassFilter,
    dx_filter: LowPassFilter,
    last_t: Option<f64>,
}

impl OneEuroFilter1D {
    pub fn new(min_cutoff: f64, beta: f64, d_cutoff: f64) -> Self {
        Self {
            min_cutoff: min_cutoff.max(0.05),
            beta: beta.max(0.0),
            d_cutoff: d_cutoff.max(0.05),
            x_filter: LowPassFilter::new(),
            dx_filter: LowPassFilter::new(),
            last_t: None,
        }
    }

    pub fn reset(&mut self) {
        self.x_filter.reset();
        self.dx_filter.reset();
        self.last_t = None;
    }

    pub fn filter(&mut self, t_sec: f64, value: f64) -> f64 {
        let Some(prev_t) = self.last_t else {
            self.last_t = Some(t_sec);
            self.dx_filter.filter(0.0, 1.0);
            return self.x_filter.filter(value, 1.0);
        };

        let dt = t_sec - prev_t;
        if dt <= 1e-6 {
            return self.x_filter.last();
        }
        self.last_t = Some(t_sec);

        let dx = (value - self.x_filter.last()) / dt;
        let alpha_d = smoothing_factor(self.d_cutoff, dt);
        let edx = self.dx_filter.filter(dx, alpha_d);

        let cutoff = self.min_cutoff + self.beta * edx.abs();
        let alpha = smoothing_factor(cutoff, dt);
        self.x_filter.filter(value, alpha)
    }
}

/// Isotropic 2D 1-Euro Filter coupling both axes via Euclidean speed magnitude
/// so diagonal mouse trajectories never curve or distort.
#[derive(Debug, Clone, Copy)]
pub struct OneEuroFilter2D {
    pub min_cutoff: f64,
    pub beta: f64,
    pub d_cutoff: f64,
    x_filter: LowPassFilter,
    y_filter: LowPassFilter,
    dx_filter: LowPassFilter,
    dy_filter: LowPassFilter,
    last_t: Option<f64>,
}

impl OneEuroFilter2D {
    pub fn new(min_cutoff: f64, beta: f64, d_cutoff: f64) -> Self {
        Self {
            min_cutoff: min_cutoff.max(0.05),
            beta: beta.max(0.0),
            d_cutoff: d_cutoff.max(0.05),
            x_filter: LowPassFilter::new(),
            y_filter: LowPassFilter::new(),
            dx_filter: LowPassFilter::new(),
            dy_filter: LowPassFilter::new(),
            last_t: None,
        }
    }

    pub fn reset(&mut self) {
        self.x_filter.reset();
        self.y_filter.reset();
        self.dx_filter.reset();
        self.dy_filter.reset();
        self.last_t = None;
    }

    pub fn filter(&mut self, t_sec: f64, x: f64, y: f64) -> (f64, f64) {
        let Some(prev_t) = self.last_t else {
            self.last_t = Some(t_sec);
            self.dx_filter.filter(0.0, 1.0);
            self.dy_filter.filter(0.0, 1.0);
            return (self.x_filter.filter(x, 1.0), self.y_filter.filter(y, 1.0));
        };

        let dt = t_sec - prev_t;
        if dt <= 1e-6 {
            return (self.x_filter.last(), self.y_filter.last());
        }
        self.last_t = Some(t_sec);

        let dx = (x - self.x_filter.last()) / dt;
        let dy = (y - self.y_filter.last()) / dt;
        let alpha_d = smoothing_factor(self.d_cutoff, dt);
        let edx = self.dx_filter.filter(dx, alpha_d);
        let edy = self.dy_filter.filter(dy, alpha_d);

        let speed = edx.hypot(edy);
        let cutoff = self.min_cutoff + self.beta * speed;
        let alpha = smoothing_factor(cutoff, dt);

        (
            self.x_filter.filter(x, alpha),
            self.y_filter.filter(y, alpha),
        )
    }

    /// Filters a chronological slice of cursor samples while preserving metadata.
    pub fn filter_samples(&mut self, samples: &[CursorSample]) -> Vec<CursorSample> {
        self.reset();
        let mut out = Vec::with_capacity(samples.len());
        for s in samples {
            let (fx, fy) = self.filter(s.t_sec, s.x, s.y);
            out.push(CursorSample {
                t_sec: s.t_sec,
                x: fx,
                y: fy,
                button_down: s.button_down,
                cursor_kind: s.cursor_kind,
            });
        }
        out
    }
}
