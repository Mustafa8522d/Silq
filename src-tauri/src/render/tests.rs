use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::project::schema::{
    ActiveKeystroke, ActiveRipple, AspectRatio, BackgroundStyle, CursorKind, FrameState,
    MouseButton, ProjectSettings,
};
use crate::render::compositor::{
    align_rgba_bytes_per_row, unpad_readback_rows, HeadlessCompositor,
};
use crate::render::cursor_atlas::{
    build_cursor_atlas_rgba, CURSOR_ATLAS_HEIGHT, CURSOR_ATLAS_WIDTH,
};
use crate::render::keystroke_hud::composite_keystroke_hud_rgba;
use crate::render::uniforms::CompositorUniforms;

fn fill_rect(buf: &mut [u8], w: usize, h: usize, x0: usize, y0: usize, x1: usize, y1: usize, rgba: [u8; 4]) {
    let sx = x0.min(w);
    let ex = x1.min(w);
    let sy = y0.min(h);
    let ey = y1.min(h);
    for y in sy..ey {
        let row = y * w;
        for x in sx..ex {
            let idx = (row + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
}

fn fill_circle(buf: &mut [u8], w: usize, h: usize, cx: f32, cy: f32, r: f32, rgba: [u8; 4]) {
    let x0 = (cx - r - 1.0).max(0.0) as usize;
    let x1 = (cx + r + 1.0).min(w as f32) as usize;
    let y0 = (cy - r - 1.0).max(0.0) as usize;
    let y1 = (cy + r + 1.0).min(h as f32) as usize;
    let r2 = r * r;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy <= r2 {
                let idx = (y * w + x) * 4;
                buf[idx..idx + 4].copy_from_slice(&rgba);
            }
        }
    }
}

/// Synthesizes a clean dark-mode Linear/IDE-inspired desktop UI frame (`1920x1080` RGBA8)
/// with title bar, sidebar, crisp card containers, sharp horizontal/vertical lines, and
/// a high-contrast primary action button at normalized `(0.62, 0.44)` for visual QA.
fn build_synthetic_studio_ui_rgba(width: u32, height: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut buf = vec![0u8; w * h * 4];

    // Base dark canvas (#0D0F13)
    fill_rect(&mut buf, w, h, 0, 0, w, h, [13, 15, 19, 255]);

    // Top window chrome bar (#14171D)
    let title_h = h * 54 / 1080;
    fill_rect(&mut buf, w, h, 0, 0, w, title_h, [20, 23, 29, 255]);
    fill_rect(&mut buf, w, h, 0, title_h, w, title_h + 1, [38, 43, 52, 255]);

    // Subtle window controls
    let dot_y = (title_h / 2) as f32;
    let dot_r = (h as f32 / 1080.0) * 6.5;
    fill_circle(&mut buf, w, h, w as f32 * 0.020, dot_y, dot_r, [232, 96, 88, 255]);
    fill_circle(&mut buf, w, h, w as f32 * 0.035, dot_y, dot_r, [238, 184, 72, 255]);
    fill_circle(&mut buf, w, h, w as f32 * 0.050, dot_y, dot_r, [82, 198, 108, 255]);

    // Left sidebar (#111318)
    let sidebar_w = w * 300 / 1920;
    fill_rect(&mut buf, w, h, 0, title_h + 1, sidebar_w, h, [17, 19, 24, 255]);
    fill_rect(&mut buf, w, h, sidebar_w, title_h + 1, sidebar_w + 1, h, [34, 39, 48, 255]);

    // Sidebar navigation rows
    for row_i in 0..7 {
        let ry = title_h + h * (40 + row_i * 58) / 1080;
        let rh = h * 36 / 1080;
        let bg = if row_i == 1 {
            [30, 36, 48, 255]
        } else {
            [22, 25, 32, 255]
        };
        fill_rect(&mut buf, w, h, w * 20 / 1920, ry, sidebar_w - w * 20 / 1920, ry + rh, bg);
        let text_col = if row_i == 1 {
            [236, 240, 248, 255]
        } else {
            [118, 126, 142, 255]
        };
        fill_rect(
            &mut buf,
            w,
            h,
            w * 38 / 1920,
            ry + rh / 2 - 3,
            w * (120 + (row_i % 3) * 32) / 1920,
            ry + rh / 2 + 3,
            text_col,
        );
    }

    // Main workspace header & crisp primary CTA button centered near (0.62, 0.44)
    let main_x = sidebar_w + w * 64 / 1920;
    let main_r = w - w * 64 / 1920;

    // Header title bars
    fill_rect(&mut buf, w, h, main_x, title_h + h * 46 / 1080, main_x + w * 340 / 1920, title_h + h * 68 / 1080, [238, 241, 247, 255]);
    fill_rect(&mut buf, w, h, main_x, title_h + h * 86 / 1080, main_x + w * 520 / 1920, title_h + h * 98 / 1080, [110, 118, 134, 255]);

    // Two analytical metric cards
    let card_y0 = title_h + h * 136 / 1080;
    let card_y1 = title_h + h * 336 / 1080;
    let mid_x = (main_x + main_r) / 2;
    let gap = w * 24 / 1920;

    // Left card
    fill_rect(&mut buf, w, h, main_x, card_y0, mid_x - gap / 2, card_y1, [21, 24, 31, 255]);
    fill_rect(&mut buf, w, h, main_x, card_y0, mid_x - gap / 2, card_y0 + 1, [48, 55, 68, 255]);
    // Crisp high-frequency sparkline bars inside left card (great motion-blur sharpness target!)
    for b in 0..18 {
        let bx = main_x + w * (28 + b * 36) / 1920;
        let bh = h * (36 + ((b * 37) % 105)) / 1080;
        fill_rect(
            &mut buf,
            w,
            h,
            bx,
            card_y1 - h * 24 / 1080 - bh,
            bx + w * 18 / 1920,
            card_y1 - h * 24 / 1080,
            if b == 13 { [79, 140, 255, 255] } else { [54, 63, 78, 255] },
        );
    }

    // Right card with primary action button centered cleanly inside the right card at (0.74, 0.29)
    fill_rect(&mut buf, w, h, mid_x + gap / 2, card_y0, main_r, card_y1, [21, 24, 31, 255]);
    fill_rect(&mut buf, w, h, mid_x + gap / 2, card_y0, main_r, card_y0 + 1, [48, 55, 68, 255]);

    // Subtle secondary label lines above CTA button inside right card
    fill_rect(&mut buf, w, h, mid_x + gap / 2 + w * 32 / 1920, card_y0 + h * 34 / 1080, mid_x + gap / 2 + w * 240 / 1920, card_y0 + h * 46 / 1080, [215, 221, 232, 255]);
    fill_rect(&mut buf, w, h, mid_x + gap / 2 + w * 32 / 1920, card_y0 + h * 60 / 1080, mid_x + gap / 2 + w * 360 / 1920, card_y0 + h * 68 / 1080, [110, 118, 134, 255]);

    // Primary CTA pill button centered at (0.74 * w, 0.29 * h) — squarely inside right card!
    let btn_cx = (w as f32 * 0.74) as usize;
    let btn_cy = (h as f32 * 0.29) as usize;
    let btn_hw = w * 108 / 1920;
    let btn_hh = h * 26 / 1080;
    fill_rect(
        &mut buf,
        w,
        h,
        btn_cx.saturating_sub(btn_hw),
        btn_cy.saturating_sub(btn_hh),
        btn_cx + btn_hw,
        btn_cy + btn_hh,
        [79, 140, 255, 255],
    );
    // Crisp white label bar inside CTA button
    fill_rect(
        &mut buf,
        w,
        h,
        btn_cx.saturating_sub(btn_hw / 2),
        btn_cy.saturating_sub(4),
        btn_cx + btn_hw / 2,
        btn_cy + 4,
        [250, 251, 255, 255],
    );

    // Lower code/timeline panel with crisp alternating monospace lines
    let panel_y0 = card_y1 + h * 30 / 1080;
    let panel_y1 = h - h * 48 / 1080;
    fill_rect(&mut buf, w, h, main_x, panel_y0, main_r, panel_y1, [18, 20, 26, 255]);
    fill_rect(&mut buf, w, h, main_x, panel_y0, main_r, panel_y0 + 1, [44, 50, 62, 255]);

    for line in 0..12 {
        let ly = panel_y0 + h * (32 + line * 36) / 1080;
        if ly + 10 >= panel_y1 {
            break;
        }
        let indent = w * (28 + (line % 4) * 28) / 1920;
        let len1 = w * (90 + (line * 29) % 140) / 1920;
        let len2 = w * (120 + (line * 53) % 260) / 1920;
        // Accent keyword token + crisp light code token
        fill_rect(&mut buf, w, h, main_x + indent, ly, main_x + indent + len1, ly + 8, [118, 169, 255, 255]);
        fill_rect(
            &mut buf,
            w,
            h,
            main_x + indent + len1 + 14,
            ly,
            (main_x + indent + len1 + 14 + len2).min(main_r - 24),
            ly + 8,
            [206, 213, 224, 255],
        );
    }

    buf
}

fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create phase3_qa directory");
    }
    let file = File::create(path).expect("create PNG file");
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder.write_header().expect("write PNG header");
    png_writer.write_image_data(rgba).expect("write PNG pixel data");
}

