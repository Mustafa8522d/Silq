// Silq Unified GPU Compositor Shader (WGSL)
// Exact 1:1 math parity with `src/webgl/composite.frag.glsl`.
// All color blending, motion blur, shadows, and cursor compositing operate in Linear RGB;
// final output applies exact sRGB transfer + Interleaved Gradient Noise (IGN) dithering.

struct CompositorUniforms {
    // [output_w, output_h, source_w, source_h]
    resolution: vec4<f32>,
    // [camera_x, camera_y, camera_zoom, motion_blur_shutter]
    camera: vec4<f32>,
    // [camera_vx, camera_vy, camera_vzoom, time_sec]
    camera_vel: vec4<f32>,
    // [padding_frac, border_radius_px_at_1080p, shadow_intensity, shadow_spread]
    frame_style: vec4<f32>,
    // [inset_border_opacity, bg_kind (0=mesh,1=solid,2=transparent), bg_angle_rad, bg_noise]
    style_flags: vec4<f32>,
    // sRGB background control colors 0..3
    bg_color0: vec4<f32>,
    bg_color1: vec4<f32>,
    bg_color2: vec4<f32>,
    bg_color3: vec4<f32>,
    // [cursor_x, cursor_y, cursor_scale, cursor_tilt_rad]
    cursor_pose: vec4<f32>,
    // [cursor_opacity, cursor_size, cursor_kind_idx, cursor_style_idx]
    cursor_meta: vec4<f32>,
    // Click ripple sRGB RGBA
    ripple_color: vec4<f32>,
    // Up to 4 simultaneous click ripples: [x, y, progress, active_flag]
    ripples: array<vec4<f32>, 4>,
};

@group(0) @binding(0) var<uniform> u: CompositorUniforms;
@group(0) @binding(1) var source_tex: texture_2d<f32>;
@group(0) @binding(2) var cursor_atlas_tex: texture_2d<f32>;
@group(0) @binding(3) var linear_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    // Fullscreen triangle covering clip space with top-left UV (0, 0)
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

// --- Exact IEC 61966-2-1 sRGB / Linear Transfer ---

fn srgb_channel_to_linear(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.04045) {
        return clamped / 12.92;
    }
    return pow((clamped + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_channel_to_linear(rgb.r),
        srgb_channel_to_linear(rgb.g),
        srgb_channel_to_linear(rgb.b),
    );
}

fn linear_channel_to_srgb(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.0031308) {
        return clamped * 12.92;
    }
    return 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
}

fn linear_to_srgb(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        linear_channel_to_srgb(rgb.r),
        linear_channel_to_srgb(rgb.g),
        linear_channel_to_srgb(rgb.b),
    );
}

// --- Interleaved Gradient Noise (Jimenez, 2014) ---
fn ign(pixel: vec2<f32>) -> f32 {
    let magic = vec3<f32>(0.06711056, 0.00583715, 52.9829189);
    return fract(magic.z * fract(dot(pixel, magic.xy)));
}

