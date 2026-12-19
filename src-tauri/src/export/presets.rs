use std::path::{Path, PathBuf};

use crate::capture::encoder::VideoEncoderKind;
use crate::capture::round_up_even_dimensions;
use crate::export::ExportResolution;
use crate::motion::TimelineTimeMap;
use crate::project::schema::AspectRatio;

/// Hard GitHub drag-and-drop upload limit is 10 MB; target 9.5 MB for comfortable safety margin.
pub const GITHUB_GIF_TARGET_BYTES: u64 = 9_500_000;
pub const GITHUB_GIF_HARD_LIMIT_BYTES: u64 = 10_000_000;

/// Resolves even `(width, height)` output dimensions adapted to `aspect_ratio` and `resolution`.
pub fn resolve_output_dimensions(
    source_width: u32,
    source_height: u32,
    aspect_ratio: AspectRatio,
    resolution: ExportResolution,
) -> (u32, u32) {
    let base_h = match resolution {
        ExportResolution::Source => source_height.max(240),
        ExportResolution::P1080 => 1080,
        ExportResolution::Uhd4K => 2160,
    };
    let (w, h) = aspect_ratio.output_dimensions(source_width, source_height, base_h);
    round_up_even_dimensions(w, h)
}

/// One rung in the adaptive GitHub `<10MB` GIF encoding ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GifBudgetRung {
    pub width: u32,
    pub fps: u32,
    pub max_colors: u16,
}

/// Builds a descending adaptive quality ladder targeting `< 9.5 MB` (strictly `< 10 MB`)
/// without ever re-running GPU compositing.
///
/// For longer clips, skips overly ambitious top rungs whose estimated size would obviously
/// exceed 10 MB, then steps down automatically on actual output byte size until under budget.
pub fn build_gif_budget_ladder(
    output_width: u32,
    output_height: u32,
    duration_sec: f64,
) -> Vec<GifBudgetRung> {
    let max_w = make_even_floor(output_width.min(1280).max(320));
    let aspect = (output_height.max(1) as f64) / (output_width.max(1) as f64);

    let raw_rungs: [(u32, u32, u16); 7] = [
        (1280, 20, 256),
        (1024, 18, 224),
        (900, 15, 192),
        (760, 12, 160),
        (640, 10, 128),
        (520, 8, 96),
        (420, 6, 64),
    ];

    let mut rungs: Vec<GifBudgetRung> = Vec::with_capacity(raw_rungs.len());
    for (w, fps, colors) in raw_rungs {
        let clamped_w = make_even_floor(w.min(max_w).max(240));
        if let Some(prev) = rungs.last() {
            if prev.width == clamped_w && prev.fps == fps && prev.max_colors == colors {
                continue;
            }
        }
        rungs.push(GifBudgetRung {
            width: clamped_w,
            fps,
            max_colors: colors,
        });
    }

    // Heuristic fast-start: estimate rough GIF bytes/sec for typical UI demos so 30s+ clips
    // start closer to their sweet spot rather than wasting time on guaranteed-oversize rungs.
    let dur = duration_sec.max(0.5);
    let mut start_idx = 0usize;
    for (idx, r) in rungs.iter().enumerate() {
        let est_h = (r.width as f64 * aspect).max(120.0);
        // Conservative empirical UI-screencast GIF bytes/frame (~0.045 bytes/pixel for diff-mode palette)
        let est_bytes = dur * (r.fps as f64) * (r.width as f64) * est_h * 0.045;
        if est_bytes <= (GITHUB_GIF_TARGET_BYTES as f64) * 1.45 {
            start_idx = idx;
            break;
        }
        start_idx = idx;
    }

    rungs[start_idx..].to_vec()
}

fn make_even_floor(v: u32) -> u32 {
    let c = v.max(2);
    c - (c % 2)
}