fn rgba_pixel(buf: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
    [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
}

#[test]
fn uniforms_layout_and_row_alignment_unpadding_are_exact() {
    assert_eq!(std::mem::size_of::<CompositorUniforms>(), 256);

    // 1080 * 4 = 4320, which is NOT a multiple of 256 -> padded to 4352 (32 bytes trailing pad)
    assert_eq!(align_rgba_bytes_per_row(1080), 4352);
    assert_eq!(align_rgba_bytes_per_row(1920), 7680); // 7680 = 30 * 256

    // Build synthetic 1080x4 padded buffer with distinct per-row pattern + sentinel padding bytes
    let w = 1080u32;
    let h = 4u32;
    let padded_bpr = align_rgba_bytes_per_row(w) as usize;
    let row_bytes = (w * 4) as usize;
    let mut padded = vec![0xEEu8; padded_bpr * h as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let idx = y * padded_bpr + x * 4;
            padded[idx] = (x & 0xFF) as u8;
            padded[idx + 1] = (y as u8).wrapping_mul(40);
            padded[idx + 2] = 0x7A;
            padded[idx + 3] = 0xFF;
        }
    }

    let mut out = Vec::new();
    unpad_readback_rows(&padded, w, h, padded_bpr as u32, &mut out);
    assert_eq!(out.len(), row_bytes * h as usize);

    for y in 0..h {
        let first = rgba_pixel(&out, w, 0, y);
        let last = rgba_pixel(&out, w, w - 1, y);
        assert_eq!(first, [0, (y as u8) * 40, 0x7A, 0xFF]);
        assert_eq!(last, [((w - 1) & 0xFF) as u8, (y as u8) * 40, 0x7A, 0xFF]);
    }

    // Verify cursor atlas builds cleanly with non-zero opaque pixels in all 3 tiles
    let atlas = build_cursor_atlas_rgba();
    assert_eq!(atlas.width, CURSOR_ATLAS_WIDTH);
    assert_eq!(atlas.height, CURSOR_ATLAS_HEIGHT);
    assert_eq!(
        atlas.rgba_premul_linear.len(),
        (CURSOR_ATLAS_WIDTH * CURSOR_ATLAS_HEIGHT * 4) as usize
    );
    for tile in 0..3u32 {
        let mut opaque_count = 0usize;
        for y in 0..128u32 {
            for x in (tile * 128)..((tile + 1) * 128) {
                if rgba_pixel(&atlas.rgba_premul_linear, CURSOR_ATLAS_WIDTH, x, y)[3] > 200 {
                    opaque_count += 1;
                }
            }
        }
        assert!(
            opaque_count > 300,
            "Cursor atlas tile {tile} should contain crisp opaque pixels, got {opaque_count}"
        );
    }
}

