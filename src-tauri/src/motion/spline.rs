use crate::project::schema::CursorSample;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplinePoint {
    pub t_sec: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplineEval {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
}

/// Inserts stationary settling and hold knots across Windows input-hook idle gaps
/// (`dt > 0.12s` where the resuming event starts near the resting point, or trailing idle
/// at the end of a recording). This lets the 1-Euro filter ease cleanly onto the exact
/// stopping pixel within ~150ms and prevents spline drift across long pauses.
pub fn condition_idle_gaps(samples: &[CursorSample], duration_sec: f64) -> Vec<CursorSample> {
    if samples.is_empty() {
        return Vec::new();
    }

    const IDLE_GAP_THRESHOLD_SEC: f64 = 0.12;
    const RESUME_HOLD_LEAD_SEC: f64 = 0.016;
    const MAX_REST_RESUME_STEP: f64 = 0.08;
    const SETTLE_STEP_SEC: f64 = 1.0 / 60.0;
    const SETTLE_COUNT: usize = 12; // ~200ms of stationary 60Hz ticks for 1-Euro settling

    let mut out = Vec::with_capacity(samples.len() + 32);
    out.push(samples[0].clone());

    let push_settle_and_hold = |out: &mut Vec<CursorSample>, prev: &CursorSample, until_t: f64| {
        let mut last_pushed_t = prev.t_sec;
        for step in 1..=SETTLE_COUNT {
            let settle_t = prev.t_sec + step as f64 * SETTLE_STEP_SEC;
            if settle_t >= until_t - 1e-4 {
                break;
            }
            out.push(CursorSample {
                t_sec: settle_t,
                x: prev.x,
                y: prev.y,
                button_down: prev.button_down,
                cursor_kind: prev.cursor_kind,
            });
            last_pushed_t = settle_t;
        }
        if until_t > last_pushed_t + 1e-4 {
            out.push(CursorSample {
                t_sec: until_t,
                x: prev.x,
                y: prev.y,
                button_down: prev.button_down,
                cursor_kind: prev.cursor_kind,
            });
        }
    };

    for s in &samples[1..] {
        let prev = out.last().expect("non-empty").clone();
        if s.t_sec <= prev.t_sec + 1e-6 {
            continue;
        }
        let dt = s.t_sec - prev.t_sec;
        let dist = (s.x - prev.x).hypot(s.y - prev.y);
        if dt > IDLE_GAP_THRESHOLD_SEC && dist < MAX_REST_RESUME_STEP {
            let hold_t = (s.t_sec - RESUME_HOLD_LEAD_SEC).max(prev.t_sec + 1e-3);
            if hold_t > prev.t_sec + 1e-4 && hold_t < s.t_sec - 1e-4 {
                push_settle_and_hold(&mut out, &prev, hold_t);
            }
        }
        out.push(s.clone());
    }

    // Trailing pause at end of recording
    let last = out.last().expect("non-empty").clone();
    if duration_sec > last.t_sec + IDLE_GAP_THRESHOLD_SEC {
        push_settle_and_hold(&mut out, &last, duration_sec);
    }

    out
}

/// Centripetal (`alpha = 0.5`) Catmull-Rom 2D spline over timestamped points.
/// Centripetal parameterization mathematically avoids cusps and self-intersections
/// on unevenly spaced pointer samples while providing exact analytical derivatives.
#[derive(Debug, Clone)]
pub struct CatmullRomSpline2D {
    points: Vec<SplinePoint>,
}

impl CatmullRomSpline2D {
    pub fn from_points(mut points: Vec<SplinePoint>) -> Self {
        points.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));
        let mut deduped: Vec<SplinePoint> = Vec::with_capacity(points.len());
        for p in points {
            if let Some(last) = deduped.last_mut() {
                if (p.t_sec - last.t_sec).abs() <= 1e-6 {
                    *last = p;
                    continue;
                }
            }
            deduped.push(p);
        }
        Self { points: deduped }
    }

    pub fn from_samples(samples: &[CursorSample]) -> Self {
        let pts = samples
            .iter()
            .map(|s| SplinePoint {
                t_sec: s.t_sec,
                x: s.x,
                y: s.y,
            })
            .collect();
        Self::from_points(pts)
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn points(&self) -> &[SplinePoint] {
        &self.points
    }

    /// Evaluates interpolated position `(x, y)` and analytical velocity `(vx, vy)` at `t_sec`.
    pub fn evaluate(&self, t_sec: f64) -> SplineEval {
        let n = self.points.len();
        if n == 0 {
            return SplineEval {
                x: 0.5,
                y: 0.5,
                vx: 0.0,
                vy: 0.0,
            };
        }
        if n == 1 || t_sec <= self.points[0].t_sec {
            let p = self.points[0];
            return SplineEval {
                x: p.x,
                y: p.y,
                vx: 0.0,
                vy: 0.0,
            };
        }
        if t_sec >= self.points[n - 1].t_sec {
            let p = self.points[n - 1];
            return SplineEval {
                x: p.x,
                y: p.y,
                vx: 0.0,
                vy: 0.0,
            };
        }

        // Find index i such that points[i].t_sec <= t_sec < points[i + 1].t_sec
        let right = self.points.partition_point(|p| p.t_sec <= t_sec);
        let i = right.saturating_sub(1).min(n - 2);
        let p1 = self.points[i];
        let p2 = self.points[i + 1];

        let dt = (p2.t_sec - p1.t_sec).max(1e-6);
        let u = ((t_sec - p1.t_sec) / dt).clamp(0.0, 1.0);

        if n == 2 {
            return SplineEval {
                x: p1.x + (p2.x - p1.x) * u,
                y: p1.y + (p2.y - p1.y) * u,
                vx: (p2.x - p1.x) / dt,
                vy: (p2.y - p1.y) / dt,
            };
        }

        let p0 = if i > 0 {
            (self.points[i - 1].x, self.points[i - 1].y)
        } else {
            // Mirrored ghost control point at start
            (2.0 * p1.x - p2.x, 2.0 * p1.y - p2.y)
        };
        let p3 = if i + 2 < n {
            (self.points[i + 2].x, self.points[i + 2].y)
        } else {
            // Mirrored ghost control point at end
            (2.0 * p2.x - p1.x, 2.0 * p2.y - p1.y)
        };

        let (x, y, dxdtau, dydtau, tau_span) =
            eval_centripetal_segment(p0, (p1.x, p1.y), (p2.x, p2.y), p3, u);
        let dtau_dt = tau_span / dt;

        SplineEval {
            x,
            y,
            vx: dxdtau * dtau_dt,
            vy: dydtau * dtau_dt,
        }
    }
}