/// High-quality export codec args for final MP4 delivery (higher quality than realtime capture).
pub fn export_mp4_codec_args(encoder: VideoEncoderKind) -> Vec<String> {
    match encoder {
        VideoEncoderKind::Nvenc => vec![
            "-c:v".into(),
            "h264_nvenc".into(),
            "-preset".into(),
            "p4".into(),
            "-rc".into(),
            "vbr".into(),
            "-cq".into(),
            "18".into(),
            "-b:v".into(),
            "0".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ],
        VideoEncoderKind::Amf => vec![
            "-c:v".into(),
            "h264_amf".into(),
            "-quality".into(),
            "quality".into(),
            "-rc".into(),
            "cqp".into(),
            "-qp_i".into(),
            "18".into(),
            "-qp_p".into(),
            "18".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ],
        VideoEncoderKind::Qsv => vec![
            "-c:v".into(),
            "h264_qsv".into(),
            "-preset".into(),
            "medium".into(),
            "-global_quality".into(),
            "18".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ],
        VideoEncoderKind::Libx264 => vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "medium".into(),
            "-crf".into(),
            "18".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ],
    }
}

/// Builds FFmpeg arguments to decode `raw.mp4` over `[trim_start, trim_end]` into raw RGBA frames on `pipe:1`.
pub fn build_raw_rgba_decode_args(
    raw_video_path: &Path,
    trim_start_sec: f64,
    duration_sec: f64,
    out_fps: u32,
) -> Vec<String> {
    vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-ss".into(),
        format!("{:.6}", trim_start_sec.max(0.0)),
        "-t".into(),
        format!("{:.6}", duration_sec.max(0.05)),
        "-i".into(),
        raw_video_path.to_string_lossy().into_owned(),
        "-vf".into(),
        format!("fps={}", out_fps.max(1)),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgba".into(),
        "pipe:1".into(),
    ]
}

/// Builds FFmpeg arguments for final MP4 encoding from composited RGBA `pipe:0`
/// with 0, 1, or 2 synchronized trimmed audio tracks (`system_audio.wav`, `mic_audio.wav`).
#[allow(clippy::too_many_arguments)]
pub fn build_mp4_export_args(
    width: u32,
    height: u32,
    fps: u32,
    encoder: VideoEncoderKind,
    audio_tracks: &[PathBuf],
    trim_start_sec: f64,
    trim_end_sec: f64,
    output_path: &Path,
) -> Vec<String> {
    let mut args = vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pixel_format".into(),
        "rgba".into(),
        "-video_size".into(),
        format!("{width}x{height}"),
        "-framerate".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ];

    let active_audio: Vec<&PathBuf> = audio_tracks.iter().take(2).collect();
    for track in &active_audio {
        args.push("-i".into());
        args.push(track.to_string_lossy().into_owned());
    }

    let start = trim_start_sec.max(0.0);
    let end = trim_end_sec.max(start + 0.05);

    match active_audio.len() {
        0 => {
            args.push("-map".into());
            args.push("0:v".into());
            args.extend(export_mp4_codec_args(encoder));
            args.push("-an".into());
        }
        1 => {
            args.push("-filter_complex".into());
            args.push(format!(
                "[1:a]atrim=start={start:.6}:end={end:.6},asetpts=PTS-STARTPTS[aout]"
            ));
            args.push("-map".into());
            args.push("0:v".into());
            args.push("-map".into());
            args.push("[aout]".into());
            args.extend(export_mp4_codec_args(encoder));
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-shortest".into(),
            ]);
        }
        _ => {
            args.push("-filter_complex".into());
            args.push(format!(
                "[1:a]atrim=start={start:.6}:end={end:.6},asetpts=PTS-STARTPTS[a1];[2:a]atrim=start={start:.6}:end={end:.6},asetpts=PTS-STARTPTS[a2];[a1][a2]amix=inputs=2:duration=longest:dropout_transition=0[aout]"
            ));
            args.push("-map".into());
            args.push("0:v".into());
            args.push("-map".into());
            args.push("[aout]".into());
            args.extend(export_mp4_codec_args(encoder));
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-shortest".into(),
            ]);
        }
    }

    args.extend([
        "-r".into(),
        fps.to_string(),
        "-movflags".into(),
        "+faststart".into(),
        output_path.to_string_lossy().into_owned(),
    ]);

    args
}