#[test]
fn wgpu_compositor_renders_9x16_without_row_shear_and_activates_motion_blur() {
    let src_w = 1920u32;
    let src_h = 1080u32;
    let source = build_synthetic_studio_ui_rgba(src_w, src_h);

    let project = ProjectSettings {
        background: BackgroundStyle::preset("obsidian_mist"),
        ..Default::default()
    };

    // 1. Motion blur vs static sharpness test (1280x720 for fast diff verification)
    let is_ci = std::env::var("CI").is_ok();
    let mut comp = match HeadlessCompositor::new(1280, 720) {
        Ok(c) => c,
        Err(e) if is_ci => {
            eprintln!("[skip] wgpu_compositor_renders_9x16_without_row_shear_and_activates_motion_blur: no wgpu adapter in CI ({e})");
            return;
        }
        Err(e) => panic!("init HeadlessCompositor 1280x720 failed: {e}"),
    };
    let mut static_out = Vec::new();
    let mut blurred_out = Vec::new();

    let static_frame = FrameState {
        t_sec: 1.0,
        camera_x: 0.55,
        camera_y: 0.45,
        camera_zoom: 2.0,
        camera_vx: 0.0,
        camera_vy: 0.0,
        camera_vzoom: 0.0,
        cursor_x: 0.62,
        cursor_y: 0.44,
        cursor_scale: 1.0,
        cursor_tilt: 0.0,
        cursor_opacity: 1.0,
        cursor_kind: CursorKind::Arrow,
        ..Default::default()
    };

    let moving_frame = FrameState {
        camera_vx: 0.85,
        camera_vy: 0.25,
        camera_vzoom: 1.8,
        ..static_frame.clone()
    };

    let u_static =
        CompositorUniforms::from_frame(1280, 720, src_w, src_h, &static_frame, &project);
    let u_moving =
        CompositorUniforms::from_frame(1280, 720, src_w, src_h, &moving_frame, &project);

    comp.render_rgba_frame(&source, src_w, src_h, &u_static, &mut static_out)
        .expect("render static frame");
    comp.render_rgba_frame(&source, src_w, src_h, &u_moving, &mut blurred_out)
        .expect("render moving frame");

    assert_eq!(static_out.len(), 1280 * 720 * 4);
    assert_eq!(blurred_out.len(), 1280 * 720 * 4);

    // Verify measurable pixel difference when camera is moving rapidly
    let mut diff_sum: u64 = 0;
    let mut changed_pixels: u64 = 0;
    for (a, b) in static_out.chunks_exact(4).zip(blurred_out.chunks_exact(4)) {
        let d = (a[0] as i32 - b[0] as i32).abs()
            + (a[1] as i32 - b[1] as i32).abs()
            + (a[2] as i32 - b[2] as i32).abs();
        diff_sum += d as u64;
        if d > 6 {
            changed_pixels += 1;
        }
    }
    assert!(
        changed_pixels > 5_000 && diff_sum > 200_000,
        "High-velocity pan/zoom must activate directional+radial motion blur (changed_pixels={changed_pixels}, diff_sum={diff_sum})"
    );

    // Verify static sharpness gate: shutter = 0.0 produces BIT-FOR-BIT identical output to
    // shutter = 0.5 when velocity = 0!
    let mut no_blur_project = project.clone();
    no_blur_project.motion.motion_blur_shutter = 0.0;
    let u_zero_shutter = CompositorUniforms::from_frame(
        1280,
        720,
        src_w,
        src_h,
        &static_frame,
        &no_blur_project,
    );
    let mut zero_shutter_out = Vec::new();
    comp.render_rgba_frame(&source, src_w, src_h, &u_zero_shutter, &mut zero_shutter_out)
        .expect("render zero-shutter static frame");
    assert_eq!(
        static_out, zero_shutter_out,
        "Static frame with shutter=0.5 must bypass multi-tap blur bit-for-bit via sharpness gate"
    );

    // 2. Non-256-aligned 1080x1920 (9:16 vertical) readback verification (zero diagonal row shear)
    let mut comp_vert = HeadlessCompositor::new(1080, 1920).expect("init 1080x1920 compositor");
    assert_eq!(comp_vert.padded_bytes_per_row(), 4352);

    let mut vert_project = ProjectSettings {
        aspect_ratio: AspectRatio::Ratio9x16,
        background: BackgroundStyle::preset("midnight_slate"),
        ..Default::default()
    };
    vert_project.frame.padding = 0.06;

    let vert_frame = FrameState {
        t_sec: 1.5,
        camera_x: 0.62,
        camera_y: 0.44,
        camera_zoom: 1.0,
        cursor_x: 0.62,
        cursor_y: 0.44,
        cursor_opacity: 1.0,
        cursor_kind: CursorKind::Pointer,
        ..Default::default()
    };

    let u_vert =
        CompositorUniforms::from_frame(1080, 1920, src_w, src_h, &vert_frame, &vert_project);
    let mut vert_out = Vec::new();
    comp_vert
        .render_rgba_frame(&source, src_w, src_h, &u_vert, &mut vert_out)
        .expect("render 1080x1920 frame");

    assert_eq!(vert_out.len(), 1080 * 1920 * 4);
    // Check corners & center across top/bottom rows to verify zero row shear / opaque alpha
    for &(x, y) in &[(10, 10), (1069, 10), (10, 1909), (1069, 1909), (540, 960)] {
        let px = rgba_pixel(&vert_out, 1080, x, y);
        assert_eq!(px[3], 255, "Opaque pixel expected at ({x},{y})");
        assert!(
            px[0] > 0 || px[1] > 0 || px[2] > 0,
            "Non-black rendered pixel expected at ({x},{y})"
        );
    }
    // Left and right padding borders at mid-height must stay inside studio background (no sheared window pixels!)
    let left_margin_px = rgba_pixel(&vert_out, 1080, 12, 960);
    let right_margin_px = rgba_pixel(&vert_out, 1080, 1068, 960);
    assert!(
        (left_margin_px[0] as i32 - right_margin_px[0] as i32).abs() < 45,
        "Left/right 9:16 padding margins should both show clean studio gradient without row shear: L={left_margin_px:?}, R={right_margin_px:?}"
    );
}

