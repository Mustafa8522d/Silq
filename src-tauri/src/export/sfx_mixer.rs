use std::path::Path;

use crate::capture::audio::Pcm16WavWriter;
use crate::motion::TimelineTimeMap;
use crate::project::schema::{AudioSettings, ClickEvent, ClickKind, ZoomSegment};

/// Target sample rate for all mixed click SFX export tracks (48 kHz stereo).
pub const MIX_SAMPLE_RATE: u32 = 48_000;
/// Limiter soft-clip onset knee (~-2.16 dBFS).
const LIMITER_KNEE: f32 = 0.78;
/// Limiter asymptotic ceiling strictly below -1.0 dBFS (`10^(-1/20) ≈ 0.89125`).
pub const LIMITER_CEILING: f32 = 0.890;

/// Embedded bundled real Foley WAV presets (always available in dev, tests, and standalone release `.exe`).
pub const CLICK_DEFAULT_WAV: &[u8] = include_bytes!("../../assets/sfx/click_default.wav");
pub const CLICK_SHARP_WAV: &[u8] = include_bytes!("../../assets/sfx/click_sharp.wav");
pub const CLICK_DEEP_WAV: &[u8] = include_bytes!("../../assets/sfx/click_deep.wav");

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// Resolves raw WAV bytes from either a user custom `.wav` path or the selected bundled preset.
pub fn load_click_sfx_wav_bytes(
    preset: &str,
    custom_path: Option<&str>,
) -> Result<Vec<u8>, String> {
    if let Some(raw_path) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(raw_path);
        return std::fs::read(p)
            .map_err(|e| format!("Failed reading custom click SFX '{}': {e}", p.display()));
    }

    let bundled = match preset {
        "sharp" => CLICK_SHARP_WAV,
        "deep" => CLICK_DEEP_WAV,
        _ => CLICK_DEFAULT_WAV,
    };
    Ok(bundled.to_vec())
}