/// Builds FFmpeg arguments for final MP4 encoding supporting trim ranges,
/// optional non-destructive `TimelineTimeMap` dead-air speed-up segments (`atempo` + `concat`),
/// and an optional pre-aligned Click SFX WAV track (`amix=...:normalize=0` so clicks never duck system/mic audio).
#[allow(clippy::too_many_arguments)]
pub fn build_mp4_export_args_with_timemap(
    width: u32,
    height: u32,
    fps: u32,
    encoder: VideoEncoderKind,
    audio_tracks: &[PathBuf],
    click_sfx_track: Option<&Path>,
    time_map: &TimelineTimeMap,
    output_path: &Path,
) -> Vec<String> {
    if !time_map.has_speed_changes() && click_sfx_track.is_none() {
        return build_mp4_export_args(
            width,
            height,
            fps,
            encoder,
            audio_tracks,
            time_map.trim_start(),
            time_map.trim_end(),
            output_path,
        );
    }

    let mut args = vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pixel_format".into(),
        "rgba".into(),
        "-video_size".into(),
        format!("{width}x{height}"),
        "-framerate".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ];

    let active_audio: Vec<&PathBuf> = audio_tracks.iter().take(2).collect();
    for track in &active_audio {
        args.push("-i".into());
        args.push(track.to_string_lossy().into_owned());
    }

    let sfx_input_idx = if let Some(sfx) = click_sfx_track {
        let idx = 1 + active_audio.len();
        args.push("-i".into());
        args.push(sfx.to_string_lossy().into_owned());
        Some(idx)
    } else {
        None
    };

    let total_audio = active_audio.len() + usize::from(sfx_input_idx.is_some());

    match (active_audio.len(), sfx_input_idx) {
        (0, None) => {
            args.push("-map".into());
            args.push("0:v".into());
            args.extend(export_mp4_codec_args(encoder));
            args.push("-an".into());
        }
        (0, Some(sfx_idx)) => {
            // Click SFX is already sample-aligned to output timeline [0..output_duration]
            args.push("-map".into());
            args.push("0:v".into());
            args.push("-map".into());
            args.push(format!("{sfx_idx}:a"));
            args.extend(export_mp4_codec_args(encoder));
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-shortest".into(),
            ]);
        }
        (1, None) => {
            let filter = build_audio_timemap_filter(1, time_map, "aout");
            args.push("-filter_complex".into());
            args.push(filter);
            args.push("-map".into());
            args.push("0:v".into());
            args.push("-map".into());
            args.push("[aout]".into());
            args.extend(export_mp4_codec_args(encoder));
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-shortest".into(),
            ]);
        }
        _ => {
            // 2+ audio tracks (system/mic + optional pre-aligned click_sfx_mix.wav)
            // Use `normalize=0` so adding click Foley NEVER lowers system/mic loudness.
            let mut filter_parts: Vec<String> = Vec::new();
            let mut mix_inputs = String::new();
            for i in 0..active_audio.len() {
                let in_idx = i + 1;
                let lbl = format!("a{in_idx}");
                filter_parts.push(build_audio_timemap_filter(in_idx, time_map, &lbl));
                mix_inputs.push_str(&format!("[{lbl}]"));
            }
            if let Some(sfx_idx) = sfx_input_idx {
                mix_inputs.push_str(&format!("[{sfx_idx}:a]"));
            }
            filter_parts.push(format!(
                "{mix_inputs}amix=inputs={total_audio}:duration=longest:dropout_transition=0:normalize=0[aout]"
            ));

            args.push("-filter_complex".into());
            args.push(filter_parts.join(";"));
            args.push("-map".into());
            args.push("0:v".into());
            args.push("-map".into());
            args.push("[aout]".into());
            args.extend(export_mp4_codec_args(encoder));
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-shortest".into(),
            ]);
        }
    }

    args.extend([
        "-r".into(),
        fps.to_string(),
        "-movflags".into(),
        "+faststart".into(),
        output_path.to_string_lossy().into_owned(),
    ]);

    args
}

fn build_atempo_chain(speed: f64) -> String {
    let mut rem = speed.clamp(0.5, 8.0);
    if (rem - 1.0).abs() < 1e-3 {
        return String::new();
    }
    let mut stages = Vec::new();
    while rem > 2.0 + 1e-4 {
        stages.push("atempo=2.000000".to_string());
        rem /= 2.0;
    }
    while rem < 0.5 - 1e-4 {
        stages.push("atempo=0.500000".to_string());
        rem /= 0.5;
    }
    if (rem - 1.0).abs() >= 1e-3 {
        stages.push(format!("atempo={rem:.6}"));
    }
    if stages.is_empty() {
        String::new()
    } else {
        format!(",{}", stages.join(","))
    }
}

