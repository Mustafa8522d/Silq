use std::f64::consts::PI;

use crate::motion::{
    apply_deadzone, detect_dead_air_segments, plan_auto_zoom, CameraSpring, CatmullRomSpline2D,
    MotionEvaluator, OneEuroFilter1D, OneEuroFilter2D, SplinePoint, Spring1D, TimelineTimeMap,
    WindowRect,
};
use crate::project::schema::{
    AspectRatio, ClickEvent, ClickKind, CursorKind, CursorSample, KeystrokeEvent, MotionPreset,
    MotionSettings, MouseButton, ProjectSettings, RecordingEvents, ZoomFocusPoint, ZoomSegment,
    ZoomTriggerReason,
};
use crate::project::storage::ProjectBundle;

#[test]
fn spring_presets_converge_with_expected_damping_characteristics() {
    let dt = 1.0 / 240.0;

    // Snappy: critically damped, converges quickly without overshoot
    let mut snappy = Spring1D::new(0.0, MotionPreset::Snappy.pan_spring());
    let mut snappy_max = 0.0_f64;
    for _ in 0..240 {
        let (pos, _) = snappy.step(1.0, dt);
        snappy_max = snappy_max.max(pos);
    }
    assert!(
        (snappy.position - 1.0).abs() < 1e-3,
        "Snappy should converge within 1.0s, got {}",
        snappy.position
    );
    assert!(
        snappy_max <= 1.005,
        "Snappy should have negligible overshoot, max={snappy_max}"
    );

    // Silky: smooth slightly-overdamped glide, strictly monotonic (no overshoot)
    let mut silky = Spring1D::new(0.0, MotionPreset::Silky.pan_spring());
    let mut silky_max = 0.0_f64;
    let mut silky_at_025 = 0.0_f64;
    let mut snappy_cmp = Spring1D::new(0.0, MotionPreset::Snappy.pan_spring());
    let mut snappy_at_025 = 0.0_f64;
    for i in 0..360 {
        let (p_silky, _) = silky.step(1.0, dt);
        let (p_snappy, _) = snappy_cmp.step(1.0, dt);
        silky_max = silky_max.max(p_silky);
        if i == 60 {
            // t = 0.25s
            silky_at_025 = p_silky;
            snappy_at_025 = p_snappy;
        }
    }
    assert!(
        (silky.position - 1.0).abs() < 1e-3,
        "Silky should converge within 1.5s, got {}",
        silky.position
    );
    assert!(
        silky_max <= 1.0 + 1e-9,
        "Silky must not overshoot, max={silky_max}"
    );
    assert!(
        snappy_at_025 > silky_at_025 + 0.05,
        "Snappy ({snappy_at_025}) should advance faster than Silky ({silky_at_025}) at 250ms"
    );

    // Bouncy: underdamped, exhibits controlled overshoot (> 1.02) and still settles cleanly
    let mut bouncy = Spring1D::new(0.0, MotionPreset::Bouncy.pan_spring());
    let mut bouncy_max = 0.0_f64;
    for _ in 0..480 {
        let (pos, _) = bouncy.step(1.0, dt);
        bouncy_max = bouncy_max.max(pos);
    }
    assert!(
        bouncy_max > 1.02 && bouncy_max < 1.12,
        "Bouncy should have controlled overshoot in (1.02, 1.12), got {bouncy_max}"
    );
    assert!(
        bouncy.is_settled(1.0, 1e-3, 1e-2),
        "Bouncy should settle within 2s, pos={}, vel={}",
        bouncy.position,
        bouncy.velocity
    );
}

#[test]
fn spring_analytical_step_is_timestep_invariant() {
    for preset in [MotionPreset::Snappy, MotionPreset::Silky, MotionPreset::Bouncy] {
        let cfg = preset.pan_spring();
        let mut single = Spring1D::with_velocity(0.2, 0.75, cfg);
        let mut subdivided = Spring1D::with_velocity(0.2, 0.75, cfg);

        single.step(0.85, 0.1);
        for _ in 0..20 {
            subdivided.step(0.85, 0.005);
        }

        assert!(
            (single.position - subdivided.position).abs() < 1e-10,
            "Analytical step mismatch for {preset:?}: {} vs {}",
            single.position,
            subdivided.position
        );
        assert!(
            (single.velocity - subdivided.velocity).abs() < 1e-10,
            "Analytical velocity mismatch for {preset:?}: {} vs {}",
            single.velocity,
            subdivided.velocity
        );
    }
}