// --- Analytic Rounded Box SDF ---
fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// --- Studio Anti-Slop Mesh Gradient Background (Linear RGB + Alpha) ---
fn eval_background(uv: vec2<f32>) -> vec4<f32> {
    let bg_kind = u.style_flags.y;
    if (bg_kind > 1.5) {
        // Transparent background
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let c0 = srgb_to_linear(u.bg_color0.rgb);
    if (bg_kind > 0.5) {
        // Solid matte studio surface
        return vec4<f32>(c0, 1.0);
    }

    let c1 = srgb_to_linear(u.bg_color1.rgb);
    let c2 = srgb_to_linear(u.bg_color2.rgb);
    let c3 = srgb_to_linear(u.bg_color3.rgb);

    // Rotate UV gently by preset angle so gradients flow organically
    let angle = u.style_flags.z;
    let ca = cos(angle);
    let sa = sin(angle);
    let centered = uv - vec2<f32>(0.5);
    let rot = vec2<f32>(
        centered.x * ca - centered.y * sa,
        centered.x * sa + centered.y * ca,
    );

    // 4 smooth radial studio light anchors (no harsh stripes)
    let p0 = vec2<f32>(-0.42, -0.38);
    let p1 = vec2<f32>(0.44, -0.28);
    let p2 = vec2<f32>(-0.34, 0.44);
    let p3 = vec2<f32>(0.38, 0.40);

    let w0 = exp(-dot(rot - p0, rot - p0) * 2.2);
    let w1 = exp(-dot(rot - p1, rot - p1) * 2.0);
    let w2 = exp(-dot(rot - p2, rot - p2) * 2.3);
    let w3 = exp(-dot(rot - p3, rot - p3) * 1.9);
    let wsum = max(w0 + w1 + w2 + w3, 1e-5);

    var col = (c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3) / wsum;

    // Subtle studio center-lift & edge vignette
    let dist_center = length(centered * vec2<f32>(1.15, 1.0));
    let vignette = mix(1.03, 0.91, smoothstep(0.15, 0.88, dist_center));
    col = col * vignette;

    return vec4<f32>(col, 1.0);
}

// --- Directional + Radial Velocity Motion Blur with Strict Sharpness Gate ---
fn sample_source_with_motion_blur(
    src_uv: vec2<f32>,
    pivot_vid: vec2<f32>,
    zoom: f32,
    card_size: vec2<f32>,
    frag_px: vec2<f32>,
) -> vec3<f32> {
    let shutter = u.camera.w;
    if (shutter <= 0.001) {
        let s = textureSampleLevel(source_tex, linear_sampler, clamp(src_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
        return srgb_to_linear(s);
    }

    let dt_shutter = shutter / 60.0;
    let pan_uv_vel = u.camera_vel.xy * dt_shutter;
    let radial_uv_vel = -(u.camera_vel.z / max(zoom, 1.0)) * (src_uv - pivot_vid) * dt_shutter;
    let vel_uv = pan_uv_vel + radial_uv_vel;

    // Convert source-UV motion delta to screen pixels for sharpness gate & clamp
    let px_vel = vel_uv * card_size * zoom;
    let speed_px = length(px_vel);

    // Strict Sharpness Gate: static & near-static pixels take 1 razor-sharp tap
    if (speed_px < 0.75) {
        let s = textureSampleLevel(source_tex, linear_sampler, clamp(src_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
        return srgb_to_linear(s);
    }

    let max_blur_px = 28.0;
    let clamp_scale = min(speed_px, max_blur_px) / speed_px;
    let blur_uv = vel_uv * clamp_scale;

    let jitter = ign(frag_px) - 0.5;
    let taps: i32 = 11;
    let inv_taps = 1.0 / f32(taps);

    var acc = vec3<f32>(0.0);
    var w_total = 0.0;
    for (var i: i32 = 0; i < taps; i = i + 1) {
        let frac = ((f32(i) + 0.5 + jitter * 0.85) * inv_taps) - 0.5; // [-0.5, 0.5]
        // Smooth Hann-like center weight avoids double-edge ghosting
        let w = 0.55 + 0.45 * cos(frac * 6.2831853);
        let sample_uv = clamp(src_uv + blur_uv * frac, vec2<f32>(0.0), vec2<f32>(1.0));
        let raw_s = textureSampleLevel(source_tex, linear_sampler, sample_uv, 0.0).rgb;
        acc = acc + srgb_to_linear(raw_s) * w;
        w_total = w_total + w;
    }

    return acc / max(w_total, 1e-5);
}

fn cursor_hotspot_uv(tile_idx: i32) -> vec2<f32> {
    if (tile_idx == 1) {
        return vec2<f32>(0.36, 0.12); // Pointer fingertip
    }
    if (tile_idx == 2) {
        return vec2<f32>(0.50, 0.50); // Text I-Beam center
    }
    return vec2<f32>(0.14, 0.10); // Arrow sharp tip
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let out_size = u.resolution.xy;
    let src_size = u.resolution.zw;
    let frag_px = in.pos.xy;
    let screen_uv = frag_px / out_size;
    let min_dim = min(out_size.x, out_size.y);
    let scale_1080 = min_dim / 1080.0;

    // 1. Padded window card geometry [win_min, win_max] in normalized canvas space [0, 1]^2
    // Preserves true source aspect ratio cleanly across 16:9, 4:3, 1:1, and 9:16 with zero distortion.
    let pad_px = u.frame_style.x * min_dim;
    let avail_size = max(out_size - vec2<f32>(2.0 * pad_px), vec2<f32>(2.0));
    let src_aspect = src_size.x / max(src_size.y, 1.0);
    let avail_aspect = avail_size.x / max(avail_size.y, 1.0);
    var card_size = vec2<f32>(avail_size.x, avail_size.x / src_aspect);
    if (avail_aspect > src_aspect) {
        card_size = vec2<f32>(avail_size.y * src_aspect, avail_size.y);
    }
    let card_center = out_size * 0.5;
    let card_half = card_size * 0.5;
    let win_size = card_size / out_size;
    let win_min = vec2<f32>(0.5) - win_size * 0.5;

    // 2. Exact unified video_uv -> scene_uv -> screen_uv camera transform
    // Maps video-space camera target to scene space and clamps pivot strictly to [0.5/z, 1 - 0.5/z]
    // so zooming NEVER exposes black void outside [0, 1]^2 while preserving full corner reach.
    let cam_vid = clamp(u.camera.xy, vec2<f32>(0.0), vec2<f32>(1.0));
    let zoom = max(u.camera.z, 1.0);
    let cam_scene = win_min + cam_vid * win_size;
    let half_view = clamp(0.5 / zoom, 0.0, 0.5);
    let pivot_scene = clamp(cam_scene, vec2<f32>(half_view), vec2<f32>(1.0 - half_view));
    let pivot_vid = (pivot_scene - win_min) / max(win_size, vec2<f32>(1e-5));

    // Inverse shader transform: output screen_uv -> unzoomed scene_uv -> video_uv
    let scene_uv = (screen_uv - vec2<f32>(0.5)) / zoom + pivot_scene;
    let p_scene = scene_uv * out_size;
    let src_uv = (scene_uv - win_min) / max(win_size, vec2<f32>(1e-5));

    // 3. Evaluate studio background
    let bg = eval_background(screen_uv);
    var linear_rgb = bg.rgb;
    var out_alpha = bg.a;

    // 4. Analytic SDF rounded window & dual-layer drop shadow (contact + ambient)
    let radius_px = u.frame_style.y * scale_1080;
    let shadow_intensity = u.frame_style.z;
    let shadow_spread = u.frame_style.w;
    let aa_px = 1.0 / zoom;

    let d_win = sd_rounded_box(p_scene - card_center, card_half, radius_px);
    let win_alpha = 1.0 - smoothstep(-0.5 * aa_px, 0.5 * aa_px, d_win);

    if (shadow_intensity > 0.001 && win_alpha < 0.999) {
        let contact_off = vec2<f32>(0.0, 4.0 * shadow_spread * scale_1080);
        let ambient_off = vec2<f32>(0.0, 26.0 * shadow_spread * scale_1080);
        let d_contact = sd_rounded_box(p_scene - card_center - contact_off, card_half, radius_px);
        let d_ambient = sd_rounded_box(p_scene - card_center - ambient_off, card_half, radius_px);

        let sigma_contact = max(14.0 * shadow_spread * scale_1080, 1.0);
        let sigma_ambient = max(58.0 * shadow_spread * scale_1080, 1.0);

        let a_contact = exp(-pow(max(d_contact, 0.0) / sigma_contact, 1.45)) * 0.44 * shadow_intensity;
        let a_ambient = exp(-pow(max(d_ambient, 0.0) / sigma_ambient, 1.65)) * 0.36 * shadow_intensity;
        let shadow_a = clamp(1.0 - (1.0 - a_contact) * (1.0 - a_ambient), 0.0, 0.85) * (1.0 - win_alpha);

        let shadow_tint = vec3<f32>(0.006, 0.009, 0.016);
        linear_rgb = mix(linear_rgb, shadow_tint, shadow_a);
        out_alpha = clamp(out_alpha + shadow_a * (1.0 - out_alpha), 0.0, 1.0);
    }

    // 5. Window video content (with directional + radial velocity motion blur) + top-biased 1px rim
    if (win_alpha > 0.001) {
        var win_rgb = sample_source_with_motion_blur(src_uv, pivot_vid, zoom, card_size, frag_px);

        // Subtle 1px top-biased inner hairline border for clean separation in dark mode
        let inset_opacity = u.style_flags.x;
        if (inset_opacity > 0.001) {
            let inner_rim = smoothstep(-1.6 * aa_px, -0.35 * aa_px, d_win) * win_alpha;
            let top_bias = mix(0.45, 1.35, clamp(1.0 - src_uv.y, 0.0, 1.0));
            let rim_alpha = clamp(inner_rim * inset_opacity * top_bias, 0.0, 0.65);
            win_rgb = mix(win_rgb, vec3<f32>(0.95, 0.97, 1.0), rim_alpha);
        }

        linear_rgb = mix(linear_rgb, win_rgb, win_alpha);
        out_alpha = clamp(out_alpha + win_alpha * (1.0 - out_alpha), 0.0, 1.0);
    }

    // 6. Click ripples (drawn cleanly underneath vector cursor, exact forward transform)
    let cursor_size = u.cursor_meta.y;
    let ripple_rgb_lin = srgb_to_linear(u.ripple_color.rgb);
    let ripple_base_a = u.ripple_color.a;

    for (var i: i32 = 0; i < 4; i = i + 1) {
        let rip = u.ripples[i];
        if (rip.w > 0.5 && rip.z > 0.0 && rip.z < 1.0) {
            let p = rip.z;
            let r_scene = win_min + rip.xy * win_size;
            let r_screen = ((r_scene - pivot_scene) * zoom + vec2<f32>(0.5)) * out_size;

            let ease = 1.0 - pow(1.0 - p, 3.0);
            let radius = mix(6.0, 48.0 * cursor_size, ease) * scale_1080 * mix(1.0, sqrt(zoom), 0.35);
            let ring_w = mix(3.2, 1.2, p) * scale_1080;
            let dist = length(frag_px - r_screen);

            let ring_mask = 1.0 - smoothstep(ring_w * 0.5 - 0.75, ring_w * 0.5 + 0.75, abs(dist - radius));
            let inner_glow = (1.0 - smoothstep(0.0, radius, dist)) * 0.14;
            let fade = pow(1.0 - p, 1.8) * ripple_base_a;
            let a = clamp((ring_mask + inner_glow) * fade, 0.0, 0.9);

            linear_rgb = mix(linear_rgb, ripple_rgb_lin, a);
            out_alpha = clamp(out_alpha + a * (1.0 - out_alpha), 0.0, 1.0);
        }
    }

    // 7. High-DPI supersampled vector cursor (hotspot pixel-locked across zoom & aspect ratios)
    let cursor_opacity = u.cursor_meta.x;
    let tile_idx = i32(round(u.cursor_meta.z));
    if (cursor_opacity > 0.001 && tile_idx >= 0 && tile_idx < 3) {
        let c_scene = win_min + u.cursor_pose.xy * win_size;
        let c_screen = ((c_scene - pivot_scene) * zoom + vec2<f32>(0.5)) * out_size;

        let cursor_scale = u.cursor_pose.z;
        let cursor_tilt = u.cursor_pose.w;
        let cursor_px = 48.0 * cursor_size * cursor_scale * scale_1080 * mix(1.0, sqrt(zoom), 0.35);

        let delta = frag_px - c_screen;
        let ct = cos(-cursor_tilt);
        let st = sin(-cursor_tilt);
        let rot_delta = vec2<f32>(
            delta.x * ct - delta.y * st,
            delta.x * st + delta.y * ct,
        );

        let hotspot = cursor_hotspot_uv(tile_idx);
        let tile_uv = rot_delta / max(cursor_px, 1.0) + hotspot;

        if (tile_uv.x > 0.005 && tile_uv.x < 0.995 && tile_uv.y > 0.005 && tile_uv.y < 0.995) {
            let atlas_uv = vec2<f32>((f32(tile_idx) + tile_uv.x) / 3.0, tile_uv.y);
            // Cursor atlas is stored premultiplied in linear RGB
            let c_sample = textureSampleLevel(cursor_atlas_tex, linear_sampler, atlas_uv, 0.0);
            let ca = c_sample.a * cursor_opacity;
            let c_rgb_premul = c_sample.rgb * cursor_opacity;
            linear_rgb = c_rgb_premul + linear_rgb * (1.0 - ca);
            out_alpha = clamp(ca + out_alpha * (1.0 - ca), 0.0, 1.0);
        }
    }

    // 8. Linear -> sRGB transfer + Interleaved Gradient Noise (IGN) 8-bit anti-banding dither
    var srgb = linear_to_srgb(linear_rgb);
    let noise_amt = u.style_flags.w;
    if (noise_amt > 0.001 && out_alpha > 0.001) {
        let dither = (ign(frag_px) - 0.5) * (noise_amt / 255.0);
        srgb = clamp(srgb + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return vec4<f32>(srgb, out_alpha);
}
