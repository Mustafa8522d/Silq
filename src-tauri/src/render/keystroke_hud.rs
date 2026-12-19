use crate::project::schema::ActiveKeystroke;

/// Composites the Quiet-Luxury Sapphire & Silver frosted glass Keystroke Shortcut HUD pill
/// (e.g. `Ctrl + Shift + P`) directly onto a tightly-packed `RGBA8` sRGB export frame
/// anchored cleanly at bottom-center — matching the live WebGL/DOM studio preview 1:1.
pub fn composite_keystroke_hud_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    ks: &ActiveKeystroke,
) {
    if ks.keys.is_empty() || ks.opacity <= 0.005 || width < 64 || height < 64 {
        return;
    }

    let w = width as usize;
    let h = height as usize;
    if rgba.len() < w * h * 4 {
        return;
    }

    let min_dim = (width.min(height)) as f32;
    let scale = (min_dim / 1080.0).clamp(0.35, 2.5) * (ks.scale as f32).clamp(0.85, 1.08);
    let opacity = (ks.opacity as f32).clamp(0.0, 1.0);

    // Visual metrics matching Quiet-Luxury Sapphire & Silver keycap HUD
    let glyph_h = 15.0 * scale;
    let glyph_w = 9.2 * scale;
    let glyph_gap = 2.6 * scale;
    let stroke_r = (1.15 * scale).max(0.75);

    let key_pad_x = 13.0 * scale;
    let key_h = 34.0 * scale;
    let key_r = 8.0 * scale;
    let plus_w = 20.0 * scale;

    let pad_x = 12.0 * scale;
    let pad_y = 9.0 * scale;
    let outer_h = key_h + pad_y * 2.0;
    let outer_r = 14.0 * scale;

    // Measure every keycap chip
    let labels: Vec<String> = ks.keys.iter().map(|k| format_key_label(k)).collect();
    let chip_widths: Vec<f32> = labels
        .iter()
        .map(|lbl| {
            let chars = lbl.chars().count().max(1) as f32;
            let text_w = chars * glyph_w + (chars - 1.0).max(0.0) * glyph_gap;
            (text_w + key_pad_x * 2.0).max(key_h * 0.95)
        })
        .collect();

    let chips_total: f32 = chip_widths.iter().sum::<f32>()
        + (labels.len().saturating_sub(1) as f32) * plus_w;
    let outer_w = (chips_total + pad_x * 2.0).min(width as f32 * 0.90);

    // Anchor bottom-center cleanly above the bottom edge
    let cx = width as f32 * 0.5;
    let cy = height as f32 - (54.0 * (min_dim / 1080.0).clamp(0.45, 2.5)) - outer_h * 0.5;
    let half_w = outer_w * 0.5;
    let half_h = outer_h * 0.5;

    // 1. Render outer frosted glass pill + ambient drop shadow + 1px specular top rim
    let shadow_margin = 28.0 * scale;
    let x0 = ((cx - half_w - shadow_margin).floor().max(0.0)) as usize;
    let x1 = ((cx + half_w + shadow_margin).ceil().min(width as f32)) as usize;
    let y0 = ((cy - half_h - shadow_margin * 0.6).floor().max(0.0)) as usize;
    let y1 = ((cy + half_h + shadow_margin * 1.4).ceil().min(height as f32)) as usize;

    // Palette sRGB values (#0A1631 Deep Navy, #1B3A73 Sapphire tint, #D8E2F0 Soft Sky)
    let navy = [10.0_f32 / 255.0, 22.0 / 255.0, 49.0 / 255.0];
    let shadow_col = [2.0_f32 / 255.0, 6.0 / 255.0, 16.0 / 255.0];
    let sky = [216.0_f32 / 255.0, 226.0 / 255.0, 240.0 / 255.0];

    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let dx = fx - cx;
            let dy = fy - cy;

            let d_outer = sd_rounded_box(dx, dy, half_w, half_h, outer_r);
            let pill_a = (1.0 - smoothstep(-0.75, 0.75, d_outer)) * opacity;

            // Soft ambient drop shadow underneath the pill
            if pill_a < 0.999 {
                let d_sh = sd_rounded_box(dx, dy - 7.0 * scale, half_w, half_h, outer_r);
                let sh_a =
                    (-((d_sh.max(0.0)) / (16.0 * scale)).powf(1.5)).exp() * 0.52 * opacity * (1.0 - pill_a);
                if sh_a > 0.002 {
                    blend_srgb_pixel(rgba, w, px, py, shadow_col, sh_a);
                }
            }

            if pill_a > 0.002 {
                // Deep Navy frosted body (92% opacity when fully visible)
                let body_a = pill_a * 0.92;
                blend_srgb_pixel(rgba, w, px, py, navy, body_a);

                // Subtle 1px structural border + brighter top-edge specular light catch
                let rim = smoothstep(-1.75, -0.35, d_outer) * pill_a;
                if rim > 0.002 {
                    let top_factor = ((1.0 - (dy + half_h) / outer_h).clamp(0.0, 1.0)).powf(1.5);
                    let border_a = rim * (0.14 + 0.16 * top_factor);
                    blend_srgb_pixel(rgba, w, px, py, sky, border_a);
                }
            }
        }
    }

    // 2. Render each rounded keycap chip + crisp anti-aliased vector strokes + '+' separators
    let chip_fill = [15.0_f32 / 255.0, 31.0 / 255.0, 66.0 / 255.0]; // #0F1F42
    let silver = [185.0_f32 / 255.0, 191.0 / 255.0, 203.0 / 255.0]; // #B9BFCB
    let mut cursor_x = cx - chips_total * 0.5;

    for (idx, (lbl, &chip_w)) in labels.iter().zip(chip_widths.iter()).enumerate() {
        let chip_cx = cursor_x + chip_w * 0.5;
        let chip_cy = cy;
        let chip_hw = chip_w * 0.5;
        let chip_hh = key_h * 0.5;

        // Draw keycap rounded rect
        let cx0 = ((chip_cx - chip_hw - 2.0).floor().max(0.0)) as usize;
        let cx1 = ((chip_cx + chip_hw + 2.0).ceil().min(width as f32)) as usize;
        let cy0 = ((chip_cy - chip_hh - 2.0).floor().max(0.0)) as usize;
        let cy1 = ((chip_cy + chip_hh + 2.0).ceil().min(height as f32)) as usize;

        for py in cy0..cy1 {
            let fy = py as f32 + 0.5;
            for px in cx0..cx1 {
                let fx = px as f32 + 0.5;
                let dx = fx - chip_cx;
                let dy = fy - chip_cy;
                let d = sd_rounded_box(dx, dy, chip_hw, chip_hh, key_r);
                let a = (1.0 - smoothstep(-0.65, 0.65, d)) * opacity;
                if a > 0.002 {
                    blend_srgb_pixel(rgba, w, px, py, chip_fill, a * 0.96);
                    let border = smoothstep(-1.5, -0.3, d) * a;
                    if border > 0.002 {
                        let top_glow = (1.0 - (dy + chip_hh) / key_h).clamp(0.0, 1.0);
                        blend_srgb_pixel(rgba, w, px, py, sky, border * (0.14 + 0.14 * top_glow));
                    }
                }
            }
        }

        // Draw vector stroke label inside chip
        let chars: Vec<char> = lbl.chars().collect();
        let text_w =
            chars.len() as f32 * glyph_w + (chars.len().saturating_sub(1) as f32) * glyph_gap;
        let mut gx = chip_cx - text_w * 0.5;
        let gy = chip_cy - glyph_h * 0.5;

        for ch in chars {
            draw_vector_glyph(
                rgba,
                width,
                height,
                ch,
                gx,
                gy,
                glyph_w,
                glyph_h,
                stroke_r,
                sky,
                opacity,
            );
            gx += glyph_w + glyph_gap;
        }

        cursor_x += chip_w;

        // Draw subtle '+' separator between keys
        if idx + 1 < labels.len() {
            let plus_cx = cursor_x + plus_w * 0.5;
            let arm = 4.2 * scale;
            draw_capsule_segment(
                rgba,
                width,
                height,
                plus_cx - arm,
                cy,
                plus_cx + arm,
                cy,
                stroke_r * 0.85,
                silver,
                opacity * 0.65,
            );
            draw_capsule_segment(
                rgba,
                width,
                height,
                plus_cx,
                cy - arm,
                plus_cx,
                cy + arm,
                stroke_r * 0.85,
                silver,
                opacity * 0.65,
            );
            cursor_x += plus_w;
        }
    }
}

