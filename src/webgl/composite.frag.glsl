#version 300 es
precision highp float;

// Silq Unified GPU Compositor Shader (GLSL ES 3.00 / WebGL2)
// Exact 1:1 mathematical parity with `src-tauri/src/render/shaders/composite.wgsl`.

layout(std140) uniform CompositorUniforms {
    vec4 u_resolution;     // [output_w, output_h, source_w, source_h]
    vec4 u_camera;         // [camera_x, camera_y, camera_zoom, motion_blur_shutter]
    vec4 u_camera_vel;     // [camera_vx, camera_vy, camera_vzoom, time_sec]
    vec4 u_frame_style;    // [padding_frac, border_radius_px_at_1080p, shadow_intensity, shadow_spread]
    vec4 u_style_flags;    // [inset_border_opacity, bg_kind, bg_angle_rad, bg_noise]
    vec4 u_bg_color0;
    vec4 u_bg_color1;
    vec4 u_bg_color2;
    vec4 u_bg_color3;
    vec4 u_cursor_pose;    // [cursor_x, cursor_y, cursor_scale, cursor_tilt_rad]
    vec4 u_cursor_meta;    // [cursor_opacity, cursor_size, cursor_kind_idx, cursor_style_idx]
    vec4 u_ripple_color;
    vec4 u_ripples[4];     // [x, y, progress, active_flag]
};

uniform sampler2D u_source_tex;
uniform sampler2D u_cursor_atlas_tex;

out vec4 fragColor;

// --- Exact IEC 61966-2-1 sRGB / Linear Transfer ---

float srgbChannelToLinear(float c) {
    float clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.04045) {
        return clamped / 12.92;
    }
    return pow((clamped + 0.055) / 1.055, 2.4);
}

vec3 srgbToLinear(vec3 rgb) {
    return vec3(
        srgbChannelToLinear(rgb.r),
        srgbChannelToLinear(rgb.g),
        srgbChannelToLinear(rgb.b)
    );
}

float linearChannelToSrgb(float c) {
    float clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.0031308) {
        return clamped * 12.92;
    }
    return 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
}

vec3 linearToSrgb(vec3 rgb) {
    return vec3(
        linearChannelToSrgb(rgb.r),
        linearChannelToSrgb(rgb.g),
        linearChannelToSrgb(rgb.b)
    );
}

// --- Interleaved Gradient Noise (Jimenez, 2014) ---
float ign(vec2 pixel) {
    vec3 magic = vec3(0.06711056, 0.00583715, 52.9829189);
    return fract(magic.z * fract(dot(pixel, magic.xy)));
}