/// Decodes a RIFF/WAVE file (PCM16, PCM24, PCM32, or IEEE Float32; mono or stereo)
/// and linearly resamples it to interleaved `48_000 Hz` stereo `f32` samples (`[L0, R0, L1, R1, ...]`).
pub fn decode_wav_to_stereo_48k(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Invalid WAV header (expected RIFF/WAVE)".to_string());
    }

    let mut pos = 12usize;
    let mut format_tag: Option<u16> = None;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;

        let end = pos.saturating_add(chunk_size).min(bytes.len());
        let chunk = &bytes[pos..end];

        if chunk_id == b"fmt " {
            if chunk.len() < 16 {
                return Err("WAV fmt chunk too short".to_string());
            }
            let raw_tag = u16::from_le_bytes([chunk[0], chunk[1]]);
            channels = u16::from_le_bytes([chunk[2], chunk[3]]);
            sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);

            let resolved_tag = if raw_tag == WAVE_FORMAT_EXTENSIBLE && chunk.len() >= 40 {
                // SubFormat GUID first two bytes hold the standard format tag (1=PCM, 3=IEEE Float)
                u16::from_le_bytes([chunk[24], chunk[25]])
            } else {
                raw_tag
            };
            format_tag = Some(resolved_tag);
        } else if chunk_id == b"data" {
            data_slice = Some(chunk);
        }

        // RIFF chunks are padded to even byte boundaries
        pos = end + (chunk_size & 1);
    }

    let tag = format_tag.ok_or_else(|| "WAV missing fmt chunk".to_string())?;
    let data = data_slice.ok_or_else(|| "WAV missing data chunk".to_string())?;
    if channels == 0 || sample_rate == 0 {
        return Err("WAV has invalid channels or sample rate".to_string());
    }

    let bytes_per_sample = match (tag, bits_per_sample) {
        (WAVE_FORMAT_PCM, 16) => 2usize,
        (WAVE_FORMAT_PCM, 24) => 3usize,
        (WAVE_FORMAT_PCM, 32) => 4usize,
        (WAVE_FORMAT_IEEE_FLOAT, 32) => 4usize,
        _ => {
            return Err(format!(
                "Unsupported WAV format (tag={tag}, bits={bits_per_sample}); expected PCM16/24/32 or Float32"
            ));
        }
    };

    let ch = channels as usize;
    let frame_stride = ch * bytes_per_sample;
    if frame_stride == 0 {
        return Err("Invalid WAV frame stride".to_string());
    }
    let src_frames = data.len() / frame_stride;
    if src_frames == 0 {
        return Err("WAV contains zero audio frames".to_string());
    }

    let decode_sample = |slice: &[u8]| -> f32 {
        match (tag, bits_per_sample) {
            (WAVE_FORMAT_PCM, 16) => {
                i16::from_le_bytes([slice[0], slice[1]]) as f32 / 32768.0
            }
            (WAVE_FORMAT_PCM, 24) => {
                let raw = ((slice[0] as i32) << 8)
                    | ((slice[1] as i32) << 16)
                    | ((slice[2] as i32) << 24);
                (raw >> 8) as f32 / 8_388_608.0
            }
            (WAVE_FORMAT_PCM, 32) => {
                i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f32
                    / 2_147_483_648.0
            }
            (WAVE_FORMAT_IEEE_FLOAT, 32) => {
                f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]).clamp(-4.0, 4.0)
            }
            _ => 0.0,
        }
    };

    // Decode into interleaved stereo f32 at native sample rate
    let mut stereo_src = Vec::with_capacity(src_frames * 2);
    for f in 0..src_frames {
        let base = f * frame_stride;
        let l = decode_sample(&data[base..base + bytes_per_sample]);
        let r = if ch >= 2 {
            decode_sample(&data[base + bytes_per_sample..base + 2 * bytes_per_sample])
        } else {
            l
        };
        stereo_src.push(l);
        stereo_src.push(r);
    }

    if sample_rate == MIX_SAMPLE_RATE {
        return Ok(stereo_src);
    }

    // Linear resampling to 48_000 Hz stereo
    let ratio = sample_rate as f64 / MIX_SAMPLE_RATE as f64;
    let out_frames = ((src_frames as f64) / ratio).round().max(1.0) as usize;
    let mut resampled = Vec::with_capacity(out_frames * 2);

    for i in 0..out_frames {
        let src_pos = i as f64 * ratio;
        let i0 = (src_pos.floor() as usize).min(src_frames - 1);
        let i1 = (i0 + 1).min(src_frames - 1);
        let frac = (src_pos - i0 as f64) as f32;

        let l0 = stereo_src[i0 * 2];
        let r0 = stereo_src[i0 * 2 + 1];
        let l1 = stereo_src[i1 * 2];
        let r1 = stereo_src[i1 * 2 + 1];

        resampled.push(l0 + (l1 - l0) * frac);
        resampled.push(r0 + (r1 - r0) * frac);
    }

    Ok(resampled)
}

/// Deterministic per-click variation `(pitch_ratio, gain_scale)` matching `src/audio/ClickSfxPlayer.ts` 1:1.
/// - `humanize == true`: `pitch in [0.97, 1.03]` (`±3%`), `gain in [0.88, 1.06]` (`~±1.5 dB`).
/// - `is_double && double_accent`: crisp `+2.5%` pitch & `+1.4 dB` emphasis.
#[inline]
pub fn deterministic_click_variation(
    click_index: u32,
    is_double: bool,
    humanize: bool,
    double_accent: bool,
) -> (f32, f32) {
    let mut pitch = 1.0_f32;
    let mut gain = 1.0_f32;

    if humanize {
        let h1 = mix_hash_u32(click_index.wrapping_mul(0x9E37_79B9).wrapping_add(1));
        let h2 = mix_hash_u32(click_index.wrapping_mul(0x85EB_CA6B).wrapping_add(0x27D4_EB2F));
        // Map to [-1.0, 1.0]
        let u1 = ((h1 & 0xFFFF) as f32 / 32767.5) - 1.0;
        let u2 = ((h2 & 0xFFFF) as f32 / 32767.5) - 1.0;
        pitch = 1.0 + u1 * 0.03; // [0.97, 1.03]
        gain = 0.97 + u2 * 0.09; // [0.88, 1.06]
    }

    if is_double && double_accent {
        pitch *= 1.025;
        gain *= 1.18;
    }

    (pitch, gain)
}

#[inline]
fn mix_hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