#[test]
fn generate_phase3_visual_qa_pngs_and_benchmark_gpu() {
    let src_w = 1920u32;
    let src_h = 1080u32;
    let source = build_synthetic_studio_ui_rgba(src_w, src_h);

    let qa_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("phase3_qa");

    // --- 1920x1080 Compositor ---
    let is_ci = std::env::var("CI").is_ok();
    let mut comp_hd = match HeadlessCompositor::new(1920, 1080) {
        Ok(c) => c,
        Err(e) if is_ci => {
            eprintln!("[skip] generate_phase3_visual_qa_pngs_and_benchmark_gpu: no wgpu adapter in CI ({e})");
            return;
        }
        Err(e) => panic!("init 1920x1080 wgpu compositor failed: {e}"),
    };
    let mut out_hd = Vec::new();

    // QA 01: Idle Framed (1920x1080, Obsidian Mist, crisp rounded corners, dual shadow, 1px rim, crisp cursor)
    let mut proj_idle = ProjectSettings {
        aspect_ratio: AspectRatio::Ratio16x9,
        background: BackgroundStyle::preset("obsidian_mist"),
        ..Default::default()
    };
    proj_idle.frame.padding = 0.065;
    proj_idle.frame.border_radius = 18.0;
    proj_idle.frame.shadow_intensity = 0.72;
    proj_idle.frame.inset_border_opacity = 0.18;

    let frame_idle = FrameState {
        t_sec: 0.5,
        camera_x: 0.5,
        camera_y: 0.5,
        camera_zoom: 1.0,
        cursor_x: 0.74,
        cursor_y: 0.29,
        cursor_scale: 1.0,
        cursor_tilt: 0.0,
        cursor_opacity: 1.0,
        cursor_kind: CursorKind::Arrow,
        ..Default::default()
    };

    let u_idle = CompositorUniforms::from_frame(1920, 1080, src_w, src_h, &frame_idle, &proj_idle);
    // Warm up pipeline once, then measure single-frame GPU render + readback time
    comp_hd
        .render_rgba_frame(&source, src_w, src_h, &u_idle, &mut out_hd)
        .expect("warmup render 01");
    let t_start = Instant::now();
    comp_hd
        .render_rgba_frame(&source, src_w, src_h, &u_idle, &mut out_hd)
        .expect("timed render 01");
    let frame_ms = t_start.elapsed().as_secs_f64() * 1000.0;

    let qa_01 = qa_dir.join("01_idle_framed.png");
    save_rgba_png(&qa_01, 1920, 1080, &out_hd);

    // QA 02: Mid-Zoom + Fast Pan/Zoom Velocity Motion Blur + Tilted Squished Cursor + Click Ripple
    let mut proj_blur = proj_idle.clone();
    proj_blur.motion.motion_blur_shutter = 0.75;

    let frame_blur = FrameState {
        t_sec: 1.85,
        camera_x: 0.72,
        camera_y: 0.30,
        camera_zoom: 2.15,
        camera_vx: 0.92,
        camera_vy: -0.22,
        camera_vzoom: 2.1,
        cursor_x: 0.74,
        cursor_y: 0.29,
        cursor_scale: 0.85,
        cursor_tilt: 0.18,
        cursor_opacity: 1.0,
        cursor_kind: CursorKind::Arrow,
        ripple_progress: 0.34,
        ripple_x: 0.74,
        ripple_y: 0.29,
        active_ripples: vec![ActiveRipple {
            x: 0.74,
            y: 0.29,
            progress: 0.34,
            button: MouseButton::Left,
        }],
        ..Default::default()
    };

    let u_blur = CompositorUniforms::from_frame(1920, 1080, src_w, src_h, &frame_blur, &proj_blur);
    comp_hd
        .render_rgba_frame(&source, src_w, src_h, &u_blur, &mut out_hd)
        .expect("render 02_zoom_motion_blur");

    let qa_02 = qa_dir.join("02_zoom_motion_blur.png");
    save_rgba_png(&qa_02, 1920, 1080, &out_hd);

    // QA 03: Vertical 9:16 Auto-Reframe (1080x1920, Midnight Slate)
    let mut comp_vert = HeadlessCompositor::new(1080, 1920).expect("init 1080x1920 wgpu compositor");
    let mut out_vert = Vec::new();
    let mut proj_vert = ProjectSettings {
        aspect_ratio: AspectRatio::Ratio9x16,
        background: BackgroundStyle::preset("midnight_slate"),
        ..Default::default()
    };
    proj_vert.frame.padding = 0.06;
    proj_vert.frame.border_radius = 20.0;
    proj_vert.frame.shadow_intensity = 0.72;
    proj_vert.frame.inset_border_opacity = 0.18;

    let frame_vert = FrameState {
        t_sec: 2.2,
        camera_x: 0.74,
        camera_y: 0.29,
        camera_zoom: 1.0,
        cursor_x: 0.74,
        cursor_y: 0.29,
        cursor_scale: 0.94,
        cursor_tilt: 0.06,
        cursor_opacity: 1.0,
        cursor_kind: CursorKind::Pointer,
        ripple_progress: 0.28,
        ripple_x: 0.74,
        ripple_y: 0.29,
        active_ripples: vec![ActiveRipple {
            x: 0.74,
            y: 0.29,
            progress: 0.28,
            button: MouseButton::Left,
        }],
        ..Default::default()
    };

    let u_vert =
        CompositorUniforms::from_frame(1080, 1920, src_w, src_h, &frame_vert, &proj_vert);
    comp_vert
        .render_rgba_frame(&source, src_w, src_h, &u_vert, &mut out_vert)
        .expect("render 03_vertical_9x16");

    let qa_03 = qa_dir.join("03_vertical_9x16.png");
    save_rgba_png(&qa_03, 1080, 1920, &out_vert);

    assert!(qa_01.is_file() && qa_02.is_file() && qa_03.is_file());

    println!("=== Silq Phase 3 GPU Compositor Verification Report ===");
    println!(
        "Active wgpu adapter     : {} ({})",
        comp_hd.adapter_name(),
        comp_hd.backend_name()
    );
    println!("1920x1080 render + read : {:.2} ms / frame", frame_ms);
    println!("QA PNG 01 (Idle Framed) : {}", qa_01.display());
    println!("QA PNG 02 (Zoom+Blur)   : {}", qa_02.display());
    println!("QA PNG 03 (9:16 Vert)   : {}", qa_03.display());
}

