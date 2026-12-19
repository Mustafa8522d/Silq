/// Supersampled high-DPI premultiplied linear RGBA8 vector cursor atlas.
///
/// Layout: `384 x 128` horizontal strip containing 3 tiles of `128 x 128`:
/// - Tile 0 (`Arrow`):    hotspot `(0.14, 0.10)`
/// - Tile 1 (`Pointer`):  hotspot `(0.36, 0.12)`
/// - Tile 2 (`TextBeam`): hotspot `(0.50, 0.50)`
///
/// Stored in premultiplied linear RGBA8 so hardware bilinear filtering produces
/// zero gray halo artifacts and exact mathematical parity across `wgpu` and WebGL2.
pub const CURSOR_ATLAS_TILE_SIZE: u32 = 128;
pub const CURSOR_ATLAS_TILES: u32 = 3;
pub const CURSOR_ATLAS_WIDTH: u32 = CURSOR_ATLAS_TILE_SIZE * CURSOR_ATLAS_TILES;
pub const CURSOR_ATLAS_HEIGHT: u32 = CURSOR_ATLAS_TILE_SIZE;

pub struct CursorAtlasData {
    pub width: u32,
    pub height: u32,
    pub rgba_premul_linear: Vec<u8>,
}

/// Generates the 3-tile supersampled (4x4 = 16x MSAA) high-DPI cursor atlas in pure Rust.
pub fn build_cursor_atlas_rgba() -> CursorAtlasData {
    let w = CURSOR_ATLAS_WIDTH as usize;
    let h = CURSOR_ATLAS_HEIGHT as usize;
    let tile = CURSOR_ATLAS_TILE_SIZE as usize;
    let mut pixels = vec![0u8; w * h * 4];

    const SUB: usize = 4;
    const INV_SAMPLES: f32 = 1.0 / ((SUB * SUB) as f32);

    for tile_idx in 0..3usize {
        for py in 0..tile {
            for px in 0..tile {
                let mut acc_r = 0.0_f32;
                let mut acc_g = 0.0_f32;
                let mut acc_b = 0.0_f32;
                let mut acc_a = 0.0_f32;

                for sy in 0..SUB {
                    for sx in 0..SUB {
                        let u = (px as f32 + (sx as f32 + 0.5) / SUB as f32) / tile as f32;
                        let v = (py as f32 + (sy as f32 + 0.5) / SUB as f32) / tile as f32;
                        let (r, g, b, a) = match tile_idx {
                            0 => eval_arrow_sample(u, v),
                            1 => eval_pointer_sample(u, v),
                            _ => eval_text_beam_sample(u, v),
                        };
                        acc_r += r;
                        acc_g += g;
                        acc_b += b;
                        acc_a += a;
                    }
                }

                let pr = (acc_r * INV_SAMPLES).clamp(0.0, 1.0);
                let pg = (acc_g * INV_SAMPLES).clamp(0.0, 1.0);
                let pb = (acc_b * INV_SAMPLES).clamp(0.0, 1.0);
                let pa = (acc_a * INV_SAMPLES).clamp(0.0, 1.0);

                let dst_x = tile_idx * tile + px;
                let idx = (py * w + dst_x) * 4;
                pixels[idx] = (pr * 255.0).round() as u8;
                pixels[idx + 1] = (pg * 255.0).round() as u8;
                pixels[idx + 2] = (pb * 255.0).round() as u8;
                pixels[idx + 3] = (pa * 255.0).round() as u8;
            }
        }
    }

    CursorAtlasData {
        width: CURSOR_ATLAS_WIDTH,
        height: CURSOR_ATLAS_HEIGHT,
        rgba_premul_linear: pixels,
    }
}

/// Evaluates classic sleek studio arrow cursor (black fill, crisp white rim, soft drop shadow).
/// Hotspot is at exact tip `(0.14, 0.10)`.
fn eval_arrow_sample(u: f32, v: f32) -> (f32, f32, f32, f32) {
    const VERTS: [(f32, f32); 7] = [
        (0.14, 0.10), // tip (hotspot)
        (0.14, 0.78), // left spine
        (0.30, 0.63), // inner left notch
        (0.42, 0.86), // tail bottom-left
        (0.51, 0.81), // tail bottom-right
        (0.39, 0.59), // inner right notch
        (0.62, 0.59), // right wing tip
    ];

    let d = sd_polygon((u, v), &VERTS);
    let d_shadow = sd_polygon((u - 0.018, v - 0.038), &VERTS);
    shade_cursor_sdf(d, d_shadow, 0.036, 0.055)
}