/// Smooth $C^1$ `tanh` soft-clip limiter: transparent below `0.78`, smoothly compressed
/// above `0.78` with hard asymptotic ceiling strictly `<= -1.0 dBFS` (`0.890`).
#[inline]
pub fn soft_limit_sample(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= LIMITER_KNEE {
        return x;
    }
    let headroom = LIMITER_CEILING - LIMITER_KNEE;
    let compressed = LIMITER_KNEE + headroom * ((ax - LIMITER_KNEE) / headroom).tanh();
    compressed.min(LIMITER_CEILING).copysign(x)
}

/// Synthesizes a warm, organic studio air whoosh (`~220 ms`, `48 kHz` stereo `f32`)
/// using deterministic Paul Kellet pink-filtered noise swept smoothly through a resonant
/// low-pass + gentle high-pass air band (zero sci-fi sine sweeps, zero boundary clicks).
///
/// - `is_zoom_in == true`: subtle rising air focus (`240 Hz -> 940 Hz -> 340 Hz`).
/// - `is_zoom_in == false`: softer release exhale (`720 Hz -> 210 Hz`, slightly gentler gain).
pub fn synthesize_zoom_whoosh_stereo_48k(is_zoom_in: bool) -> Vec<f32> {
    let duration_sec = if is_zoom_in { 0.22 } else { 0.20 };
    let frames = (duration_sec * MIX_SAMPLE_RATE as f64).round() as usize;
    let mut out = vec![0.0_f32; frames * 2];

    let sr = MIX_SAMPLE_RATE as f32;
    let two_pi = std::f32::consts::TAU;

    // Two slightly decorrelated xorshift seeds for natural stereo air width
    let mut state_l: u32 = if is_zoom_in { 0x6D2B_79F5 } else { 0x3C6E_F372 };
    let mut state_r: u32 = if is_zoom_in { 0xB529_7A4D } else { 0x9E37_79B9 };

    // Paul Kellet 3-stage pink noise state per channel
    let mut pink_l = [0.0_f32; 3];
    let mut pink_r = [0.0_f32; 3];

    // 2-pole cascaded low-pass + 1-pole high-pass state per channel
    let mut lp1_l = 0.0_f32;
    let mut lp2_l = 0.0_f32;
    let mut hp_prev_in_l = 0.0_f32;
    let mut hp_prev_out_l = 0.0_f32;

    let mut lp1_r = 0.0_f32;
    let mut lp2_r = 0.0_f32;
    let mut hp_prev_in_r = 0.0_f32;
    let mut hp_prev_out_r = 0.0_f32;

    let hp_alpha = {
        let rc = 1.0 / (two_pi * 135.0);
        let dt = 1.0 / sr;
        rc / (rc + dt)
    };

    let next_white = |s: &mut u32| -> f32 {
        let mut x = *s;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *s = x;
        ((x & 0x00FF_FFFF) as f32 / 8_388_607.5) - 1.0
    };

    let mut max_abs = 1e-6_f32;

    for i in 0..frames {
        let u = i as f32 / (frames.saturating_sub(1).max(1) as f32);

        // Smooth asymmetric air-swell envelope (0 at u=0 and u=1, zero discontinuities)
        let env = if is_zoom_in {
            let shaped = (std::f32::consts::PI * u.powf(0.82)).sin();
            shaped * shaped
        } else {
            let shaped = (std::f32::consts::PI * u.powf(0.68)).sin();
            shaped * shaped
        };

        // Smooth air filter cutoff trajectory (Hz)
        let cutoff_hz = if is_zoom_in {
            240.0 + 700.0 * (std::f32::consts::PI * u.powf(0.85)).sin().powi(2)
        } else {
            210.0 + 510.0 * (1.0 - u).powf(1.35)
        };
        let lp_alpha = {
            let dt = 1.0 / sr;
            let rc = 1.0 / (two_pi * cutoff_hz);
            dt / (rc + dt)
        };

        // Generate subtly correlated stereo pink noise (70% shared core + 30% stereo air)
        let w_mid = next_white(&mut state_l);
        let w_side = next_white(&mut state_r);
        let wl = w_mid * 0.78 + w_side * 0.22;
        let wr = w_mid * 0.78 - w_side * 0.22;

        pink_l[0] = 0.99765 * pink_l[0] + wl * 0.0990460;
        pink_l[1] = 0.96300 * pink_l[1] + wl * 0.2965164;
        pink_l[2] = 0.57000 * pink_l[2] + wl * 1.0526913;
        let pl = pink_l[0] + pink_l[1] + pink_l[2] + wl * 0.1848;

        pink_r[0] = 0.99765 * pink_r[0] + wr * 0.0990460;
        pink_r[1] = 0.96300 * pink_r[1] + wr * 0.2965164;
        pink_r[2] = 0.57000 * pink_r[2] + wr * 1.0526913;
        let pr = pink_r[0] + pink_r[1] + pink_r[2] + wr * 0.1848;

        // 1-pole HPF at 135 Hz (removes muddy sub-rumble)
        let hl = hp_alpha * (hp_prev_out_l + pl - hp_prev_in_l);
        hp_prev_in_l = pl;
        hp_prev_out_l = hl;

        let hr = hp_alpha * (hp_prev_out_r + pr - hp_prev_in_r);
        hp_prev_in_r = pr;
        hp_prev_out_r = hr;

        // 2-pole warm cascaded LPF
        lp1_l += lp_alpha * (hl - lp1_l);
        lp2_l += lp_alpha * (lp1_l - lp2_l);

        lp1_r += lp_alpha * (hr - lp1_r);
        lp2_r += lp_alpha * (lp1_r - lp2_r);

        let sl = lp2_l * env;
        let sr_val = lp2_r * env;
        out[i * 2] = sl;
        out[i * 2 + 1] = sr_val;
        max_abs = max_abs.max(sl.abs()).max(sr_val.abs());
    }

    // Normalize to tasteful -6 dBFS nominal peak (zoom-out slightly gentler)
    let target_peak = if is_zoom_in { 0.50 } else { 0.39 };
    let norm = target_peak / max_abs;
    for s in &mut out {
        *s *= norm;
    }

    out
}