#[test]
fn keystroke_hud_overlay_composites_crisp_sapphire_pill() {
    let w = 1280u32;
    let h = 720u32;
    let mut frame = vec![0u8; (w as usize) * (h as usize) * 4];
    for px in frame.chunks_exact_mut(4) {
        px[0] = 20;
        px[1] = 24;
        px[2] = 32;
        px[3] = 255;
    }

    let ks = ActiveKeystroke {
        keys: vec!["Ctrl".to_string(), "Shift".to_string(), "P".to_string()],
        opacity: 1.0,
        scale: 1.0,
        progress: 0.35,
    };
    composite_keystroke_hud_rgba(&mut frame, w, h, &ks);

    // Bottom-center band must contain both Deep Navy pill pixels and bright Soft Sky vector glyphs
    let mut changed = 0usize;
    let mut bright_glyph_px = 0usize;
    for y in (h - 110)..(h - 20) {
        for x in (w / 2 - 220)..(w / 2 + 220) {
            let p = rgba_pixel(&frame, w, x, y);
            if p[0] != 20 || p[1] != 24 || p[2] != 32 {
                changed += 1;
            }
            if p[0] > 160 && p[1] > 170 && p[2] > 190 {
                bright_glyph_px += 1;
            }
        }
    }
    assert!(changed > 3_000, "Expected frosted HUD pill area, got {changed} changed pixels");
    assert!(
        bright_glyph_px > 120,
        "Expected crisp Soft Sky keycap glyph pixels, got {bright_glyph_px}"
    );
}