/// Evaluates sleek pointing-hand cursor. Hotspot at index fingertip `(0.36, 0.12)`.
fn eval_pointer_sample(u: f32, v: f32) -> (f32, f32, f32, f32) {
    let sdf = |x: f32, y: f32| -> f32 {
        let index = sd_capsule((x, y), (0.36, 0.16), (0.36, 0.52), 0.052);
        let middle = sd_capsule((x, y), (0.475, 0.34), (0.475, 0.54), 0.049);
        let ring = sd_capsule((x, y), (0.585, 0.38), (0.585, 0.56), 0.047);
        let pinky = sd_capsule((x, y), (0.690, 0.44), (0.690, 0.60), 0.044);
        let thumb = sd_capsule((x, y), (0.20, 0.47), (0.33, 0.63), 0.050);
        let palm = sd_rounded_box((x - 0.485, y - 0.65), (0.215, 0.155), 0.11);

        let f1 = smin(index, middle, 0.025);
        let f2 = smin(ring, pinky, 0.025);
        let fingers = smin(f1, f2, 0.025);
        let with_palm = smin(fingers, palm, 0.035);
        smin(with_palm, thumb, 0.035)
    };

    let d = sdf(u, v);
    let d_shadow = sdf(u - 0.018, v - 0.038);
    shade_cursor_sdf(d, d_shadow, 0.032, 0.055)
}

/// Evaluates precision Text I-Beam cursor. Hotspot at center `(0.50, 0.50)`.
fn eval_text_beam_sample(u: f32, v: f32) -> (f32, f32, f32, f32) {
    let sdf = |x: f32, y: f32| -> f32 {
        let stem = sd_capsule((x, y), (0.50, 0.18), (0.50, 0.82), 0.024);
        let top_bar = sd_capsule((x, y), (0.37, 0.16), (0.63, 0.16), 0.022);
        let bot_bar = sd_capsule((x, y), (0.37, 0.84), (0.63, 0.84), 0.022);
        stem.min(top_bar).min(bot_bar)
    };

    let d = sdf(u, v);
    let d_shadow = sdf(u - 0.014, v - 0.030);
    shade_cursor_sdf(d, d_shadow, 0.024, 0.048)
}

/// Shades cursor fill (`#0C0D10`), crisp white outline (`#FFFFFF`), and soft studio drop shadow
/// in premultiplied linear RGBA.
fn shade_cursor_sdf(d: f32, d_shadow: f32, stroke_w: f32, shadow_sigma: f32) -> (f32, f32, f32, f32) {
    let aa = 0.0045_f32;

    // Soft drop shadow underneath outline
    let shadow_dist = (d_shadow - stroke_w).max(0.0);
    let shadow_a = (-(shadow_dist / shadow_sigma).powf(1.6)).exp() * 0.42;

    // White outline mask covers d <= stroke_w
    let outline_a = 1.0 - smoothstep(stroke_w - aa, stroke_w + aa, d);
    // Obsidian dark interior fill covers d <= 0.0
    let fill_a = 1.0 - smoothstep(-aa, aa, d);

    // Body premultiplied color (white outline with deep charcoal interior)
    let fill_lin = 0.008_f32; // deep neutral #0E0F12 in linear
    let white_lin = 0.98_f32;

    let body_c = white_lin * (1.0 - fill_a) + fill_lin * fill_a;
    let body_r = body_c * outline_a;
    let body_g = body_c * outline_a;
    let body_b = body_c * outline_a;

    // Shadow is dark cool tint (0.005, 0.007, 0.012) premultiplied
    let sh_r = 0.005 * shadow_a;
    let sh_g = 0.007 * shadow_a;
    let sh_b = 0.012 * shadow_a;

    // Porter-Duff Over: body over shadow
    let inv = 1.0 - outline_a;
    let out_r = body_r + sh_r * inv;
    let out_g = body_g + sh_g * inv;
    let out_b = body_b + sh_b * inv;
    let out_a = outline_a + shadow_a * inv;
    (out_r, out_g, out_b, out_a)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn sd_capsule(p: (f32, f32), a: (f32, f32), b: (f32, f32), r: f32) -> f32 {
    let pax = p.0 - a.0;
    let pay = p.1 - a.1;
    let bax = b.0 - a.0;
    let bay = b.1 - a.1;
    let denom = (bax * bax + bay * bay).max(1e-8);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h) - r
}

fn sd_rounded_box(p: (f32, f32), b: (f32, f32), r: f32) -> f32 {
    let qx = p.0.abs() - b.0 + r;
    let qy = p.1.abs() - b.1 + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Exact signed distance to a simple closed 2D polygon (negative inside, positive outside).
fn sd_polygon(p: (f32, f32), verts: &[(f32, f32)]) -> f32 {
    let n = verts.len();
    let mut d = (p.0 - verts[0].0).powi(2) + (p.1 - verts[0].1).powi(2);
    let mut sign = 1.0_f32;

    let mut j = n - 1;
    for i in 0..n {
        let vi = verts[i];
        let vj = verts[j];
        let ex = vj.0 - vi.0;
        let ey = vj.1 - vi.1;
        let wx = p.0 - vi.0;
        let wy = p.1 - vi.1;
        let denom = (ex * ex + ey * ey).max(1e-8);
        let t = ((wx * ex + wy * ey) / denom).clamp(0.0, 1.0);
        let bx = wx - ex * t;
        let by = wy - ey * t;
        d = d.min(bx * bx + by * by);

        let c1 = p.1 >= vi.1;
        let c2 = p.1 < vj.1;
        let c3 = ex * wy > ey * wx;
        if (c1 && c2 && c3) || (!c1 && !c2 && !c3) {
            sign = -sign;
        }
        j = i;
    }

    sign * d.sqrt()
}