/// Loads custom zoom whoosh WAV bytes if configured by the user (`None` = use built-in air synthesis).
pub fn load_zoom_sfx_wav_bytes(custom_path: Option<&str>) -> Result<Option<Vec<u8>>, String> {
    let Some(raw) = custom_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let p = Path::new(raw);
    let bytes = std::fs::read(p)
        .map_err(|e| format!("Failed reading custom zoom whoosh SFX '{}': {e}", p.display()))?;
    Ok(Some(bytes))
}

/// Mixes all `ClickKind::Down | ClickKind::DoubleClick` events inside `time_map`'s trim window
/// into an interleaved `48_000 Hz` stereo `f32` PCM buffer matching `time_map.output_duration_sec()`.
///
/// Returns `(interleaved_stereo_f32, clicks_mixed)`.
pub fn mix_clicks_to_stereo_f32(
    sfx_stereo_48k: &[f32],
    clicks: &[ClickEvent],
    time_map: &TimelineTimeMap,
    audio: &AudioSettings,
) -> (Vec<f32>, usize) {
    mix_sfx_to_stereo_f32(Some(sfx_stereo_48k), None, None, clicks, &[], time_map, audio)
}

/// Combined sample-accurate `48 kHz` stereo studio Foley mixer for MP4 export:
/// mixes click Foley events AND optional zoom-in / zoom-out soft air whoosh transitions,
/// strictly soft-limited `<= -1.0 dBFS` (`LIMITER_CEILING = 0.890`).
///
/// Returns `(interleaved_stereo_f32, total_events_mixed)`.
pub fn mix_sfx_to_stereo_f32(
    click_sfx_48k: Option<&[f32]>,
    whoosh_in_48k: Option<&[f32]>,
    whoosh_out_48k: Option<&[f32]>,
    clicks: &[ClickEvent],
    zooms: &[ZoomSegment],
    time_map: &TimelineTimeMap,
    audio: &AudioSettings,
) -> (Vec<f32>, usize) {
    let out_dur = time_map.output_duration_sec().max(0.05);
    let total_frames = (out_dur * MIX_SAMPLE_RATE as f64).ceil().max(1.0) as usize;
    let mut mix = vec![0.0_f32; total_frames * 2];
    let mut mixed_count = 0usize;

    // 1. Mix sample-accurate click Foley
    let click_vol = audio.click_sfx_volume.clamp(0.0, 1.0);
    if audio.click_sfx_enabled && click_vol > 1e-4 {
        if let Some(sfx_stereo_48k) = click_sfx_48k {
            let sfx_frames = sfx_stereo_48k.len() / 2;
            if sfx_frames > 0 {
                let mut sorted_downs: Vec<&ClickEvent> = clicks
                    .iter()
                    .filter(|c| matches!(c.kind, ClickKind::Down | ClickKind::DoubleClick))
                    .collect();
                sorted_downs.sort_by(|a, b| a.t_sec.total_cmp(&b.t_sec));

                for (idx, click) in sorted_downs.into_iter().enumerate() {
                    let Some(out_t) = time_map.source_to_output(click.t_sec) else {
                        continue;
                    };
                    let start_frame = (out_t * MIX_SAMPLE_RATE as f64).round().max(0.0) as usize;
                    if start_frame >= total_frames {
                        continue;
                    }

                    let is_double = click.kind == ClickKind::DoubleClick;
                    let (pitch, var_gain) = deterministic_click_variation(
                        idx as u32,
                        is_double,
                        audio.click_sfx_humanize,
                        audio.click_sfx_double_accent,
                    );
                    let gain = click_vol * var_gain;

                    overlay_pitched_stereo(
                        &mut mix,
                        total_frames,
                        start_frame,
                        sfx_stereo_48k,
                        pitch,
                        gain,
                    );
                    mixed_count += 1;
                }
            }
        }
    }

    // 2. Mix optional subtle zoom-in / zoom-out air whoosh Foley
    let zoom_vol = audio.zoom_sfx_volume.clamp(0.0, 1.0);
    if audio.zoom_sfx_enabled && zoom_vol > 1e-4 && !zooms.is_empty() {
        let mut sorted_zooms: Vec<&ZoomSegment> = zooms.iter().collect();
        sorted_zooms.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));

        for (idx, seg) in sorted_zooms.into_iter().enumerate() {
            if seg.zoom <= 1.05 {
                continue;
            }
            if let Some(in_buf) = whoosh_in_48k {
                if let Some(out_t) = time_map.source_to_output(seg.start_sec) {
                    let start_frame = (out_t * MIX_SAMPLE_RATE as f64).round().max(0.0) as usize;
                    if start_frame < total_frames {
                        let (pitch, var_gain) =
                            deterministic_click_variation(idx as u32 + 1000, false, true, false);
                        overlay_pitched_stereo(
                            &mut mix,
                            total_frames,
                            start_frame,
                            in_buf,
                            pitch,
                            zoom_vol * var_gain,
                        );
                        mixed_count += 1;
                    }
                }
            }
            if let Some(out_buf) = whoosh_out_48k {
                if let Some(out_t) = time_map.source_to_output(seg.end_sec) {
                    let start_frame = (out_t * MIX_SAMPLE_RATE as f64).round().max(0.0) as usize;
                    if start_frame < total_frames {
                        let (pitch, var_gain) =
                            deterministic_click_variation(idx as u32 + 2000, false, true, false);
                        overlay_pitched_stereo(
                            &mut mix,
                            total_frames,
                            start_frame,
                            out_buf,
                            pitch,
                            zoom_vol * 0.85 * var_gain,
                        );
                        mixed_count += 1;
                    }
                }
            }
        }
    }

    // Apply smooth soft-clip limiter across the entire combined buffer (ceiling <= -1.0 dBFS)
    for sample in &mut mix {
        *sample = soft_limit_sample(*sample);
    }

    (mix, mixed_count)
}