#[test]
fn camera_spring_preserves_velocity_continuity_on_midflight_target_change() {
    let mut cam = CameraSpring::from_preset(MotionPreset::Silky);
    let dt = 1.0 / 240.0;

    // Accelerate strongly toward top-left & zoom in for 150ms
    for _ in 0..36 {
        cam.step(0.2, 0.2, 2.4, dt);
    }
    let before = cam.snapshot();
    assert!(before.vx < -0.3, "Expected strong leftward momentum, vx={}", before.vx);
    assert!(before.vy < -0.3, "Expected strong upward momentum, vy={}", before.vy);
    assert!(before.vzoom > 1.0, "Expected strong zoom-in velocity, vzoom={}", before.vzoom);

    // Abruptly reverse target mid-flight to bottom-right & lower zoom
    let tiny_dt = 1e-5;
    let right_after = cam.step(0.8, 0.8, 1.4, tiny_dt);

    // Position and velocity must remain continuous (no jump / kick on target switch)
    assert!(
        (right_after.x - before.x).abs() < 1e-3,
        "Position X jumped on target change"
    );
    assert!(
        (right_after.vx - before.vx).abs() < 1e-2,
        "Velocity VX snapped on target change: {} -> {}",
        before.vx,
        right_after.vx
    );
    assert!(
        (right_after.vy - before.vy).abs() < 1e-2,
        "Velocity VY snapped on target change: {} -> {}",
        before.vy,
        right_after.vy
    );
    assert!(
        (right_after.vzoom - before.vzoom).abs() < 1e-2,
        "Velocity VZOOM snapped on target change: {} -> {}",
        before.vzoom,
        right_after.vzoom
    );

    // Momentum carries the camera briefly in the original direction before curving smoothly
    let shortly_after = cam.step(0.8, 0.8, 1.4, 0.01);
    assert!(
        shortly_after.x < before.x,
        "Camera should preserve momentum briefly before reversing: {} -> {}",
        before.x,
        shortly_after.x
    );

    // Eventually converges smoothly to the new target
    for _ in 0..600 {
        cam.step(0.8, 0.8, 1.4, dt);
    }
    let settled = cam.snapshot();
    assert!((settled.x - 0.8).abs() < 1e-3);
    assert!((settled.y - 0.8).abs() < 1e-3);
    assert!((settled.zoom - 1.4).abs() < 1e-3);
}

#[test]
fn one_euro_filter_suppresses_stationary_jitter_while_tracking_fast_motion() {
    // 1. Stationary signal with high-frequency hand micro-jitter at 60Hz
    let mut filter = OneEuroFilter1D::new(1.5, 14.0, 1.0);
    let mut raw_sq_err = 0.0;
    let mut filtered_sq_err = 0.0;
    let n = 120;
    for i in 0..n {
        let t = i as f64 / 60.0;
        let jitter = 0.004 * (i as f64 * PI * 0.85).sin();
        let raw = 0.5 + jitter;
        let out = filter.filter(t, raw);
        if i >= 15 {
            raw_sq_err += (raw - 0.5).powi(2);
            filtered_sq_err += (out - 0.5).powi(2);
        }
    }
    let raw_rms = (raw_sq_err / (n - 15) as f64).sqrt();
    let filtered_rms = (filtered_sq_err / (n - 15) as f64).sqrt();
    assert!(
        filtered_rms < raw_rms * 0.30,
        "1-Euro must suppress >70% of stationary micro-jitter (raw_rms={raw_rms:.6}, filtered_rms={filtered_rms:.6})"
    );

    // 2. Rapid sweep: adaptive cutoff increases so lag stays dramatically lower than a fixed 1.5Hz LPF
    let mut fast_euro = OneEuroFilter1D::new(1.5, 14.0, 1.0);
    let mut fixed_lpf = OneEuroFilter1D::new(1.5, 0.0, 1.0);
    let mut euro_err_sum = 0.0;
    let mut fixed_err_sum = 0.0;
    for i in 0..=30 {
        let t = i as f64 / 60.0;
        // Fast sweep from 0.1 to 0.9 over 0.5s (1.6 screen-widths/sec)
        let target = 0.1 + 0.8 * (t / 0.5);
        let e = fast_euro.filter(t, target);
        let f = fixed_lpf.filter(t, target);
        if i >= 10 {
            euro_err_sum += (target - e).abs();
            fixed_err_sum += (target - f).abs();
        }
    }
    let euro_avg_lag = euro_err_sum / 21.0;
    let fixed_avg_lag = fixed_err_sum / 21.0;
    assert!(
        euro_avg_lag < fixed_avg_lag * 0.25 && euro_avg_lag < 0.04,
        "1-Euro should track fast sweeps with minimal lag (euro={euro_avg_lag:.4}, fixed_lpf={fixed_avg_lag:.4})"
    );

    // 3. Isotropic 2D diagonal symmetry
    let mut euro2d = OneEuroFilter2D::new(1.5, 14.0, 1.0);
    for i in 0..40 {
        let t = i as f64 / 60.0;
        let v = 0.1 + 0.02 * i as f64;
        let (fx, fy) = euro2d.filter(t, v, v);
        assert!(
            (fx - fy).abs() < 1e-12,
            "2D 1-Euro must preserve diagonal symmetry: fx={fx}, fy={fy}"
        );
    }
}

#[test]
fn catmull_rom_spline_interpolates_control_points_with_exact_analytical_velocity() {
    let pts = vec![
        SplinePoint { t_sec: 0.0, x: 0.1, y: 0.2 },
        SplinePoint { t_sec: 0.5, x: 0.35, y: 0.65 },
        SplinePoint { t_sec: 1.0, x: 0.72, y: 0.45 },
        SplinePoint { t_sec: 1.5, x: 0.90, y: 0.80 },
    ];
    let spline = CatmullRomSpline2D::from_points(pts.clone());

    for p in &pts {
        let ev = spline.evaluate(p.t_sec);
        assert!((ev.x - p.x).abs() < 1e-10, "Spline must pass through x={}", p.x);
        assert!((ev.y - p.y).abs() < 1e-10, "Spline must pass through y={}", p.y);
    }

    // Check analytical velocity against central finite difference
    let h = 1e-6;
    for &t in &[0.23, 0.77, 1.21] {
        let ev = spline.evaluate(t);
        let plus = spline.evaluate(t + h);
        let minus = spline.evaluate(t - h);
        let fd_vx = (plus.x - minus.x) / (2.0 * h);
        let fd_vy = (plus.y - minus.y) / (2.0 * h);
        assert!(
            (ev.vx - fd_vx).abs() < 1e-4,
            "vx mismatch at t={t}: analytical={}, fd={fd_vx}",
            ev.vx
        );
        assert!(
            (ev.vy - fd_vy).abs() < 1e-4,
            "vy mismatch at t={t}: analytical={}, fd={fd_vy}",
            ev.vy
        );
    }
}