#[inline]
fn knot_step(a: (f64, f64), b: (f64, f64)) -> f64 {
    let dist = (b.0 - a.0).hypot(b.1 - a.1);
    // Centripetal alpha = 0.5 => dist^0.5, floored to avoid degenerate zero division
    dist.sqrt().max(1e-4)
}

/// Evaluates Barry-Goldman centripetal Catmull-Rom position and `dC/dtau` derivative.
fn eval_centripetal_segment(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    u: f64,
) -> (f64, f64, f64, f64, f64) {
    let k0 = 0.0;
    let k1 = k0 + knot_step(p0, p1);
    let k2 = k1 + knot_step(p1, p2);
    let k3 = k2 + knot_step(p2, p3);

    let tau_span = k2 - k1;
    let tau = k1 + u * tau_span;

    let lerp_pair = |a: (f64, f64), da: (f64, f64), b: (f64, f64), db: (f64, f64), ka: f64, kb: f64| {
        let inv = 1.0 / (kb - ka);
        let w1 = (kb - tau) * inv;
        let w2 = (tau - ka) * inv;
        let val = (w1 * a.0 + w2 * b.0, w1 * a.1 + w2 * b.1);
        let dval = (
            (-a.0 + b.0) * inv + w1 * da.0 + w2 * db.0,
            (-a.1 + b.1) * inv + w1 * da.1 + w2 * db.1,
        );
        (val, dval)
    };

    let zero = (0.0, 0.0);
    let (a1, da1) = lerp_pair(p0, zero, p1, zero, k0, k1);
    let (a2, da2) = lerp_pair(p1, zero, p2, zero, k1, k2);
    let (a3, da3) = lerp_pair(p2, zero, p3, zero, k2, k3);

    let (b1, db1) = lerp_pair(a1, da1, a2, da2, k0, k2);
    let (b2, db2) = lerp_pair(a2, da2, a3, da3, k1, k3);

    let (c, dc) = lerp_pair(b1, db1, b2, db2, k1, k2);
    (c.0, c.1, dc.0, dc.1, tau_span)
}