fn overlay_pitched_stereo(
    mix: &mut [f32],
    total_frames: usize,
    start_frame: usize,
    sfx_stereo_48k: &[f32],
    pitch: f32,
    gain: f32,
) {
    let sfx_frames = sfx_stereo_48k.len() / 2;
    if sfx_frames == 0 {
        return;
    }
    let pitched_len = ((sfx_frames as f32) / pitch).ceil().max(1.0) as usize;
    for offset in 0..pitched_len {
        let dst_frame = start_frame + offset;
        if dst_frame >= total_frames {
            break;
        }
        let src_pos = offset as f32 * pitch;
        let i0 = src_pos.floor() as usize;
        if i0 >= sfx_frames {
            break;
        }
        let i1 = (i0 + 1).min(sfx_frames - 1);
        let frac = src_pos - i0 as f32;

        let l0 = sfx_stereo_48k[i0 * 2];
        let r0 = sfx_stereo_48k[i0 * 2 + 1];
        let l1 = sfx_stereo_48k[i1 * 2];
        let r1 = sfx_stereo_48k[i1 * 2 + 1];

        let l = l0 + (l1 - l0) * frac;
        let r = r0 + (r1 - r0) * frac;

        mix[dst_frame * 2] += l * gain;
        mix[dst_frame * 2 + 1] += r * gain;
    }
}