#[test]
fn auto_zoom_clusters_nearby_clicks_and_applies_look_ahead_anticipation() {
    let events = RecordingEvents {
        duration_sec: 10.0,
        click_events: vec![
            // Cluster 1: 3 clicks spaced 1.1s apart (within 2.2s gap)
            ClickEvent {
                t_sec: 1.0,
                x: 0.25,
                y: 0.25,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 1.08,
                x: 0.25,
                y: 0.25,
                button: MouseButton::Left,
                kind: ClickKind::Up,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 2.1,
                x: 0.72,
                y: 0.30,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 3.2,
                x: 0.65,
                y: 0.78,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            // Cluster 2: isolated click 4.8s later
            ClickEvent {
                t_sec: 8.0,
                x: 0.30,
                y: 0.70,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
        ],
        ..Default::default()
    };

    let settings = MotionSettings {
        look_ahead_ms: 200.0,
        click_cluster_gap_sec: 2.2,
        click_hold_after_sec: 1.1,
        default_zoom: 2.2,
        ..Default::default()
    };

    let segments = plan_auto_zoom(&events, &settings);
    assert_eq!(
        segments.len(),
        2,
        "Expected 2 clustered zoom segments (3 clustered clicks + 1 isolated), got {segments:?}"
    );

    // Look-ahead anticipation check: 200ms before first click (1.0 -> 0.8) and (8.0 -> 7.8)
    assert!((segments[0].start_sec - 0.8).abs() < 1e-9);
    assert!((segments[0].end_sec - 4.3).abs() < 1e-9);
    assert_eq!(segments[0].focus_points.len(), 3);
    assert!((segments[0].focus_points[0].t_sec - 0.8).abs() < 1e-9);
    assert!((segments[0].focus_points[1].t_sec - 1.9).abs() < 1e-9);
    assert!((segments[0].focus_points[2].t_sec - 3.0).abs() < 1e-9);

    assert!((segments[1].start_sec - 7.8).abs() < 1e-9);
    assert!((segments[1].end_sec - 9.1).abs() < 1e-9);

    // Verify full evaluator stays zoomed in between clustered clicks and anticipates BEFORE click lands
    let mut project = ProjectSettings::default();
    project.motion = settings;
    project.zoom_segments = segments;

    let evaluator = MotionEvaluator::new(&events, &project);

    // Before look-ahead window at t=0.75s: unzoomed at center
    let pre = evaluator.evaluate_frame(0.75);
    assert!((pre.camera_zoom - 1.0).abs() < 1e-6);

    // 100ms BEFORE click at t=0.90s (halfway through 200ms look-ahead): ALREADY zooming and panning!
    let anticipating = evaluator.evaluate_frame(0.90);
    assert!(
        anticipating.camera_zoom > 1.15,
        "Camera must anticipate zoom before click lands, got zoom={}",
        anticipating.camera_zoom
    );
    assert!(
        anticipating.camera_x < 0.47,
        "Camera must anticipate pan toward x=0.25 before click, got x={}",
        anticipating.camera_x
    );

    // Between click 1 (1.0s) and click 2 (2.1s): remains continuously zoomed in (no zoom-out loop)
    let mid_cluster = evaluator.evaluate_frame(1.65);
    assert!(
        mid_cluster.camera_zoom > 2.0,
        "Clustered clicks must remain continuously zoomed in, got {}",
        mid_cluster.camera_zoom
    );

    // Between cluster 1 (ends 4.3s) and cluster 2 (starts 7.8s): returns cleanly to 1.0x
    let between_clusters = evaluator.evaluate_frame(6.2);
    assert!(
        (between_clusters.camera_zoom - 1.0).abs() < 0.02,
        "Camera should return to 1.0x between separate clusters, got {}",
        between_clusters.camera_zoom
    );
}

#[test]
fn smart_deadzone_prevents_micro_shake_and_pans_smoothly_near_edges() {
    let focus = (0.5, 0.5);
    let zoom = 2.0; // half_extent = 0.25
    let deadzone_radius = 0.30; // deadzone radius in source space = 0.075

    // Movements strictly inside the deadzone produce ZERO focus change
    for &(cx, cy) in &[(0.51, 0.49), (0.55, 0.52), (0.44, 0.53), (0.50, 0.57)] {
        let out = apply_deadzone(focus, (cx, cy), zoom, deadzone_radius);
        assert_eq!(
            out, focus,
            "Cursor ({cx}, {cy}) inside deadzone must not move focus"
        );
    }

    // Just outside deadzone boundary: tiny continuous shift (C0 continuity, no jump)
    let just_outside = apply_deadzone(focus, (0.5 + 0.076, 0.5), zoom, deadzone_radius);
    assert!(
        just_outside.0 > 0.5 && (just_outside.0 - 0.5) < 0.002,
        "Crossing deadzone edge must shift continuously, got {:?}",
        just_outside
    );

    // Far toward viewport edge: tracks smoothly and respects bounds
    let near_edge = apply_deadzone(focus, (0.85, 0.5), zoom, deadzone_radius);
    assert!(
        near_edge.0 > 0.70 && near_edge.0 <= 0.75,
        "Far edge cursor should pull camera smoothly within bounds, got {:?}",
        near_edge
    );

    // Full MotionEvaluator deadzone stability check during a held zoom segment
    let mut cursor_samples = Vec::new();
    for i in 0..=240 {
        let t = i as f64 / 60.0;
        // First 2.5s: small hand wobble around (0.5, 0.5); after 2.5s: move smoothly to (0.85, 0.5)
        let (x, y) = if t <= 2.5 {
            (0.5 + 0.025 * (t * 6.0).sin(), 0.5 + 0.02 * (t * 5.0).cos())
        } else {
            let p = ((t - 2.5) / 0.8).clamp(0.0, 1.0);
            (0.5 + 0.35 * p, 0.5)
        };
        cursor_samples.push(CursorSample {
            t_sec: t,
            x,
            y,
            button_down: false,
            cursor_kind: CursorKind::Arrow,
        });
    }

    let events = RecordingEvents {
        duration_sec: 4.0,
        cursor_samples,
        ..Default::default()
    };

    let mut project = ProjectSettings::default();
    project.motion.deadzone_radius = 0.30;
    project.zoom_segments = vec![ZoomSegment {
        id: "manual-0".to_string(),
        start_sec: 0.0,
        end_sec: 4.0,
        target_x: 0.5,
        target_y: 0.5,
        zoom: 2.0,
        focus_points: vec![ZoomFocusPoint {
            t_sec: 0.0,
            x: 0.5,
            y: 0.5,
            zoom: None,
            is_drag: false,
            drag_end_sec: None,
        }],
        follow_cursor: true,
        auto_generated: false,
        trigger_reason: ZoomTriggerReason::Manual,
        auto_target_x: None,
        auto_target_y: None,
    }];

    let evaluator = MotionEvaluator::new(&events, &project);

    // During wobble inside deadzone (t=1.0..2.4s), camera center stays rock-steady at (0.5, 0.5)
    for k in 60..=140 {
        let f = evaluator.evaluate_frame(k as f64 / 60.0);
        assert!(
            (f.camera_x - 0.5).abs() < 1e-4 && (f.camera_y - 0.5).abs() < 1e-4,
            "Deadzone failed to block camera shake at t={}: ({}, {})",
            f.t_sec,
            f.camera_x,
            f.camera_y
        );
    }

    // Once cursor moves to (0.85, 0.5), camera smoothly pans rightward
    let panned = evaluator.evaluate_frame(3.8);
    assert!(
        panned.camera_x > 0.70,
        "Camera should pan once cursor exits deadzone, got x={}",
        panned.camera_x
    );
}

#[test]
fn cursor_micro_animations_tilt_squish_ripple_and_idle_autohide() {
    // Cursor sweeps right (0.0..0.5s), rests idle (0.5..3.5s), then moves left (3.5..4.0s).
    // Click happens at t=0.5s.
    let mut samples = Vec::new();
    for i in 0..=30 {
        let t = i as f64 / 60.0;
        let x = 0.15 + 0.55 * (t / 0.5);
        samples.push(CursorSample {
            t_sec: t,
            x,
            y: 0.5,
            button_down: false,
            cursor_kind: CursorKind::Arrow,
        });
    }
    // Stationary rest at (0.70, 0.5) until t = 3.5s
    samples.push(CursorSample {
        t_sec: 3.48,
        x: 0.70,
        y: 0.5,
        button_down: false,
        cursor_kind: CursorKind::Arrow,
    });
    // Sweep left from 3.5s to 4.0s
    for i in 0..=30 {
        let t = 3.5 + i as f64 / 60.0;
        let x = 0.70 - 0.50 * ((t - 3.5) / 0.5);
        samples.push(CursorSample {
            t_sec: t,
            x,
            y: 0.5,
            button_down: false,
            cursor_kind: CursorKind::Arrow,
        });
    }

    let events = RecordingEvents {
        duration_sec: 4.5,
        cursor_samples: samples,
        click_events: vec![ClickEvent {
            t_sec: 0.5,
            x: 0.70,
            y: 0.5,
            button: MouseButton::Left,
            kind: ClickKind::Down,
            drag_distance: 0.0,
        }],
        ..Default::default()
    };

    let mut project = ProjectSettings::default();
    project.cursor.auto_hide_idle_sec = 2.0;

    let evaluator = MotionEvaluator::new(&events, &project);

    // 1. Motion tilt: rightward sweep -> positive tilt, leftward sweep -> negative tilt, rest -> ~0
    let moving_right = evaluator.evaluate_frame(0.30);
    let resting = evaluator.evaluate_frame(1.50);
    let moving_left = evaluator.evaluate_frame(3.75);
    assert!(
        moving_right.cursor_tilt > 0.04,
        "Rightward motion should produce positive tilt, got {}",
        moving_right.cursor_tilt
    );
    assert!(
        resting.cursor_tilt.abs() < 0.01,
        "Resting cursor should return to 0 tilt, got {}",
        resting.cursor_tilt
    );
    assert!(
        moving_left.cursor_tilt < -0.04,
        "Leftward motion should produce negative tilt, got {}",
        moving_left.cursor_tilt
    );

    // 2. Click squish: dips near 0.84 shortly after t=0.5s, returns to 1.0 afterwards
    let mut min_scale = 1.0_f64;
    for ms in 0..=200 {
        let f = evaluator.evaluate_frame(0.5 + ms as f64 / 1000.0);
        min_scale = min_scale.min(f.cursor_scale);
    }
    let after_squish = evaluator.evaluate_frame(1.0);
    assert!(
        min_scale <= 0.86 && min_scale >= 0.78,
        "Click squish should dip near 0.84, got min_scale={min_scale}"
    );
    assert!(
        (after_squish.cursor_scale - 1.0).abs() < 0.01,
        "Click squish must settle back to 1.0, got {}",
        after_squish.cursor_scale
    );

    // 3. Click ripple: inactive before click, expands smoothly across (0.5, 1.0), clears afterwards
    assert_eq!(evaluator.evaluate_frame(0.45).ripple_progress, 0.0);
    let r_early = evaluator.evaluate_frame(0.60);
    let r_late = evaluator.evaluate_frame(0.90);
    assert!(r_early.ripple_progress > 0.15 && r_early.ripple_progress < 0.30);
    assert!(r_late.ripple_progress > r_early.ripple_progress && r_late.ripple_progress < 0.90);
    assert_eq!(evaluator.evaluate_frame(1.10).ripple_progress, 0.0);

    // 4. Auto-hide idle cursor: visible during activity + first 2.0s idle, hidden after >2.25s idle,
    //    and cleanly reappears when cursor starts moving again at 3.5s
    assert!(evaluator.evaluate_frame(1.5).cursor_opacity > 0.99);
    assert!(
        evaluator.evaluate_frame(3.0).cursor_opacity < 0.05,
        "Cursor should auto-hide after >2s idle, got {}",
        evaluator.evaluate_frame(3.0).cursor_opacity
    );
    assert!(
        evaluator.evaluate_frame(3.75).cursor_opacity > 0.95,
        "Cursor should fade back in on resumed movement, got {}",
        evaluator.evaluate_frame(3.75).cursor_opacity
    );
}

#[test]
fn evaluator_is_deterministic_under_random_scrubbing_and_clamps_corner_bounds() {
    let events = RecordingEvents {
        duration_sec: 3.0,
        click_events: vec![ClickEvent {
            t_sec: 0.8,
            x: 0.01,
            y: 0.02,
            button: MouseButton::Left,
            kind: ClickKind::Down,
            drag_distance: 0.0,
        }],
        ..Default::default()
    };

    let mut project = ProjectSettings::default();
    project.aspect_ratio = AspectRatio::Native;
    project.motion.default_zoom = 2.5;
    project.zoom_segments = plan_auto_zoom(&events, &project.motion);

    let evaluator = MotionEvaluator::new(&events, &project);
    let timestamps = [0.0, 0.55, 0.72, 1.15, 1.98, 2.75];

    let forward: Vec<_> = timestamps.iter().map(|&t| evaluator.evaluate_frame(t)).collect();
    let reverse: Vec<_> = timestamps
        .iter()
        .rev()
        .map(|&t| evaluator.evaluate_frame(t))
        .collect();

    let win_rect = evaluator.window_rect();
    for (i, f) in forward.iter().enumerate() {
        let r = &reverse[timestamps.len() - 1 - i];
        assert_eq!(f, r, "Random/reverse scrubbing must match forward evaluation bit-for-bit");

        // Scene-space bounds invariant: zoomed viewport NEVER extends outside [0, 1]^2 (zero black void)
        let (clamped_x, clamped_y) =
            win_rect.clamp_video_camera(f.camera_x, f.camera_y, f.camera_zoom);
        assert!((f.camera_x - clamped_x).abs() < 1e-12);
        assert!((f.camera_y - clamped_y).abs() < 1e-12);

        let (piv_x, piv_y) = win_rect.camera_pivot_scene(f.camera_x, f.camera_y, f.camera_zoom);
        let half = 0.5 / f.camera_zoom.max(1.0);
        assert!(piv_x >= half - 1e-9 && piv_x <= 1.0 - half + 1e-9);
        assert!(piv_y >= half - 1e-9 && piv_y <= 1.0 - half + 1e-9);
    }
}

#[test]
fn window_rect_roundtrip_math_exact_across_aspect_ratios_and_padding() {
    let cases = [
        (AspectRatio::Ratio16x9, 1920u32, 1080u32),
        (AspectRatio::Ratio4x3, 1920, 1080),
        (AspectRatio::Ratio1x1, 1920, 1080),
        (AspectRatio::Ratio9x16, 1920, 1080),
    ];

    for (aspect, sw, sh) in cases {
        for &padding in &[0.0, 0.06, 0.14] {
            let rect = WindowRect::from_aspect(aspect, sw, sh, padding);
            for &zoom in &[1.0, 1.6, 2.2, 3.0] {
                for &(cam_x, cam_y) in &[(0.5, 0.5), (0.74, 0.29), (0.02, 0.04), (0.97, 0.94)] {
                    // 1. Pivot in scene space MUST stay strictly inside [0.5/z, 1 - 0.5/z] (zero black void!)
                    let (piv_x, piv_y) = rect.camera_pivot_scene(cam_x, cam_y, zoom);
                    let half = 0.5 / zoom;
                    assert!(
                        piv_x >= half - 1e-12 && piv_x <= 1.0 - half + 1e-12,
                        "Pivot X out of safe scene bounds for {aspect:?} pad={padding} z={zoom}: {piv_x}"
                    );
                    assert!(
                        piv_y >= half - 1e-12 && piv_y <= 1.0 - half + 1e-12,
                        "Pivot Y out of safe scene bounds for {aspect:?} pad={padding} z={zoom}: {piv_y}"
                    );

                    // 2. Round-trip video_uv -> screen_uv -> video_uv error < 1e-5 (actually < 1e-12)
                    for &(vx, vy) in &[(0.15, 0.20), (0.50, 0.50), (0.74, 0.29), (0.91, 0.86)] {
                        let (sx, sy) = rect.video_to_screen(vx, vy, cam_x, cam_y, zoom);
                        let (rx, ry) = rect.screen_to_video(sx, sy, cam_x, cam_y, zoom);
                        assert!(
                            (rx - vx).abs() < 1e-5 && (ry - vy).abs() < 1e-5,
                            "Roundtrip error for {aspect:?} pad={padding} z={zoom}: ({vx},{vy}) -> ({sx},{sy}) -> ({rx},{ry})"
                        );
                    }
                }

                // 3. Unclamped interior click locks DEAD-CENTER at screen_uv (0.5, 0.5)
                if zoom >= 2.0 {
                    let (cx, cy) = (0.62, 0.42);
                    let (sx, sy) = rect.video_to_screen(cx, cy, cx, cy, zoom);
                    assert!(
                        (sx - 0.5).abs() < 1e-5 && (sy - 0.5).abs() < 1e-5,
                        "Interior click must center dead-on for {aspect:?} pad={padding} z={zoom}: got ({sx},{sy})"
                    );
                }
            }
        }
    }
}

#[test]
fn multi_click_cluster_pans_sequentially_without_midpoint_averaging() {
    let events = RecordingEvents {
        duration_sec: 6.0,
        click_events: vec![
            ClickEvent {
                t_sec: 1.0,
                x: 0.22,
                y: 0.28,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 2.4,
                x: 0.78,
                y: 0.72,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
        ],
        ..Default::default()
    };

    let settings = MotionSettings {
        look_ahead_ms: 200.0,
        click_cluster_gap_sec: 2.4,
        click_hold_after_sec: 1.1,
        default_zoom: 2.0,
        preset: MotionPreset::Snappy,
        ..Default::default()
    };

    let segments = plan_auto_zoom(&events, &settings);
    assert_eq!(segments.len(), 1, "Clicks 1.4s apart must form 1 continuous cluster");
    let seg = &segments[0];
    assert_eq!(seg.focus_points.len(), 2);

    // Focus point A and B must retain exact click coordinates (NEVER averaged to 0.50 midpoint!)
    assert!((seg.focus_points[0].x - 0.22).abs() < 1e-9);
    assert!((seg.focus_points[0].y - 0.28).abs() < 1e-9);
    assert!((seg.focus_points[0].t_sec - 0.8).abs() < 1e-9);
    assert!((seg.focus_points[1].x - 0.78).abs() < 1e-9);
    assert!((seg.focus_points[1].y - 0.72).abs() < 1e-9);
    assert!((seg.focus_points[1].t_sec - 2.2).abs() < 1e-9);

    let mut project = ProjectSettings::default();
    project.frame.padding = 0.06;
    project.motion = settings;
    project.zoom_segments = segments;

    let eval = MotionEvaluator::new(&events, &project);
    // Settled on Click A before Click B anticipation starts (NOT stuck at 0.5 midpoint!)
    let on_a = eval.evaluate_frame(1.85);
    assert!(
        on_a.camera_x < 0.30 && on_a.camera_y < 0.34,
        "Camera must center on Click A, got ({}, {})",
        on_a.camera_x,
        on_a.camera_y
    );

    // 100ms BEFORE Click B lands (t=2.30s): already anticipating pan rightward toward Click B!
    let anticipating_b = eval.evaluate_frame(2.30);
    assert!(
        anticipating_b.camera_x > on_a.camera_x + 0.04,
        "Camera must anticipate pan to Click B 200ms early: {} -> {}",
        on_a.camera_x,
        anticipating_b.camera_x
    );

    // Settled on Click B
    let on_b = eval.evaluate_frame(3.2);
    assert!(
        on_b.camera_x > 0.70 && on_b.camera_y > 0.66,
        "Camera must glide onto Click B, got ({}, {})",
        on_b.camera_x,
        on_b.camera_y
    );
}

#[test]
fn deadzone_bypasses_immediately_on_off_center_click_in_active_zoom() {
    // Cursor moves slightly off-center to (0.56, 0.54) — strictly INSIDE deadzone_radius=0.45 at zoom=2.0
    let mut samples = Vec::new();
    for i in 0..=180 {
        let t = i as f64 / 60.0;
        let (x, y) = if t < 1.2 { (0.50, 0.50) } else { (0.56, 0.54) };
        samples.push(CursorSample {
            t_sec: t,
            x,
            y,
            button_down: false,
            cursor_kind: CursorKind::Arrow,
        });
    }

    let make_project = || {
        let mut p = ProjectSettings::default();
        p.motion.preset = MotionPreset::Snappy;
        p.motion.deadzone_radius = 0.45;
        p.zoom_segments = vec![ZoomSegment {
            id: "active-0".to_string(),
            start_sec: 0.0,
            end_sec: 3.0,
            target_x: 0.50,
            target_y: 0.50,
            zoom: 2.0,
            focus_points: vec![ZoomFocusPoint {
                t_sec: 0.0,
                x: 0.50,
                y: 0.50,
                zoom: Some(2.0),
                is_drag: false,
                drag_end_sec: None,
            }],
            follow_cursor: true,
            auto_generated: true,
            trigger_reason: ZoomTriggerReason::Click,
            auto_target_x: Some(0.50),
            auto_target_y: Some(0.50),
        }];
        p
    };

    // Without click: deadzone blocks small move to (0.56, 0.54)
    let no_click_events = RecordingEvents {
        duration_sec: 3.0,
        cursor_samples: samples.clone(),
        ..Default::default()
    };
    let eval_no_click = MotionEvaluator::new(&no_click_events, &make_project());
    let f_no_click = eval_no_click.evaluate_frame(2.4);
    assert!(
        (f_no_click.camera_x - 0.50).abs() < 1e-4 && (f_no_click.camera_y - 0.50).abs() < 1e-4,
        "Without click, deadzone should keep camera at (0.50, 0.50), got ({}, {})",
        f_no_click.camera_x,
        f_no_click.camera_y
    );

    // With click at t=1.5s at (0.56, 0.54): deadzone MUST bypass immediately and center the button!
    let with_click_events = RecordingEvents {
        duration_sec: 3.0,
        cursor_samples: samples,
        click_events: vec![ClickEvent {
            t_sec: 1.5,
            x: 0.56,
            y: 0.54,
            button: MouseButton::Left,
            kind: ClickKind::Down,
            drag_distance: 0.0,
        }],
        ..Default::default()
    };
    let eval_with_click = MotionEvaluator::new(&with_click_events, &make_project());
    let f_clicked = eval_with_click.evaluate_frame(2.4);
    assert!(
        (f_clicked.camera_x - 0.56).abs() < 0.005 && (f_clicked.camera_y - 0.54).abs() < 0.005,
        "Click inside deadzone must bypass deadzone and center (0.56, 0.54), got ({}, {})",
        f_clicked.camera_x,
        f_clicked.camera_y
    );
}

#[test]
fn multi_signal_triggers_typing_drag_dwell_and_edge_of_clip_clamping() {
    let settings = MotionSettings {
        look_ahead_ms: 200.0,
        click_cluster_gap_sec: 2.0,
        click_hold_after_sec: 1.0,
        default_zoom: 2.0,
        dwell_zoom_enabled: true,
        ..Default::default()
    };

    // 1. Edge-of-clip early click (t=0.10s) and late click (t=duration-0.20s) must never drop or overflow
    let edge_events = RecordingEvents {
        duration_sec: 8.0,
        click_events: vec![
            ClickEvent {
                t_sec: 0.10,
                x: 0.25,
                y: 0.25,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 7.80,
                x: 0.75,
                y: 0.75,
                button: MouseButton::Right,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
        ],
        ..Default::default()
    };
    let edge_segs = plan_auto_zoom(&edge_events, &settings);
    assert_eq!(edge_segs.len(), 2, "Both early and late edge clicks must produce valid segments");
    assert!((edge_segs[0].start_sec - 0.0).abs() < 1e-9);
    assert!(edge_segs[0].end_sec <= 8.0);
    assert!(edge_segs[1].start_sec >= 0.0 && edge_segs[1].end_sec <= 8.0);
    assert!(edge_segs[1].end_sec - edge_segs[1].start_sec >= 0.25);

    // 2. Typing burst without click generates a Typing zoom segment anchored at cursor
    let typing_events = RecordingEvents {
        duration_sec: 6.0,
        cursor_samples: vec![
            CursorSample {
                t_sec: 0.0,
                x: 0.35,
                y: 0.60,
                button_down: false,
                cursor_kind: CursorKind::TextBeam,
            },
            CursorSample {
                t_sec: 2.0,
                x: 0.35,
                y: 0.60,
                button_down: false,
                cursor_kind: CursorKind::TextBeam,
            },
        ],
        keystroke_events: vec![
            KeystrokeEvent {
                t_sec: 2.0,
                keys: vec![],
                is_shortcut: false,
                is_text_input: true,
            },
            KeystrokeEvent {
                t_sec: 2.3,
                keys: vec![],
                is_shortcut: false,
                is_text_input: true,
            },
            KeystrokeEvent {
                t_sec: 2.7,
                keys: vec![],
                is_shortcut: false,
                is_text_input: true,
            },
        ],
        ..Default::default()
    };
    let typing_segs = plan_auto_zoom(&typing_events, &settings);
    assert_eq!(typing_segs.len(), 1);
    assert_eq!(typing_segs[0].trigger_reason, ZoomTriggerReason::Typing);
    assert!((typing_segs[0].target_x - 0.35).abs() < 1e-6);
    assert!(typing_segs[0].end_sec >= 3.6, "Typing burst must hold past last keystroke");

    // 3. Drag gesture uses gentler zoom (< default_zoom) and marks is_drag
    let drag_events = RecordingEvents {
        duration_sec: 6.0,
        click_events: vec![
            ClickEvent {
                t_sec: 1.0,
                x: 0.25,
                y: 0.40,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 1.9,
                x: 0.65,
                y: 0.45,
                button: MouseButton::Left,
                kind: ClickKind::Up,
                drag_distance: 0.403,
            },
        ],
        ..Default::default()
    };
    let drag_segs = plan_auto_zoom(&drag_events, &settings);
    assert_eq!(drag_segs.len(), 1);
    assert_eq!(drag_segs[0].trigger_reason, ZoomTriggerReason::Drag);
    assert!(
        drag_segs[0].zoom >= 1.45 && drag_segs[0].zoom <= 1.65,
        "Drag zoom should be gentler (1.45x-1.65x), got {}",
        drag_segs[0].zoom
    );
    assert!(drag_segs[0].focus_points[0].is_drag);

    // 4. Intentional hover dwell generates gentle 1.55x highlight when no clicks occur
    let dwell_events = RecordingEvents {
        duration_sec: 5.0,
        cursor_samples: vec![
            CursorSample { t_sec: 0.0, x: 0.15, y: 0.20, button_down: false, cursor_kind: CursorKind::Arrow },
            CursorSample { t_sec: 0.6, x: 0.62, y: 0.52, button_down: false, cursor_kind: CursorKind::Arrow },
            CursorSample { t_sec: 1.8, x: 0.623, y: 0.518, button_down: false, cursor_kind: CursorKind::Arrow },
            CursorSample { t_sec: 2.5, x: 0.85, y: 0.80, button_down: false, cursor_kind: CursorKind::Arrow },
        ],
        ..Default::default()
    };
    let dwell_segs = plan_auto_zoom(&dwell_events, &settings);
    assert_eq!(dwell_segs.len(), 1);
    assert_eq!(dwell_segs[0].trigger_reason, ZoomTriggerReason::Dwell);
    assert!((dwell_segs[0].zoom - 1.55).abs() < 1e-6);

    // 5. Safe minimum separation (< 0.65s out-to-in gap merges cleanly without zoom-out bounce)
    let close_events = RecordingEvents {
        duration_sec: 10.0,
        click_events: vec![
            ClickEvent {
                t_sec: 1.0, // ends at 2.0
                x: 0.30,
                y: 0.30,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 3.6, // cluster gap > 2.0 -> starts at 3.4? Wait: gap 2.6, end=2.0, start=2.45 -> gap 0.45 < 0.65
                x: 0.70,
                y: 0.70,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
        ],
        ..Default::default()
    };
    let close_settings = MotionSettings {
        click_cluster_gap_sec: 1.2,
        click_hold_after_sec: 1.0,
        look_ahead_ms: 200.0,
        ..settings
    };
    // Click 1 at 1.0 (end 2.0), Click 2 at 2.6 (gap 1.6 > 1.2, raw start 2.4 -> out-to-in gap 0.4s < 0.65s!)
    let mut near_gap_events = close_events;
    near_gap_events.click_events[1].t_sec = 2.6;
    let merged_segs = plan_auto_zoom(&near_gap_events, &close_settings);
    assert_eq!(
        merged_segs.len(),
        1,
        "Segments with out-to-in gap < 0.65s must merge to avoid ugly zoom-out bounce"
    );
    assert_eq!(merged_segs[0].focus_points.len(), 2);
}

#[test]
fn dead_air_detector_and_timemap_compress_idle_spans_accurately() {
    let events = RecordingEvents {
        duration_sec: 10.0,
        cursor_samples: vec![
            CursorSample { t_sec: 0.2, x: 0.2, y: 0.2, button_down: false, cursor_kind: CursorKind::Arrow },
            CursorSample { t_sec: 1.5, x: 0.4, y: 0.3, button_down: false, cursor_kind: CursorKind::Arrow },
            // 4.5s motionless idle gap between 1.5s and 6.0s
            CursorSample { t_sec: 6.0, x: 0.7, y: 0.6, button_down: false, cursor_kind: CursorKind::Arrow },
            CursorSample { t_sec: 7.8, x: 0.75, y: 0.65, button_down: false, cursor_kind: CursorKind::Arrow },
            CursorSample { t_sec: 9.4, x: 0.8, y: 0.7, button_down: false, cursor_kind: CursorKind::Arrow },
        ],
        ..Default::default()
    };

    let speeds = detect_dead_air_segments(&events, 2.5, 2.5);
    assert_eq!(speeds.len(), 1, "Expected 1 detected dead-air span, got {speeds:?}");
    assert!((speeds[0].start_sec - 1.85).abs() < 1e-6);
    assert!((speeds[0].end_sec - 5.65).abs() < 1e-6);

    let map = TimelineTimeMap::new(0.0, 10.0, &speeds);
    assert!(map.has_speed_changes());
    // 3.8s span compressed at 2.5x saves 3.8 * (1 - 0.4) = 2.28s -> output duration 7.72s
    assert!(
        (map.output_duration_sec() - 7.72).abs() < 1e-4,
        "Expected compressed output duration 7.72s, got {}",
        map.output_duration_sec()
    );
    let (src_mid, spd_mid) = map.output_to_source(2.5);
    assert!((spd_mid - 2.5).abs() < 1e-6);
    assert!(src_mid > 1.85 && src_mid < 5.65);
}

#[test]
fn project_bundle_roundtrips_events_and_settings_atomically() {
    let dir = std::env::temp_dir().join(format!("silq_phase1_test_{}", uuid::Uuid::new_v4()));
    let bundle = ProjectBundle::new(&dir);

    let events = RecordingEvents {
        duration_sec: 5.5,
        source_width: 2560,
        source_height: 1440,
        fps: 60.0,
        dpi_scale: 1.5,
        cursor_samples: vec![CursorSample {
            t_sec: 0.25,
            x: 0.4,
            y: 0.6,
            button_down: false,
            cursor_kind: CursorKind::Pointer,
        }],
        click_events: vec![ClickEvent {
            t_sec: 1.2,
            x: 0.4,
            y: 0.6,
            button: MouseButton::Left,
            kind: ClickKind::DoubleClick,
            drag_distance: 0.0,
        }],
        keystroke_events: Vec::new(),
        ..Default::default()
    };

    let mut project = ProjectSettings::default();
    project.name = "Launch Demo".to_string();
    project.zoom_segments = plan_auto_zoom(&events, &project.motion);

    bundle.save_events(&events).expect("save events.json");
    bundle.save_project(&project).expect("save project.json");

    // Second write verifies Windows atomic overwrite replacement works cleanly
    bundle.save_project(&project).expect("overwrite project.json");

    let loaded_events = bundle.load_events().expect("load events.json");
    let loaded_project = bundle.load_project().expect("load project.json");

    assert_eq!(events, loaded_events);
    assert_eq!(project, loaded_project);

    let _ = std::fs::remove_dir_all(&dir);
}