// --- Analytic Rounded Box SDF ---
float sdRoundedBox(vec2 p, vec2 halfSize, float radius) {
    float r = min(radius, min(halfSize.x, halfSize.y));
    vec2 q = abs(p) - halfSize + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// --- Studio Anti-Slop Mesh Gradient Background (Linear RGB + Alpha) ---
vec4 evalBackground(vec2 uv) {
    float bgKind = u_style_flags.y;
    if (bgKind > 1.5) {
        return vec4(0.0, 0.0, 0.0, 0.0);
    }

    vec3 c0 = srgbToLinear(u_bg_color0.rgb);
    if (bgKind > 0.5) {
        return vec4(c0, 1.0);
    }

    vec3 c1 = srgbToLinear(u_bg_color1.rgb);
    vec3 c2 = srgbToLinear(u_bg_color2.rgb);
    vec3 c3 = srgbToLinear(u_bg_color3.rgb);

    float angle = u_style_flags.z;
    float ca = cos(angle);
    float sa = sin(angle);
    vec2 centered = uv - vec2(0.5);
    vec2 rot = vec2(
        centered.x * ca - centered.y * sa,
        centered.x * sa + centered.y * ca
    );

    vec2 p0 = vec2(-0.42, -0.38);
    vec2 p1 = vec2(0.44, -0.28);
    vec2 p2 = vec2(-0.34, 0.44);
    vec2 p3 = vec2(0.38, 0.40);

    float w0 = exp(-dot(rot - p0, rot - p0) * 2.2);
    float w1 = exp(-dot(rot - p1, rot - p1) * 2.0);
    float w2 = exp(-dot(rot - p2, rot - p2) * 2.3);
    float w3 = exp(-dot(rot - p3, rot - p3) * 1.9);
    float wsum = max(w0 + w1 + w2 + w3, 1e-5);

    vec3 col = (c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3) / wsum;

    float distCenter = length(centered * vec2(1.15, 1.0));
    float vignette = mix(1.03, 0.91, smoothstep(0.15, 0.88, distCenter));
    col = col * vignette;

    return vec4(col, 1.0);
}

// --- Directional + Radial Velocity Motion Blur with Strict Sharpness Gate ---
vec3 sampleSourceWithMotionBlur(
    vec2 srcUv,
    vec2 pivotVid,
    float zoom,
    vec2 cardSize,
    vec2 fragPx
) {
    float shutter = u_camera.w;
    if (shutter <= 0.001) {
        vec3 s = textureLod(u_source_tex, clamp(srcUv, vec2(0.0), vec2(1.0)), 0.0).rgb;
        return srgbToLinear(s);
    }

    float dtShutter = shutter / 60.0;
    vec2 panUvVel = u_camera_vel.xy * dtShutter;
    vec2 radialUvVel = -(u_camera_vel.z / max(zoom, 1.0)) * (srcUv - pivotVid) * dtShutter;
    vec2 velUv = panUvVel + radialUvVel;

    vec2 pxVel = velUv * cardSize * zoom;
    float speedPx = length(pxVel);

    if (speedPx < 0.75) {
        vec3 s = textureLod(u_source_tex, clamp(srcUv, vec2(0.0), vec2(1.0)), 0.0).rgb;
        return srgbToLinear(s);
    }

    float maxBlurPx = 28.0;
    float clampScale = min(speedPx, maxBlurPx) / speedPx;
    vec2 blurUv = velUv * clampScale;

    float jitter = ign(fragPx) - 0.5;
    const int TAPS = 11;
    float invTaps = 1.0 / float(TAPS);

    vec3 acc = vec3(0.0);
    float wTotal = 0.0;
    for (int i = 0; i < TAPS; i++) {
        float frac = ((float(i) + 0.5 + jitter * 0.85) * invTaps) - 0.5;
        float w = 0.55 + 0.45 * cos(frac * 6.2831853);
        vec2 sampleUv = clamp(srcUv + blurUv * frac, vec2(0.0), vec2(1.0));
        vec3 rawS = textureLod(u_source_tex, sampleUv, 0.0).rgb;
        acc += srgbToLinear(rawS) * w;
        wTotal += w;
    }

    return acc / max(wTotal, 1e-5);
}

vec2 cursorHotspotUv(int tileIdx) {
    if (tileIdx == 1) {
        return vec2(0.36, 0.12);
    }
    if (tileIdx == 2) {
        return vec2(0.50, 0.50);
    }
    return vec2(0.14, 0.10);
}

void main() {
    vec2 outSize = u_resolution.xy;
    vec2 srcSize = u_resolution.zw;
    // Flip WebGL2 bottom-left gl_FragCoord to top-left coordinates matching WGSL `@builtin(position)`
    vec2 fragPx = vec2(gl_FragCoord.x, outSize.y - gl_FragCoord.y);
    vec2 screenUv = fragPx / outSize;
    float minDim = min(outSize.x, outSize.y);
    float scale1080 = minDim / 1080.0;

    // 1. Padded window card geometry [winMin, winMax] in normalized canvas space [0, 1]^2
    float padPx = u_frame_style.x * minDim;
    vec2 availSize = max(outSize - vec2(2.0 * padPx), vec2(2.0));
    float srcAspect = srcSize.x / max(srcSize.y, 1.0);
    float availAspect = availSize.x / max(availSize.y, 1.0);
    vec2 cardSize = vec2(availSize.x, availSize.x / srcAspect);
    if (availAspect > srcAspect) {
        cardSize = vec2(availSize.y * srcAspect, availSize.y);
    }
    vec2 cardCenter = outSize * 0.5;
    vec2 cardHalf = cardSize * 0.5;
    vec2 winSize = cardSize / outSize;
    vec2 winMin = vec2(0.5) - winSize * 0.5;

    // 2. Exact unified video_uv -> scene_uv -> screen_uv camera transform
    vec2 camVid = clamp(u_camera.xy, vec2(0.0), vec2(1.0));
    float zoom = max(u_camera.z, 1.0);
    vec2 camScene = winMin + camVid * winSize;
    float halfView = clamp(0.5 / zoom, 0.0, 0.5);
    vec2 pivotScene = clamp(camScene, vec2(halfView), vec2(1.0 - halfView));
    vec2 pivotVid = (pivotScene - winMin) / max(winSize, vec2(1e-5));

    // Inverse shader transform: output screenUv -> unzoomed sceneUv -> videoUv
    vec2 sceneUv = (screenUv - vec2(0.5)) / zoom + pivotScene;
    vec2 pScene = sceneUv * outSize;
    vec2 srcUv = (sceneUv - winMin) / max(winSize, vec2(1e-5));

    // 3. Evaluate studio background
    vec4 bg = evalBackground(screenUv);
    vec3 linearRgb = bg.rgb;
    float outAlpha = bg.a;

    // 4. Analytic SDF rounded window & dual-layer drop shadow (contact + ambient)
    float radiusPx = u_frame_style.y * scale1080;
    float shadowIntensity = u_frame_style.z;
    float shadowSpread = u_frame_style.w;
    float aaPx = 1.0 / zoom;

    float dWin = sdRoundedBox(pScene - cardCenter, cardHalf, radiusPx);
    float winAlpha = 1.0 - smoothstep(-0.5 * aaPx, 0.5 * aaPx, dWin);

    if (shadowIntensity > 0.001 && winAlpha < 0.999) {
        vec2 contactOff = vec2(0.0, 4.0 * shadowSpread * scale1080);
        vec2 ambientOff = vec2(0.0, 26.0 * shadowSpread * scale1080);
        float dContact = sdRoundedBox(pScene - cardCenter - contactOff, cardHalf, radiusPx);
        float dAmbient = sdRoundedBox(pScene - cardCenter - ambientOff, cardHalf, radiusPx);

        float sigmaContact = max(14.0 * shadowSpread * scale1080, 1.0);
        float sigmaAmbient = max(58.0 * shadowSpread * scale1080, 1.0);

        float aContact = exp(-pow(max(dContact, 0.0) / sigmaContact, 1.45)) * 0.44 * shadowIntensity;
        float aAmbient = exp(-pow(max(dAmbient, 0.0) / sigmaAmbient, 1.65)) * 0.36 * shadowIntensity;
        float shadowA = clamp(1.0 - (1.0 - aContact) * (1.0 - aAmbient), 0.0, 0.85) * (1.0 - winAlpha);

        vec3 shadowTint = vec3(0.006, 0.009, 0.016);
        linearRgb = mix(linearRgb, shadowTint, shadowA);
        outAlpha = clamp(outAlpha + shadowA * (1.0 - outAlpha), 0.0, 1.0);
    }

    // 5. Window video content + 1px top-biased inner hairline border
    if (winAlpha > 0.001) {
        vec3 winRgb = sampleSourceWithMotionBlur(srcUv, pivotVid, zoom, cardSize, fragPx);

        float insetOpacity = u_style_flags.x;
        if (insetOpacity > 0.001) {
            float innerRim = smoothstep(-1.6 * aaPx, -0.35 * aaPx, dWin) * winAlpha;
            float topBias = mix(0.45, 1.35, clamp(1.0 - srcUv.y, 0.0, 1.0));
            float rimAlpha = clamp(innerRim * insetOpacity * topBias, 0.0, 0.65);
            winRgb = mix(winRgb, vec3(0.95, 0.97, 1.0), rimAlpha);
        }

        linearRgb = mix(linearRgb, winRgb, winAlpha);
        outAlpha = clamp(outAlpha + winAlpha * (1.0 - outAlpha), 0.0, 1.0);
    }

    // 6. Click ripples under vector cursor (exact forward transform)
    float cursorSize = u_cursor_meta.y;
    vec3 rippleRgbLin = srgbToLinear(u_ripple_color.rgb);
    float rippleBaseA = u_ripple_color.a;

    for (int i = 0; i < 4; i++) {
        vec4 rip = u_ripples[i];
        if (rip.w > 0.5 && rip.z > 0.0 && rip.z < 1.0) {
            float p = rip.z;
            vec2 rScene = winMin + rip.xy * winSize;
            vec2 rScreen = ((rScene - pivotScene) * zoom + vec2(0.5)) * outSize;

            float ease = 1.0 - pow(1.0 - p, 3.0);
            float radius = mix(6.0, 48.0 * cursorSize, ease) * scale1080 * mix(1.0, sqrt(zoom), 0.35);
            float ringW = mix(3.2, 1.2, p) * scale1080;
            float dist = length(fragPx - rScreen);

            float ringMask = 1.0 - smoothstep(ringW * 0.5 - 0.75, ringW * 0.5 + 0.75, abs(dist - radius));
            float innerGlow = (1.0 - smoothstep(0.0, radius, dist)) * 0.14;
            float fade = pow(1.0 - p, 1.8) * rippleBaseA;
            float a = clamp((ringMask + innerGlow) * fade, 0.0, 0.9);

            linearRgb = mix(linearRgb, rippleRgbLin, a);
            outAlpha = clamp(outAlpha + a * (1.0 - outAlpha), 0.0, 1.0);
        }
    }

    // 7. High-DPI supersampled vector cursor (exact forward transform)
    float cursorOpacity = u_cursor_meta.x;
    int tileIdx = int(floor(u_cursor_meta.z + 0.5));
    if (cursorOpacity > 0.001 && tileIdx >= 0 && tileIdx < 3) {
        vec2 cScene = winMin + u_cursor_pose.xy * winSize;
        vec2 cScreen = ((cScene - pivotScene) * zoom + vec2(0.5)) * outSize;

        float cursorScale = u_cursor_pose.z;
        float cursorTilt = u_cursor_pose.w;
        float cursorPx = 48.0 * cursorSize * cursorScale * scale1080 * mix(1.0, sqrt(zoom), 0.35);

        vec2 delta = fragPx - cScreen;
        float ct = cos(-cursorTilt);
        float st = sin(-cursorTilt);
        vec2 rotDelta = vec2(
            delta.x * ct - delta.y * st,
            delta.x * st + delta.y * ct
        );

        vec2 hotspot = cursorHotspotUv(tileIdx);
        vec2 tileUv = rotDelta / max(cursorPx, 1.0) + hotspot;

        if (tileUv.x > 0.005 && tileUv.x < 0.995 && tileUv.y > 0.005 && tileUv.y < 0.995) {
            vec2 atlasUv = vec2((float(tileIdx) + tileUv.x) / 3.0, tileUv.y);
            vec4 cSample = textureLod(u_cursor_atlas_tex, atlasUv, 0.0);
            float ca = cSample.a * cursorOpacity;
            vec3 cRgbPremul = cSample.rgb * cursorOpacity;
            linearRgb = cRgbPremul + linearRgb * (1.0 - ca);
            outAlpha = clamp(ca + outAlpha * (1.0 - ca), 0.0, 1.0);
        }
    }

    // 8. Linear -> sRGB transfer + IGN 8-bit anti-banding dither
    vec3 srgb = linearToSrgb(linearRgb);
    float noiseAmt = u_style_flags.w;
    if (noiseAmt > 0.001 && outAlpha > 0.001) {
        float dither = (ign(fragPx) - 0.5) * (noiseAmt / 255.0);
        srgb = clamp(srgb + vec3(dither), vec3(0.0), vec3(1.0));
    }

    fragColor = vec4(srgb, outAlpha);
}