fn build_audio_timemap_filter(
    input_idx: usize,
    time_map: &TimelineTimeMap,
    out_label: &str,
) -> String {
    let spans = time_map.spans();
    if spans.len() == 1 {
        let sp = spans[0];
        let tempo = build_atempo_chain(sp.speed);
        return format!(
            "[{input_idx}:a]atrim=start={:.6}:end={:.6},asetpts=PTS-STARTPTS{tempo}[{out_label}]",
            sp.src_start, sp.src_end
        );
    }

    let mut parts = Vec::with_capacity(spans.len() + 1);
    let mut concat_inputs = String::new();
    for (i, sp) in spans.iter().enumerate() {
        let lbl = format!("t{input_idx}_{i}");
        let tempo = build_atempo_chain(sp.speed);
        parts.push(format!(
            "[{input_idx}:a]atrim=start={:.6}:end={:.6},asetpts=PTS-STARTPTS{tempo}[{lbl}]",
            sp.src_start, sp.src_end
        ));
        concat_inputs.push_str(&format!("[{lbl}]"));
    }
    parts.push(format!(
        "{concat_inputs}concat=n={}:v=0:a=1[{out_label}]",
        spans.len()
    ));
    parts.join(";")
}

/// Fast near-lossless temporary intermediate clip for GitHub GIF two-pass budget retries
/// so `wgpu` compositing runs strictly ONCE.
pub fn build_gif_intermediate_args(
    width: u32,
    height: u32,
    fps: u32,
    encoder: VideoEncoderKind,
    intermediate_path: &Path,
) -> Vec<String> {
    let mut args = vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pixel_format".into(),
        "rgba".into(),
        "-video_size".into(),
        format!("{width}x{height}"),
        "-framerate".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ];
    args.extend(encoder.capture_codec_args().into_iter().map(String::from));
    args.extend([
        "-an".into(),
        intermediate_path.to_string_lossy().into_owned(),
    ]);
    args
}

/// Two-pass GIF Pass 1: generates an optimal `stats_mode=diff` palette PNG from the intermediate clip.
pub fn build_gif_palettegen_args(
    intermediate_path: &Path,
    rung: GifBudgetRung,
    palette_path: &Path,
) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-i".into(),
        intermediate_path.to_string_lossy().into_owned(),
        "-vf".into(),
        format!(
            "fps={},scale={}:-1:flags=lanczos,palettegen=max_colors={}:stats_mode=diff",
            rung.fps, rung.width, rung.max_colors
        ),
        palette_path.to_string_lossy().into_owned(),
    ]
}

/// Two-pass GIF Pass 2: applies `paletteuse` with `dither=sierra2_4a` & rectangular diff encoding.
pub fn build_gif_paletteuse_args(
    intermediate_path: &Path,
    palette_path: &Path,
    rung: GifBudgetRung,
    output_path: &Path,
) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-i".into(),
        intermediate_path.to_string_lossy().into_owned(),
        "-i".into(),
        palette_path.to_string_lossy().into_owned(),
        "-lavfi".into(),
        format!(
            "fps={},scale={}:-1:flags=lanczos[x];[x][1:v]paletteuse=dither=sierra2_4a:diff_mode=rectangle",
            rung.fps, rung.width
        ),
        "-loop".into(),
        "0".into(),
        output_path.to_string_lossy().into_owned(),
    ]
}

/// High-quality animated WebP export from composited RGBA `pipe:0`.
pub fn build_webp_export_args(
    width: u32,
    height: u32,
    fps: u32,
    quality: u8,
    output_path: &Path,
) -> Vec<String> {
    let q = quality.clamp(10, 100);
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pixel_format".into(),
        "rgba".into(),
        "-video_size".into(),
        format!("{width}x{height}"),
        "-framerate".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
        "-c:v".into(),
        "libwebp_anim".into(),
        "-lossless".into(),
        "0".into(),
        "-compression_level".into(),
        "4".into(),
        "-q:v".into(),
        q.to_string(),
        "-loop".into(),
        "0".into(),
        "-preset".into(),
        "default".into(),
        "-an".into(),
        output_path.to_string_lossy().into_owned(),
    ]
}