/// Renders the sample-accurate Click SFX track (backward-compatible helper).
pub fn render_click_sfx_wav(
    output_wav: &Path,
    clicks: &[ClickEvent],
    time_map: &TimelineTimeMap,
    audio: &AudioSettings,
) -> Result<Option<usize>, String> {
    render_studio_sfx_wav(output_wav, clicks, &[], time_map, audio)
}

/// Renders the combined sample-accurate Studio Foley track (Click SFX + optional Zoom Whoosh)
/// to a temporary `48 kHz` 16-bit stereo WAV file.
/// Returns `Ok(Some(events_mixed))` if at least 1 sound event landed inside the exported range,
/// or `Ok(None)` if both click SFX and zoom whoosh are disabled or silent.
pub fn render_studio_sfx_wav(
    output_wav: &Path,
    clicks: &[ClickEvent],
    zooms: &[ZoomSegment],
    time_map: &TimelineTimeMap,
    audio: &AudioSettings,
) -> Result<Option<usize>, String> {
    let want_clicks = audio.click_sfx_enabled
        && audio.click_sfx_volume > 1e-4
        && clicks.iter().any(|c| {
            matches!(c.kind, ClickKind::Down | ClickKind::DoubleClick)
                && time_map.source_to_output(c.t_sec).is_some()
        });

    let want_whoosh = audio.zoom_sfx_enabled
        && audio.zoom_sfx_volume > 1e-4
        && zooms.iter().any(|z| {
            z.zoom > 1.05
                && (time_map.source_to_output(z.start_sec).is_some()
                    || time_map.source_to_output(z.end_sec).is_some())
        });

    if !want_clicks && !want_whoosh {
        return Ok(None);
    }

    let click_pcm = if want_clicks {
        let wav_bytes =
            load_click_sfx_wav_bytes(&audio.click_sfx_preset, audio.click_sfx_path.as_deref())?;
        Some(decode_wav_to_stereo_48k(&wav_bytes)?)
    } else {
        None
    };

    let (whoosh_in_pcm, whoosh_out_pcm) = if want_whoosh {
        if let Some(custom_bytes) = load_zoom_sfx_wav_bytes(audio.zoom_sfx_path.as_deref())? {
            let decoded = decode_wav_to_stereo_48k(&custom_bytes)?;
            (Some(decoded.clone()), Some(decoded))
        } else {
            (
                Some(synthesize_zoom_whoosh_stereo_48k(true)),
                Some(synthesize_zoom_whoosh_stereo_48k(false)),
            )
        }
    } else {
        (None, None)
    };

    let (mixed_f32, count) = mix_sfx_to_stereo_f32(
        click_pcm.as_deref(),
        whoosh_in_pcm.as_deref(),
        whoosh_out_pcm.as_deref(),
        clicks,
        zooms,
        time_map,
        audio,
    );
    if count == 0 {
        return Ok(None);
    }

    let mut writer = Pcm16WavWriter::create(output_wav, MIX_SAMPLE_RATE, 2)
        .map_err(|e| format!("Failed creating studio SFX mix WAV: {e}"))?;

    let mut i16_chunk = Vec::with_capacity(8192);
    for chunk in mixed_f32.chunks(8192) {
        i16_chunk.clear();
        for &s in chunk {
            let clamped = s.clamp(-1.0, 1.0);
            i16_chunk.push((clamped * 32767.0).round() as i16);
        }
        writer
            .write_i16_samples(&i16_chunk)
            .map_err(|e| format!("Failed writing studio SFX PCM samples: {e}"))?;
    }
    writer
        .finalize()
        .map_err(|e| format!("Failed finalizing studio SFX WAV header: {e}"))?;

    Ok(Some(count))
}