fn format_key_label(raw: &str) -> String {
    match raw {
        "Backspace" => "BKSP".to_string(),
        "Delete" => "DEL".to_string(),
        "Insert" => "INS".to_string(),
        "PageUp" => "PGUP".to_string(),
        "PageDown" => "PGDN".to_string(),
        "Space" => "SPACE".to_string(),
        other => other.to_uppercase(),
    }
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let rad = r.min(hx.min(hy));
    let qx = px.abs() - hx + rad;
    let qy = py.abs() - hy + rad;
    let out = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    out + inside - rad
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn blend_srgb_pixel(rgba: &mut [u8], stride_px: usize, x: usize, y: usize, col: [f32; 3], a: f32) {
    let idx = (y * stride_px + x) * 4;
    let inv = 1.0 - a;
    for c in 0..3 {
        let dst = rgba[idx + c] as f32 / 255.0;
        let out = (col[c] * a + dst * inv).clamp(0.0, 1.0);
        rgba[idx + c] = (out * 255.0 + 0.5) as u8;
    }
    let dst_a = rgba[idx + 3] as f32 / 255.0;
    let out_a = (a + dst_a * inv).clamp(0.0, 1.0);
    rgba[idx + 3] = (out_a * 255.0 + 0.5) as u8;
}

#[allow(clippy::too_many_arguments)]
fn draw_capsule_segment(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    col: [f32; 3],
    opacity: f32,
) {
    let pad = radius + 1.5;
    let min_x = (x0.min(x1) - pad).floor().max(0.0) as usize;
    let max_x = (x0.max(x1) + pad).ceil().min(width as f32) as usize;
    let min_y = (y0.min(y1) - pad).floor().max(0.0) as usize;
    let max_y = (y0.max(y1) + pad).ceil().min(height as f32) as usize;

    let vx = x1 - x0;
    let vy = y1 - y0;
    let len_sq = vx * vx + vy * vy;
    let stride = width as usize;

    for py in min_y..max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..max_x {
            let fx = px as f32 + 0.5;
            let t = if len_sq > 1e-6 {
                (((fx - x0) * vx + (fy - y0) * vy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dist = (fx - (x0 + vx * t)).hypot(fy - (y0 + vy * t)) - radius;
            let cov = (1.0 - smoothstep(-0.65, 0.65, dist)) * opacity;
            if cov > 0.002 {
                blend_srgb_pixel(rgba, stride, px, py, col, cov);
            }
        }
    }
}

/// Clean geometric sans vector stroke definitions in normalized `[0..1] x [0..1]` cell space.
fn glyph_segments(ch: char) -> &'static [(f32, f32, f32, f32)] {
    match ch.to_ascii_uppercase() {
        'A' => &[
            (0.08, 1.0, 0.5, 0.0),
            (0.5, 0.0, 0.92, 1.0),
            (0.22, 0.68, 0.78, 0.68),
        ],
        'B' => &[
            (0.12, 0.0, 0.12, 1.0),
            (0.12, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.86, 0.14),
            (0.86, 0.14, 0.86, 0.34),
            (0.86, 0.34, 0.72, 0.48),
            (0.12, 0.48, 0.76, 0.48),
            (0.76, 0.48, 0.90, 0.62),
            (0.90, 0.62, 0.90, 0.86),
            (0.90, 0.86, 0.74, 1.0),
            (0.74, 1.0, 0.12, 1.0),
        ],
        'C' => &[
            (0.88, 0.18, 0.70, 0.0),
            (0.70, 0.0, 0.30, 0.0),
            (0.30, 0.0, 0.12, 0.18),
            (0.12, 0.18, 0.12, 0.82),
            (0.12, 0.82, 0.30, 1.0),
            (0.30, 1.0, 0.70, 1.0),
            (0.70, 1.0, 0.88, 0.82),
        ],
        'D' => &[
            (0.12, 0.0, 0.12, 1.0),
            (0.12, 0.0, 0.64, 0.0),
            (0.64, 0.0, 0.88, 0.22),
            (0.88, 0.22, 0.88, 0.78),
            (0.88, 0.78, 0.64, 1.0),
            (0.64, 1.0, 0.12, 1.0),
        ],
        'E' => &[
            (0.86, 0.0, 0.14, 0.0),
            (0.14, 0.0, 0.14, 1.0),
            (0.14, 1.0, 0.86, 1.0),
            (0.14, 0.48, 0.74, 0.48),
        ],
        'F' => &[
            (0.86, 0.0, 0.14, 0.0),
            (0.14, 0.0, 0.14, 1.0),
            (0.14, 0.48, 0.74, 0.48),
        ],
        'G' => &[
            (0.88, 0.18, 0.70, 0.0),
            (0.70, 0.0, 0.30, 0.0),
            (0.30, 0.0, 0.12, 0.18),
            (0.12, 0.18, 0.12, 0.82),
            (0.12, 0.82, 0.30, 1.0),
            (0.30, 1.0, 0.72, 1.0),
            (0.72, 1.0, 0.88, 0.82),
            (0.88, 0.82, 0.88, 0.54),
            (0.88, 0.54, 0.54, 0.54),
        ],
        'H' => &[
            (0.14, 0.0, 0.14, 1.0),
            (0.86, 0.0, 0.86, 1.0),
            (0.14, 0.48, 0.86, 0.48),
        ],
        'I' => &[
            (0.24, 0.0, 0.76, 0.0),
            (0.50, 0.0, 0.50, 1.0),
            (0.24, 1.0, 0.76, 1.0),
        ],
        'J' => &[
            (0.28, 0.0, 0.82, 0.0),
            (0.68, 0.0, 0.68, 0.80),
            (0.68, 0.80, 0.50, 1.0),
            (0.50, 1.0, 0.28, 1.0),
            (0.28, 1.0, 0.12, 0.82),
        ],
        'K' => &[
            (0.14, 0.0, 0.14, 1.0),
            (0.86, 0.0, 0.16, 0.54),
            (0.38, 0.38, 0.88, 1.0),
        ],
        'L' => &[(0.16, 0.0, 0.16, 1.0), (0.16, 1.0, 0.86, 1.0)],
        'M' => &[
            (0.08, 1.0, 0.08, 0.0),
            (0.08, 0.0, 0.50, 0.58),
            (0.50, 0.58, 0.92, 0.0),
            (0.92, 0.0, 0.92, 1.0),
        ],
        'N' => &[
            (0.14, 1.0, 0.14, 0.0),
            (0.14, 0.0, 0.86, 1.0),
            (0.86, 1.0, 0.86, 0.0),
        ],
        'O' => &[
            (0.30, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.88, 0.18),
            (0.88, 0.18, 0.88, 0.82),
            (0.88, 0.82, 0.70, 1.0),
            (0.70, 1.0, 0.30, 1.0),
            (0.30, 1.0, 0.12, 0.82),
            (0.12, 0.82, 0.12, 0.18),
            (0.12, 0.18, 0.30, 0.0),
        ],
        'P' => &[
            (0.14, 1.0, 0.14, 0.0),
            (0.14, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.88, 0.15),
            (0.88, 0.15, 0.88, 0.38),
            (0.88, 0.38, 0.72, 0.53),
            (0.72, 0.53, 0.14, 0.53),
        ],
        'Q' => &[
            (0.30, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.88, 0.18),
            (0.88, 0.18, 0.88, 0.80),
            (0.88, 0.80, 0.70, 0.96),
            (0.70, 0.96, 0.30, 0.96),
            (0.30, 0.96, 0.12, 0.80),
            (0.12, 0.80, 0.12, 0.18),
            (0.12, 0.18, 0.30, 0.0),
            (0.58, 0.72, 0.94, 1.04),
        ],
        'R' => &[
            (0.14, 1.0, 0.14, 0.0),
            (0.14, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.88, 0.15),
            (0.88, 0.15, 0.88, 0.38),
            (0.88, 0.38, 0.72, 0.52),
            (0.72, 0.52, 0.14, 0.52),
            (0.54, 0.52, 0.88, 1.0),
        ],
        'S' => &[
            (0.86, 0.16, 0.70, 0.0),
            (0.70, 0.0, 0.28, 0.0),
            (0.28, 0.0, 0.14, 0.16),
            (0.14, 0.16, 0.14, 0.34),
            (0.14, 0.34, 0.28, 0.46),
            (0.28, 0.46, 0.72, 0.54),
            (0.72, 0.54, 0.88, 0.68),
            (0.88, 0.68, 0.88, 0.84),
            (0.88, 0.84, 0.72, 1.0),
            (0.72, 1.0, 0.28, 1.0),
            (0.28, 1.0, 0.12, 0.84),
        ],
        'T' => &[(0.08, 0.0, 0.92, 0.0), (0.50, 0.0, 0.50, 1.0)],
        'U' => &[
            (0.14, 0.0, 0.14, 0.80),
            (0.14, 0.80, 0.32, 1.0),
            (0.32, 1.0, 0.68, 1.0),
            (0.68, 1.0, 0.86, 0.80),
            (0.86, 0.80, 0.86, 0.0),
        ],
        'V' => &[(0.10, 0.0, 0.50, 1.0), (0.50, 1.0, 0.90, 0.0)],
        'W' => &[
            (0.06, 0.0, 0.26, 1.0),
            (0.26, 1.0, 0.50, 0.38),
            (0.50, 0.38, 0.74, 1.0),
            (0.74, 1.0, 0.94, 0.0),
        ],
        'X' => &[(0.12, 0.0, 0.88, 1.0), (0.88, 0.0, 0.12, 1.0)],
        'Y' => &[
            (0.10, 0.0, 0.50, 0.52),
            (0.90, 0.0, 0.50, 0.52),
            (0.50, 0.52, 0.50, 1.0),
        ],
        'Z' => &[
            (0.12, 0.0, 0.88, 0.0),
            (0.88, 0.0, 0.12, 1.0),
            (0.12, 1.0, 0.88, 1.0),
        ],
        '0' => &[
            (0.30, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.86, 0.18),
            (0.86, 0.18, 0.86, 0.82),
            (0.86, 0.82, 0.70, 1.0),
            (0.70, 1.0, 0.30, 1.0),
            (0.30, 1.0, 0.14, 0.82),
            (0.14, 0.82, 0.14, 0.18),
            (0.14, 0.18, 0.30, 0.0),
            (0.24, 0.82, 0.76, 0.18),
        ],
        '1' => &[
            (0.24, 0.22, 0.52, 0.0),
            (0.52, 0.0, 0.52, 1.0),
            (0.22, 1.0, 0.80, 1.0),
        ],
        '2' => &[
            (0.14, 0.22, 0.32, 0.0),
            (0.32, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.86, 0.18),
            (0.86, 0.18, 0.86, 0.36),
            (0.86, 0.36, 0.14, 1.0),
            (0.14, 1.0, 0.88, 1.0),
        ],
        '3' => &[
            (0.16, 0.14, 0.32, 0.0),
            (0.32, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.86, 0.16),
            (0.86, 0.16, 0.86, 0.34),
            (0.86, 0.34, 0.68, 0.48),
            (0.42, 0.48, 0.68, 0.48),
            (0.68, 0.48, 0.88, 0.64),
            (0.88, 0.64, 0.88, 0.84),
            (0.88, 0.84, 0.70, 1.0),
            (0.70, 1.0, 0.30, 1.0),
            (0.30, 1.0, 0.14, 0.86),
        ],
        '4' => &[
            (0.70, 1.0, 0.70, 0.0),
            (0.70, 0.0, 0.12, 0.68),
            (0.12, 0.68, 0.90, 0.68),
        ],
        '5' => &[
            (0.84, 0.0, 0.18, 0.0),
            (0.18, 0.0, 0.14, 0.46),
            (0.14, 0.46, 0.68, 0.46),
            (0.68, 0.46, 0.86, 0.62),
            (0.86, 0.62, 0.86, 0.84),
            (0.86, 0.84, 0.70, 1.0),
            (0.70, 1.0, 0.28, 1.0),
            (0.28, 1.0, 0.14, 0.86),
        ],
        '6' => &[
            (0.80, 0.12, 0.64, 0.0),
            (0.64, 0.0, 0.32, 0.0),
            (0.32, 0.0, 0.14, 0.22),
            (0.14, 0.22, 0.14, 0.82),
            (0.14, 0.82, 0.32, 1.0),
            (0.32, 1.0, 0.70, 1.0),
            (0.70, 1.0, 0.86, 0.82),
            (0.86, 0.82, 0.86, 0.60),
            (0.86, 0.60, 0.70, 0.46),
            (0.70, 0.46, 0.14, 0.46),
        ],
        '7' => &[(0.12, 0.0, 0.88, 0.0), (0.88, 0.0, 0.38, 1.0)],
        '8' => &[
            (0.30, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.84, 0.14),
            (0.84, 0.14, 0.84, 0.34),
            (0.84, 0.34, 0.70, 0.48),
            (0.70, 0.48, 0.30, 0.48),
            (0.30, 0.48, 0.16, 0.34),
            (0.16, 0.34, 0.16, 0.14),
            (0.16, 0.14, 0.30, 0.0),
            (0.70, 0.48, 0.88, 0.64),
            (0.88, 0.64, 0.88, 0.84),
            (0.88, 0.84, 0.70, 1.0),
            (0.70, 1.0, 0.30, 1.0),
            (0.30, 1.0, 0.12, 0.84),
            (0.12, 0.84, 0.12, 0.64),
            (0.12, 0.64, 0.30, 0.48),
        ],
        '9' => &[
            (0.20, 0.88, 0.36, 1.0),
            (0.36, 1.0, 0.68, 1.0),
            (0.68, 1.0, 0.86, 0.78),
            (0.86, 0.78, 0.86, 0.18),
            (0.86, 0.18, 0.68, 0.0),
            (0.68, 0.0, 0.30, 0.0),
            (0.30, 0.0, 0.14, 0.18),
            (0.14, 0.18, 0.14, 0.40),
            (0.14, 0.40, 0.30, 0.54),
            (0.30, 0.54, 0.86, 0.54),
        ],
        '/' => &[(0.80, 0.0, 0.20, 1.0)],
        '\\' => &[(0.20, 0.0, 0.80, 1.0)],
        '-' => &[(0.18, 0.52, 0.82, 0.52)],
        '=' => &[(0.18, 0.36, 0.82, 0.36), (0.18, 0.68, 0.82, 0.68)],
        '[' => &[
            (0.66, 0.0, 0.30, 0.0),
            (0.30, 0.0, 0.30, 1.0),
            (0.30, 1.0, 0.66, 1.0),
        ],
        ']' => &[
            (0.34, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.70, 1.0),
            (0.70, 1.0, 0.34, 1.0),
        ],
        '.' => &[(0.48, 0.90, 0.52, 0.94)],
        ',' => &[(0.52, 0.82, 0.42, 1.06)],
        ';' => &[(0.50, 0.34, 0.50, 0.38), (0.52, 0.78, 0.42, 1.02)],
        '\'' => &[(0.50, 0.04, 0.46, 0.30)],
        '`' => &[(0.38, 0.04, 0.62, 0.26)],
        _ => &[(0.25, 0.50, 0.75, 0.50)],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_vector_glyph(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    ch: char,
    gx: f32,
    gy: f32,
    gw: f32,
    gh: f32,
    stroke_r: f32,
    col: [f32; 3],
    opacity: f32,
) {
    for &(ax, ay, bx, by) in glyph_segments(ch) {
        draw_capsule_segment(
            rgba,
            width,
            height,
            gx + ax * gw,
            gy + ay * gh,
            gx + bx * gw,
            gy + by * gh,
            stroke_r,
            col,
            opacity,
        );
    }
}
