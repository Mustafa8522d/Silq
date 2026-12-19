use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::capture::audio::Pcm16WavWriter;
use crate::capture::encoder::{
    resolve_binary_by_priority, RawVideoPipeEncoder, VideoEncoderKind,
};
use crate::export::clipboard::{
    build_cf_hdrop_payload, strip_verbatim_prefix, DROPFILES_HEADER_SIZE,
};
use crate::export::ffmpeg::{check_ffmpeg_status, probe_media_file};
use crate::export::ffmpeg_setup::extract_ffmpeg_binaries_from_zip;
use crate::export::pipeline::run_export_pipeline;
use crate::export::presets::{
    build_gif_budget_ladder, build_gif_palettegen_args, build_gif_paletteuse_args,
    build_mp4_export_args, build_mp4_export_args_with_timemap, build_webp_export_args,
    resolve_output_dimensions, GifBudgetRung, GITHUB_GIF_HARD_LIMIT_BYTES,
};
use crate::export::sfx_mixer::{
    decode_wav_to_stereo_48k, deterministic_click_variation, mix_clicks_to_stereo_f32,
    mix_sfx_to_stereo_f32, synthesize_zoom_whoosh_stereo_48k, CLICK_DEEP_WAV, CLICK_DEFAULT_WAV,
    CLICK_SHARP_WAV, LIMITER_CEILING, MIX_SAMPLE_RATE,
};
use crate::export::{ExportError, ExportFormat, ExportRequest, ExportResolution, ExportStage};
use crate::motion::{plan_auto_zoom, TimelineTimeMap};
use crate::project::schema::{
    AspectRatio, AudioSettings, BackgroundStyle, ClickEvent, ClickKind, CursorKind, CursorSample,
    MouseButton, ProjectSettings, RecordingEvents, SpeedSegment, TrimRange, ZoomSegment,
    ZoomTriggerReason,
};
use crate::project::storage::ProjectBundle;

#[test]
fn adaptive_gif_budget_ladder_steps_down_cleanly_for_short_and_long_clips() {
    // Short 5s 1080p clip starts at crisp 1280px @ 20fps and steps monotonically down
    let short_ladder = build_gif_budget_ladder(1920, 1080, 5.0);
    assert!(short_ladder.len() >= 5);
    assert_eq!(short_ladder[0].width, 1280);
    assert_eq!(short_ladder[0].fps, 20);
    assert_eq!(short_ladder[0].max_colors, 256);

    for pair in short_ladder.windows(2) {
        assert!(pair[0].width >= pair[1].width);
        assert!(pair[0].fps >= pair[1].fps);
        assert!(pair[0].max_colors >= pair[1].max_colors);
        assert_eq!(pair[0].width % 2, 0);
        assert_eq!(pair[1].width % 2, 0);
    }

    // Long 45s clip fast-starts lower in the ladder so it doesn't waste time on guaranteed-oversize rungs
    let long_ladder = build_gif_budget_ladder(1920, 1080, 45.0);
    assert!(!long_ladder.is_empty());
    assert!(
        long_ladder[0].width < 1280 || long_ladder[0].fps < 20,
        "Long clip should skip top oversize rung, got {:?}",
        long_ladder[0]
    );

    // Small 640x360 clip clamps width <= 640 and stays even
    let small_ladder = build_gif_budget_ladder(640, 360, 4.0);
    assert!(small_ladder.iter().all(|r| r.width <= 640 && r.width % 2 == 0));
}

#[test]
fn ffmpeg_arg_builders_cover_mp4_audio_variants_gif_twopass_and_webp() {
    // Resolution adaptation across all aspect ratios (always even)
    assert_eq!(
        resolve_output_dimensions(1920, 1080, AspectRatio::Ratio16x9, ExportResolution::P1080),
        (1920, 1080)
    );
    assert_eq!(
        resolve_output_dimensions(1920, 1080, AspectRatio::Ratio9x16, ExportResolution::P1080),
        (1080, 1920)
    );
    assert_eq!(
        resolve_output_dimensions(1920, 1080, AspectRatio::Ratio1x1, ExportResolution::P1080),
        (1080, 1080)
    );
    assert_eq!(
        resolve_output_dimensions(1920, 1080, AspectRatio::Ratio16x9, ExportResolution::Uhd4K),
        (3840, 2160)
    );
    assert_eq!(
        resolve_output_dimensions(1365, 767, AspectRatio::Native, ExportResolution::Source),
        (1366, 768)
    );

    let out_mp4 = Path::new("out.mp4");

    // 0 audio tracks
    let args_no_audio =
        build_mp4_export_args(1920, 1080, 60, VideoEncoderKind::Nvenc, &[], 0.5, 4.5, out_mp4);
    assert!(args_no_audio.contains(&"-an".to_string()));
    assert!(args_no_audio.contains(&"h264_nvenc".to_string()));
    assert!(args_no_audio.contains(&"yuv420p".to_string()));
    assert!(args_no_audio.contains(&"+faststart".to_string()));

    // 1 audio track (trimmed cleanly)
    let sys_wav = PathBuf::from("system_audio.wav");
    let args_one_audio = build_mp4_export_args(
        1920,
        1080,
        60,
        VideoEncoderKind::Libx264,
        std::slice::from_ref(&sys_wav),
        1.25,
        5.75,
        out_mp4,
    );
    assert!(args_one_audio.contains(&"-filter_complex".to_string()));
    assert!(args_one_audio
        .iter()
        .any(|a| a.contains("atrim=start=1.250000:end=5.750000,asetpts=PTS-STARTPTS[aout]")));
    assert!(args_one_audio.contains(&"aac".to_string()));
    assert!(args_one_audio.contains(&"192k".to_string()));
    assert!(args_one_audio.contains(&"-shortest".to_string()));

    // 2 audio tracks (system + mic trimmed and amix'd)
    let mic_wav = PathBuf::from("mic_audio.wav");
    let args_two_audio = build_mp4_export_args(
        1920,
        1080,
        60,
        VideoEncoderKind::Amf,
        &[sys_wav, mic_wav],
        0.25,
        3.5,
        out_mp4,
    );
    assert!(args_two_audio.iter().any(|a| {
        a.contains("[1:a]atrim=start=0.250000:end=3.500000")
            && a.contains("[2:a]atrim=start=0.250000:end=3.500000")
            && a.contains("amix=inputs=2:duration=longest:dropout_transition=0[aout]")
    }));

    // GIF two-pass palettegen + paletteuse
    let rung = GifBudgetRung {
        width: 900,
        fps: 15,
        max_colors: 192,
    };
    let pal_args = build_gif_palettegen_args(Path::new("tmp.mp4"), rung, Path::new("pal.png"));
    assert!(pal_args.iter().any(|a| {
        a.contains("fps=15,scale=900:-1:flags=lanczos,palettegen=max_colors=192:stats_mode=diff")
    }));
    let use_args = build_gif_paletteuse_args(
        Path::new("tmp.mp4"),
        Path::new("pal.png"),
        rung,
        Path::new("demo.gif"),
    );
    assert!(use_args
        .iter()
        .any(|a| a.contains("paletteuse=dither=sierra2_4a:diff_mode=rectangle")));
    assert!(use_args.contains(&"-loop".to_string()));

    // Animated WebP
    let webp_args = build_webp_export_args(1280, 720, 24, 82, Path::new("demo.webp"));
    assert!(webp_args.contains(&"libwebp_anim".to_string()));
    assert!(webp_args.contains(&"82".to_string()));
    assert!(webp_args.contains(&"-loop".to_string()));
}

#[test]
fn cf_hdrop_payload_strips_verbatim_prefix_and_encodes_valid_dropfiles() {
    // 1. Extended verbatim prefix stripping (critical for Discord / Slack / Chrome / X paste)
    assert_eq!(
        strip_verbatim_prefix(Path::new(r"\\?\C:\Users\dev\Videos\Silq Demo.mp4")),
        r"C:\Users\dev\Videos\Silq Demo.mp4"
    );
    assert_eq!(
        strip_verbatim_prefix(Path::new(r"\\?\UNC\studio-nas\exports\demo.gif")),
        r"\\studio-nas\exports\demo.gif"
    );
    assert_eq!(
        strip_verbatim_prefix(Path::new(r"D:\Exports\clip.webp")),
        r"D:\Exports\clip.webp"
    );

    // 2. Binary DROPFILES layout check (does NOT mutate the developer's live OS clipboard)
    let stripped = strip_verbatim_prefix(Path::new(r"\\?\C:\Users\dev\My Demo — 60fps.mp4"));
    let payload = build_cf_hdrop_payload(std::slice::from_ref(&stripped));

    assert!(payload.len() > DROPFILES_HEADER_SIZE + 4);

    let p_files = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let pt_x = i32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
    let pt_y = i32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
    let f_nc = i32::from_le_bytes([payload[12], payload[13], payload[14], payload[15]]);
    let f_wide = i32::from_le_bytes([payload[16], payload[17], payload[18], payload[19]]);

    assert_eq!(p_files, 20);
    assert_eq!((pt_x, pt_y), (0, 0));
    assert_eq!(f_nc, 0);
    assert_eq!(f_wide, 1, "DROPFILES.fWide must be TRUE (1) for UTF-16LE");

    // Decode UTF-16LE tail and verify exact path + double-NUL termination
    let u16_units: Vec<u16> = payload[DROPFILES_HEADER_SIZE..]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let len = u16_units.len();
    assert!(len >= 3);
    assert_eq!(u16_units[len - 1], 0, "Missing final list-terminating NUL");
    assert_eq!(u16_units[len - 2], 0, "Missing per-path NUL terminator");

    let decoded = String::from_utf16(&u16_units[..len - 2]).expect("valid UTF-16");
    assert_eq!(decoded, r"C:\Users\dev\My Demo — 60fps.mp4");
    assert!(!decoded.starts_with(r"\\?\"));
}

#[test]
fn e2e_export_pipeline_mp4_gif_and_webp_with_trimmed_audio_and_ffprobe() {
    let status = check_ffmpeg_status();
    println!("=== Silq Phase 4 FFmpeg Status ===");
    println!("Available  : {}", status.available);
    println!("Binary     : {:?}", status.ffmpeg_path);
    println!("FFprobe    : {:?}", status.ffprobe_path);
    println!("Version    : {:?}", status.version);
    println!("Encoder    : {}", status.detected_encoder);
    if !status.available {
        eprintln!("[skip] e2e_export_pipeline_mp4_gif_and_webp_with_trimmed_audio_and_ffprobe: ffmpeg unavailable");
        return;
    }

    let work_dir =
        std::env::temp_dir().join(format!("silq_phase4_e2e_{}", uuid::Uuid::new_v4()));
    let bundle = ProjectBundle::new(&work_dir);
    bundle.ensure_dir().expect("create temp project dir");

    // 1. Synthesize a real 2.0-second 640x360 @ 60fps raw.mp4 (120 frames with moving UI accent bar)
    let src_w = 640u32;
    let src_h = 360u32;
    let fps = 60u32;
    let total_src_frames = 120usize;

    {
        let mut enc = RawVideoPipeEncoder::spawn(src_w, src_h, fps, &bundle.raw_video_path())
            .expect("spawn synthetic raw.mp4 encoder");
        let mut bgra = vec![0u8; (src_w as usize) * (src_h as usize) * 4];
        for f in 0..total_src_frames {
            // Dark studio UI surface (#101217 in BGRA)
            for px in bgra.chunks_exact_mut(4) {
                px[0] = 23; // B
                px[1] = 18; // G
                px[2] = 16; // R
                px[3] = 255;
            }
            // Moving accent card so frames change realistically across time
            let bar_x = 60 + (f * 3) % 360;
            for y in 120..210 {
                for x in bar_x..(bar_x + 140).min(src_w as usize) {
                    let idx = (y * src_w as usize + x) * 4;
                    bgra[idx] = 255; // B
                    bgra[idx + 1] = 140; // G
                    bgra[idx + 2] = 79; // R
                    bgra[idx + 3] = 255;
                }
            }
            enc.write_bgra_frame(&bgra).expect("write raw frame");
        }
        enc.finish().expect("finalize synthetic raw.mp4");
    }

    // 2. Synthesize a real 2.0-second 48kHz stereo system_audio.wav (440Hz sine tone)
    {
        let sample_rate = 48_000u32;
        let total_samples = sample_rate as usize * 2;
        let mut wav = Pcm16WavWriter::create(&bundle.system_audio_path(), sample_rate, 2)
            .expect("create synthetic system_audio.wav");
        let mut samples = Vec::with_capacity(total_samples * 2);
        for i in 0..total_samples {
            let t = i as f32 / sample_rate as f32;
            let s = ((2.0 * PI * 440.0 * t).sin() * 6000.0) as i16;
            samples.push(s);
            samples.push(s);
        }
        wav.write_i16_samples(&samples).expect("write audio tone");
        wav.finalize().expect("finalize wav");
    }

    // 3. Write synchronized events.json + trimmed project.json (trim: 0.25s -> 1.75s = 1.50s)
    let mut cursor_samples = Vec::new();
    for i in 0..=120 {
        let t = i as f64 / 60.0;
        cursor_samples.push(CursorSample {
            t_sec: t,
            x: 0.20 + 0.55 * (t / 2.0),
            y: 0.45 + 0.10 * (t * 2.0).sin(),
            button_down: false,
            cursor_kind: CursorKind::Arrow,
        });
    }
    let events = RecordingEvents {
        source_width: src_w,
        source_height: src_h,
        fps: 60.0,
        duration_sec: 2.0,
        dpi_scale: 1.0,
        cursor_samples,
        click_events: vec![ClickEvent {
            t_sec: 0.85,
            x: 0.48,
            y: 0.46,
            button: MouseButton::Left,
            kind: ClickKind::Down,
            drag_distance: 0.0,
        }],
        ..Default::default()
    };

    let mut project = ProjectSettings {
        name: "Phase 4 E2E Demo".to_string(),
        aspect_ratio: AspectRatio::Ratio16x9,
        background: BackgroundStyle::preset("obsidian_mist"),
        trim: TrimRange {
            in_sec: 0.25,
            out_sec: 1.75,
        },
        ..Default::default()
    };
    project.zoom_segments = plan_auto_zoom(&events, &project.motion);

    bundle.save_events(&events).expect("save events.json");
    bundle.save_project(&project).expect("save project.json");

    // --- Export 1: MP4 60fps with trimmed AAC audio ---
    let mp4_out = work_dir.join("export_demo.mp4");
    let mp4_req = ExportRequest {
        project_dir: work_dir.clone(),
        output_path: mp4_out.clone(),
        format: ExportFormat::Mp4,
        resolution: ExportResolution::Source,
        fps: 60,
        webp_quality: 82,
        include_system_audio: true,
        include_mic_audio: true,
        project_override: None,
    };
    let is_ci = std::env::var("CI").is_ok();
    let mut saw_mp4_progress = false;
    let mp4_res = match run_export_pipeline(&mp4_req, Arc::new(AtomicBool::new(false)), |p| {
        if p.stage == ExportStage::Completed {
            saw_mp4_progress = true;
        }
    }) {
        Ok(r) => r,
        Err(ExportError::Compositor(e)) if is_ci => {
            eprintln!("[skip] e2e_export_pipeline_mp4_gif_and_webp_with_trimmed_audio_and_ffprobe: no wgpu adapter in CI ({e})");
            let _ = std::fs::remove_dir_all(&work_dir);
            return;
        }
        Err(e) => panic!("MP4 60fps export failed: {e}"),
    };

    assert!(saw_mp4_progress);
    assert!(mp4_out.is_file());
    assert!(mp4_res.file_size_bytes > 2_000);
    // System audio track + default-enabled Click SFX track (click at 0.85s falls inside [0.25, 1.75])
    assert_eq!(mp4_res.audio_tracks_muxed, 2);

    // Ensure temporary click SFX WAV was cleaned up via RAII guard
    let sfx_leftovers: Vec<String> = std::fs::read_dir(&work_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".silq_sfx_"))
        .collect();
    assert!(
        sfx_leftovers.is_empty(),
        "Temp click SFX WAV was not cleaned up: {sfx_leftovers:?}"
    );

    // Validate MP4 via ffprobe: video (h264) + audio (aac) + trimmed ~1.50s duration
    let probed = probe_media_file(&mp4_out).expect("ffprobe exported MP4");
    let has_video = probed
        .streams
        .iter()
        .any(|s| s.codec_type == "video" && s.codec_name == "h264");
    let has_aac = probed
        .streams
        .iter()
        .any(|s| s.codec_type == "audio" && s.codec_name == "aac");
    assert!(has_video, "Exported MP4 missing h264 video stream: {:?}", probed.streams);
    assert!(has_aac, "Exported MP4 missing AAC audio stream: {:?}", probed.streams);
    assert!(
        (probed.duration_sec - 1.50).abs() <= 0.18,
        "Expected trimmed MP4 duration ~1.50s, ffprobe reported {:.3}s",
        probed.duration_sec
    );

    // --- Export 2: GitHub README GIF (< 10MB, single GPU pass + two-pass palette) ---
    let gif_out = work_dir.join("export_demo.gif");
    let gif_req = ExportRequest {
        project_dir: work_dir.clone(),
        output_path: gif_out.clone(),
        format: ExportFormat::GithubGif,
        resolution: ExportResolution::Source,
        fps: 20,
        webp_quality: 82,
        include_system_audio: false,
        include_mic_audio: false,
        project_override: None,
    };
    let gif_res = run_export_pipeline(&gif_req, Arc::new(AtomicBool::new(false)), |_| {})
        .expect("GitHub GIF export failed");

    assert!(gif_out.is_file());
    assert!(gif_res.file_size_bytes > 500);
    assert!(
        gif_res.file_size_bytes < GITHUB_GIF_HARD_LIMIT_BYTES,
        "GitHub GIF must stay strictly < 10MB, got {} bytes",
        gif_res.file_size_bytes
    );
    let gif_header = std::fs::read(&gif_out).expect("read gif");
    assert!(
        gif_header.starts_with(b"GIF89a") || gif_header.starts_with(b"GIF87a"),
        "Exported GIF missing GIF header"
    );

    // Verify all temporary intermediate & palette files were cleaned up
    let leftovers: Vec<String> = std::fs::read_dir(&work_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".silq_gif_"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "Temp GIF files were not cleaned up: {leftovers:?}"
    );

    // --- Export 3: Animated WebP ---
    let webp_out = work_dir.join("export_demo.webp");
    let webp_req = ExportRequest {
        project_dir: work_dir.clone(),
        output_path: webp_out.clone(),
        format: ExportFormat::Webp,
        resolution: ExportResolution::Source,
        fps: 20,
        webp_quality: 80,
        include_system_audio: false,
        include_mic_audio: false,
        project_override: None,
    };
    let webp_res = run_export_pipeline(&webp_req, Arc::new(AtomicBool::new(false)), |_| {})
        .expect("Animated WebP export failed");

    assert!(webp_out.is_file());
    assert!(webp_res.file_size_bytes > 500);
    let webp_bytes = std::fs::read(&webp_out).expect("read webp");
    assert_eq!(&webp_bytes[0..4], b"RIFF");
    assert_eq!(&webp_bytes[8..12], b"WEBP");

    println!("=== Silq Phase 4 E2E Export Verification Report ===");
    println!(
        "MP4 60fps  : {}x{} @ {}fps | {:.2}s (probed {:.2}s, h264+aac) | {} bytes | {:.2}s elapsed | {}",
        mp4_res.width,
        mp4_res.height,
        mp4_res.fps,
        mp4_res.duration_sec,
        probed.duration_sec,
        mp4_res.file_size_bytes,
        mp4_res.elapsed_sec,
        mp4_res.encoder_used
    );
    println!(
        "GitHub GIF : {}x{} @ {}fps | {} bytes (<10MB) | {:.2}s elapsed | {}",
        gif_res.width,
        gif_res.height,
        gif_res.fps,
        gif_res.file_size_bytes,
        gif_res.elapsed_sec,
        gif_res.gif_budget_note.as_deref().unwrap_or("")
    );
    println!(
        "Anim WebP  : {}x{} @ {}fps | {} bytes | {:.2}s elapsed | {}",
        webp_res.width,
        webp_res.height,
        webp_res.fps,
        webp_res.file_size_bytes,
        webp_res.elapsed_sec,
        webp_res.encoder_used
    );

    let _ = std::fs::remove_dir_all(&work_dir);
}

#[test]
fn sfx_mixer_decodes_bundled_wavs_and_resamples_44100_to_48k_stereo() {
    // 1. Decode all 3 bundled real Foley WAV presets (48 kHz stereo PCM16)
    for (name, bytes) in [
        ("default", CLICK_DEFAULT_WAV),
        ("sharp", CLICK_SHARP_WAV),
        ("deep", CLICK_DEEP_WAV),
    ] {
        let pcm = decode_wav_to_stereo_48k(bytes)
            .unwrap_or_else(|e| panic!("Failed decoding bundled {name} WAV: {e}"));
        assert!(pcm.len() >= 1000 && pcm.len() % 2 == 0, "{name} stereo buffer too short");
        let peak = pcm.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
        assert!(
            peak > 0.15 && peak <= 1.0,
            "Expected clean audible Foley peak for {name}, got {peak:.4}"
        );
    }

    // 2. Synthesize a 44.1 kHz mono PCM16 WAV (441 frames = 10ms) and verify resampling to 48 kHz stereo
    let src_sr = 44_100u32;
    let src_frames = 441usize;
    let mut wav_bytes = Vec::new();
    let data_bytes = (src_frames * 2) as u32;
    wav_bytes.extend_from_slice(b"RIFF");
    wav_bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav_bytes.extend_from_slice(b"WAVE");
    wav_bytes.extend_from_slice(b"fmt ");
    wav_bytes.extend_from_slice(&16u32.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav_bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav_bytes.extend_from_slice(&src_sr.to_le_bytes());
    wav_bytes.extend_from_slice(&(src_sr * 2).to_le_bytes()); // byte rate
    wav_bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav_bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav_bytes.extend_from_slice(b"data");
    wav_bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..src_frames {
        let s = ((2.0 * PI * 1000.0 * (i as f32 / src_sr as f32)).sin() * 16_000.0) as i16;
        wav_bytes.extend_from_slice(&s.to_le_bytes());
    }

    let resampled = decode_wav_to_stereo_48k(&wav_bytes).expect("resample 44.1k mono -> 48k stereo");
    let out_frames = resampled.len() / 2;
    assert!(
        (out_frames as i32 - 480).abs() <= 2,
        "Expected ~480 frames at 48kHz for 10ms clip, got {out_frames}"
    );
    // Mono input must duplicate symmetrically across L and R
    for frame in resampled.chunks_exact(2) {
        assert!((frame[0] - frame[1]).abs() < 1e-6);
    }
}

#[test]
fn sfx_mixer_places_clicks_sample_accurately_respects_trim_and_soft_limits() {
    let default_pcm = decode_wav_to_stereo_48k(CLICK_DEFAULT_WAV).expect("decode default wav");

    // 1. Deterministic humanization bounds & double-click accent
    let (p0a, g0a) = deterministic_click_variation(7, false, true, true);
    let (p0b, g0b) = deterministic_click_variation(7, false, true, true);
    assert_eq!(p0a, p0b);
    assert_eq!(g0a, g0b);
    for idx in 0..64u32 {
        let (p, g) = deterministic_click_variation(idx, false, true, true);
        assert!((0.97..=1.03).contains(&p), "pitch {p} out of [0.97, 1.03]");
        assert!((0.88..=1.06).contains(&g), "gain {g} out of [0.88, 1.06]");
    }
    let (p_crisp, g_crisp) = deterministic_click_variation(3, false, false, false);
    assert_eq!((p_crisp, g_crisp), (1.0, 1.0));
    let (p_dbl, g_dbl) = deterministic_click_variation(3, true, false, true);
    assert!(p_dbl > 1.02 && g_dbl > 1.15);

    // 2. Sample-accurate placement inside trim [1.0, 4.0], skipping clicks at 0.5s and 4.5s
    let time_map = TimelineTimeMap::new(1.0, 4.0, &[]);
    let mk_click = |t: f64| ClickEvent {
        t_sec: t,
        x: 0.5,
        y: 0.5,
        button: MouseButton::Left,
        kind: ClickKind::Down,
        drag_distance: 0.0,
    };
    let clicks = vec![
        mk_click(0.50), // before trim_start -> skipped
        mk_click(2.00), // output_t = 1.00s -> sample 48_000
        mk_click(3.25), // output_t = 2.25s -> sample 108_000
        mk_click(4.50), // after trim_end -> skipped
    ];
    let audio = AudioSettings {
        click_sfx_enabled: true,
        click_sfx_volume: 0.55,
        click_sfx_humanize: false,
        click_sfx_double_accent: true,
        click_sfx_preset: "default".to_string(),
        click_sfx_path: None,
        ..Default::default()
    };

    let (mix, count) = mix_clicks_to_stereo_f32(&default_pcm, &clicks, &time_map, &audio);
    assert_eq!(count, 2, "Only the 2 in-range clicks should be mixed");

    let sr = MIX_SAMPLE_RATE as usize;
    // Before first click at t_out=1.0s (frame 48_000), buffer must be completely silent
    let pre_peak = mix[..(sr - 4) * 2]
        .iter()
        .fold(0.0_f32, |m, &s| m.max(s.abs()));
    assert_eq!(pre_peak, 0.0, "Expected silence before first click onset");

    // Immediately after onset at 1.0s (frames 48_000..48_800), click energy must appear
    let first_click_peak = mix[(sr * 2)..((sr + 800) * 2)]
        .iter()
        .fold(0.0_f32, |m, &s| m.max(s.abs()));
    assert!(
        first_click_peak > 0.08,
        "Expected click impulse at 1.00s, got peak {first_click_peak:.5}"
    );

    // Second click at t_out=2.25s (frame 108_000)
    let second_start = (2.25 * MIX_SAMPLE_RATE as f64) as usize;
    let before_second = mix[((second_start - 1000) * 2)..((second_start - 4) * 2)]
        .iter()
        .fold(0.0_f32, |m, &s| m.max(s.abs()));
    let at_second = mix[(second_start * 2)..((second_start + 800) * 2)]
        .iter()
        .fold(0.0_f32, |m, &s| m.max(s.abs()));
    assert!(before_second < 1e-4, "Expected silence right before second click");
    assert!(at_second > 0.08, "Expected click impulse at 2.25s, got {at_second:.5}");

    // 3. Speed-up TimelineTimeMap alignment: [0.0..4.0] with 2.0x over [1.0..3.0] -> click at 3.5s lands at 2.5s
    let sped_map = TimelineTimeMap::new(
        0.0,
        4.0,
        &[SpeedSegment {
            id: "sp1".into(),
            start_sec: 1.0,
            end_sec: 3.0,
            speed: 2.0,
            auto_generated: true,
        }],
    );
    let mapped_t = sped_map.source_to_output(3.5).expect("in-range mapped time");
    assert!((mapped_t - 2.5).abs() < 1e-6, "Expected 2.5s mapped time, got {mapped_t}");

    // 4. Soft-clip limiter: 5 simultaneous full-volume clicks must NEVER exceed -1.0 dBFS (0.89125)
    let stacked = vec![
        mk_click(1.50),
        mk_click(1.50),
        mk_click(1.50),
        mk_click(1.50),
        mk_click(1.50),
    ];
    let full_audio = AudioSettings {
        click_sfx_enabled: true,
        click_sfx_volume: 1.0,
        click_sfx_humanize: false,
        click_sfx_double_accent: true,
        click_sfx_preset: "default".to_string(),
        click_sfx_path: None,
        ..Default::default()
    };
    let (stacked_mix, stacked_count) =
        mix_clicks_to_stereo_f32(&default_pcm, &stacked, &time_map, &full_audio);
    assert_eq!(stacked_count, 5);
    let stacked_peak = stacked_mix.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
    let neg_1_dbfs = 10.0_f32.powf(-1.0 / 20.0); // ~0.8912509
    assert!(
        stacked_peak > 0.78 && stacked_peak <= LIMITER_CEILING && stacked_peak <= neg_1_dbfs,
        "Expected smooth soft-limited peak in (0.78, {LIMITER_CEILING}], got {stacked_peak:.6}"
    );

    // 5. Verify FFmpeg amix arg builder passes `normalize=0` when mixing click SFX + system audio
    let sfx_path = Path::new("click_sfx_mix.wav");
    let sys_wav = PathBuf::from("system_audio.wav");
    let args = build_mp4_export_args_with_timemap(
        1920,
        1080,
        60,
        VideoEncoderKind::Libx264,
        std::slice::from_ref(&sys_wav),
        Some(sfx_path),
        &time_map,
        Path::new("out.mp4"),
    );
    assert!(
        args.iter()
            .any(|a| a.contains("amix=inputs=2:duration=longest:dropout_transition=0:normalize=0[aout]")),
        "Expected normalize=0 in amix filter_complex, got: {args:?}"
    );
}

#[test]
fn e2e_mp4_export_muxes_aac_from_click_sfx_without_mic_or_system_audio() {
    let status = check_ffmpeg_status();
    if !status.available {
        eprintln!("[skip] e2e_mp4_export_muxes_aac_from_click_sfx_without_mic_or_system_audio: ffmpeg unavailable");
        return;
    }

    let work_dir =
        std::env::temp_dir().join(format!("silq_sfx_only_e2e_{}", uuid::Uuid::new_v4()));
    let bundle = ProjectBundle::new(&work_dir);
    bundle.ensure_dir().expect("create temp dir");

    // Create a 1.5s 640x360 @ 30fps raw.mp4 with NO system_audio.wav and NO mic_audio.wav
    let src_w = 640u32;
    let src_h = 360u32;
    {
        let mut enc = RawVideoPipeEncoder::spawn(src_w, src_h, 30, &bundle.raw_video_path())
            .expect("spawn raw encoder");
        let bgra = vec![32u8; (src_w as usize) * (src_h as usize) * 4];
        for _ in 0..45 {
            enc.write_bgra_frame(&bgra).expect("write frame");
        }
        enc.finish().expect("finish raw.mp4");
    }

    let events = RecordingEvents {
        source_width: src_w,
        source_height: src_h,
        fps: 30.0,
        duration_sec: 1.5,
        dpi_scale: 1.0,
        cursor_samples: vec![
            CursorSample {
                t_sec: 0.0,
                x: 0.3,
                y: 0.4,
                button_down: false,
                cursor_kind: CursorKind::Arrow,
            },
            CursorSample {
                t_sec: 1.5,
                x: 0.7,
                y: 0.6,
                button_down: false,
                cursor_kind: CursorKind::Arrow,
            },
        ],
        click_events: vec![
            ClickEvent {
                t_sec: 0.30,
                x: 0.35,
                y: 0.45,
                button: MouseButton::Left,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 0.75,
                x: 0.50,
                y: 0.50,
                button: MouseButton::Left,
                kind: ClickKind::DoubleClick,
                drag_distance: 0.0,
            },
            ClickEvent {
                t_sec: 1.15,
                x: 0.65,
                y: 0.55,
                button: MouseButton::Right,
                kind: ClickKind::Down,
                drag_distance: 0.0,
            },
        ],
        ..Default::default()
    };

    let project = ProjectSettings {
        name: "Click SFX Only E2E".to_string(),
        trim: TrimRange {
            in_sec: 0.0,
            out_sec: 1.5,
        },
        audio: AudioSettings {
            click_sfx_enabled: true,
            click_sfx_volume: 0.55,
            click_sfx_humanize: true,
            click_sfx_double_accent: true,
            click_sfx_preset: "default".to_string(),
            click_sfx_path: None,
            ..Default::default()
        },
        ..Default::default()
    };
    bundle.save_events(&events).expect("save events.json");
    bundle.save_project(&project).expect("save project.json");

    let mp4_out = work_dir.join("click_sfx_only.mp4");
    let req = ExportRequest {
        project_dir: work_dir.clone(),
        output_path: mp4_out.clone(),
        format: ExportFormat::Mp4,
        resolution: ExportResolution::Source,
        fps: 30,
        webp_quality: 82,
        include_system_audio: true,
        include_mic_audio: true,
        project_override: None,
    };

    let is_ci = std::env::var("CI").is_ok();
    let res = match run_export_pipeline(&req, Arc::new(AtomicBool::new(false)), |_| {}) {
        Ok(r) => r,
        Err(ExportError::Compositor(e)) if is_ci => {
            eprintln!("[skip] e2e_mp4_export_muxes_aac_from_click_sfx_without_mic_or_system_audio: no wgpu adapter in CI ({e})");
            let _ = std::fs::remove_dir_all(&work_dir);
            return;
        }
        Err(e) => panic!("Click-SFX-only MP4 export failed: {e}"),
    };

    assert!(mp4_out.is_file());
    assert_eq!(res.audio_tracks_muxed, 1, "Expected 1 AAC track from click SFX");

    let probed = probe_media_file(&mp4_out).expect("ffprobe click_sfx_only.mp4");
    let has_video = probed
        .streams
        .iter()
        .any(|s| s.codec_type == "video" && s.codec_name == "h264");
    let has_aac = probed
        .streams
        .iter()
        .any(|s| s.codec_type == "audio" && s.codec_name == "aac");
    assert!(has_video, "Missing h264 stream: {:?}", probed.streams);
    assert!(
        has_aac,
        "Missing AAC audio stream synthesized from Click SFX: {:?}",
        probed.streams
    );

    // Ensure temp WAV was cleaned up
    let leftovers: Vec<String> = std::fs::read_dir(&work_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".silq_sfx_"))
        .collect();
    assert!(leftovers.is_empty(), "Leftover temp WAV files: {leftovers:?}");

    println!(
        "Click-SFX-Only MP4 E2E: {}x{} @ {}fps | {:.2}s (probed {:.2}s, h264+aac) | {} bytes | {}",
        res.width,
        res.height,
        res.fps,
        res.duration_sec,
        probed.duration_sec,
        res.file_size_bytes,
        res.encoder_used
    );

    let _ = std::fs::remove_dir_all(&work_dir);
}

#[test]
fn ffmpeg_discovery_priority_prefers_sidecar_then_managed_then_path_and_extracts_zip_atomically() {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let root = std::env::temp_dir().join(format!("silq_ff_setup_{}", uuid::Uuid::new_v4()));
    let sidecar_dir = root.join("sidecar");
    let managed_dir = root.join("managed_bin");
    std::fs::create_dir_all(&sidecar_dir).unwrap();
    std::fs::create_dir_all(&managed_dir).unwrap();

    // 1. Neither sidecar nor managed exists -> falls back cleanly to PATH probe
    let resolved_path = resolve_binary_by_priority(
        None,
        Some(&sidecar_dir),
        Some(&managed_dir),
        "ffmpeg",
        || Some(PathBuf::from("PATH_FFMPEG")),
    );
    assert_eq!(resolved_path, Some(PathBuf::from("PATH_FFMPEG")));

    // 2. Build a synthetic release-shaped ZIP containing nested bin/ffmpeg.exe, bin/ffprobe.exe,
    //    and decoy docs/ffplay.exe (must NOT extract decoy files!)
    let zip_path = root.join("ffmpeg-release-essentials.zip");
    {
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        zw.start_file("ffmpeg-7.1-essentials_build/README.txt", opts).unwrap();
        zw.write_all(b"decoy readme").unwrap();

        zw.start_file("ffmpeg-7.1-essentials_build/bin/ffplay.exe", opts).unwrap();
        zw.write_all(b"decoy ffplay").unwrap();

        zw.start_file("ffmpeg-7.1-essentials_build/bin/ffmpeg.exe", opts).unwrap();
        zw.write_all(b"SILQ_MOCK_FFMPEG_BINARY_V1").unwrap();

        zw.start_file("ffmpeg-7.1-essentials_build/bin/ffprobe.exe", opts).unwrap();
        zw.write_all(b"SILQ_MOCK_FFPROBE_BINARY_V1").unwrap();

        zw.finish().unwrap();
    }

    // 3. Extract atomically into managed_dir
    let cancel = AtomicBool::new(false);
    let extracted = extract_ffmpeg_binaries_from_zip(&zip_path, &managed_dir, &cancel, |_, _| {})
        .expect("extract synthetic ffmpeg zip");
    assert_eq!(extracted.ffmpeg_path, managed_dir.join("ffmpeg.exe"));
    assert_eq!(extracted.ffprobe_path, managed_dir.join("ffprobe.exe"));
    assert_eq!(
        std::fs::read(&extracted.ffmpeg_path).unwrap(),
        b"SILQ_MOCK_FFMPEG_BINARY_V1"
    );
    assert_eq!(
        std::fs::read(&extracted.ffprobe_path).unwrap(),
        b"SILQ_MOCK_FFPROBE_BINARY_V1"
    );
    // Verify ONLY ffmpeg.exe and ffprobe.exe exist (no README.txt, ffplay.exe, or .tmp leftovers)
    let mut entries: Vec<String> = std::fs::read_dir(&managed_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries, vec!["ffmpeg.exe", "ffprobe.exe"]);

    // 4. Discovery priority now prefers managed `%LOCALAPPDATA%\Silq\bin` BEFORE `PATH`
    let resolved_managed = resolve_binary_by_priority(
        None,
        Some(&sidecar_dir),
        Some(&managed_dir),
        "ffmpeg",
        || Some(PathBuf::from("PATH_FFMPEG")),
    );
    assert_eq!(resolved_managed, Some(managed_dir.join("ffmpeg.exe")));

    // 5. Adding bundled sidecar next to silq.exe takes highest priority over managed & PATH
    let sidecar_ff = sidecar_dir.join("ffmpeg.exe");
    std::fs::write(&sidecar_ff, b"SIDECAR_FFMPEG").unwrap();
    let resolved_sidecar = resolve_binary_by_priority(
        None,
        Some(&sidecar_dir),
        Some(&managed_dir),
        "ffmpeg",
        || Some(PathBuf::from("PATH_FFMPEG")),
    );
    assert_eq!(resolved_sidecar, Some(sidecar_ff));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn zoom_whoosh_synthesis_and_combined_click_mix_stay_below_neg_1_dbfs() {
    let whoosh_in = synthesize_zoom_whoosh_stereo_48k(true);
    let whoosh_out = synthesize_zoom_whoosh_stereo_48k(false);

    // Verify 48 kHz stereo ~220ms / ~200ms lengths, smooth zero-click boundary fade, and clean energy
    assert_eq!(whoosh_in.len() % 2, 0);
    assert_eq!(whoosh_out.len() % 2, 0);
    let in_frames = whoosh_in.len() / 2;
    let out_frames = whoosh_out.len() / 2;
    assert!((in_frames as i32 - 10_560).abs() <= 4);
    assert!((out_frames as i32 - 9_600).abs() <= 4);

    // Zero boundary clicks (first and last stereo frame == 0.0)
    assert!(whoosh_in[0].abs() < 1e-6 && whoosh_in[1].abs() < 1e-6);
    assert!(whoosh_in[whoosh_in.len() - 2].abs() < 1e-4 && whoosh_in[whoosh_in.len() - 1].abs() < 1e-4);

    let in_peak = whoosh_in.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
    let out_peak = whoosh_out.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
    assert!((in_peak - 0.50).abs() < 0.02, "Expected -6 dBFS whoosh-in peak ~0.50, got {in_peak}");
    assert!((out_peak - 0.39).abs() < 0.02, "Expected softer whoosh-out peak ~0.39, got {out_peak}");

    // Stack 4 full-volume clicks + simultaneous full-volume zoom-in & zoom-out whooshes
    let default_click = decode_wav_to_stereo_48k(CLICK_DEFAULT_WAV).expect("decode default click");
    let time_map = TimelineTimeMap::new(0.0, 3.0, &[]);
    let mk_click = |t: f64| ClickEvent {
        t_sec: t,
        x: 0.5,
        y: 0.5,
        button: MouseButton::Left,
        kind: ClickKind::Down,
        drag_distance: 0.0,
    };
    let clicks = vec![mk_click(1.0), mk_click(1.0), mk_click(1.0), mk_click(1.0)];
    let zooms = vec![
        ZoomSegment {
            id: "z1".into(),
            start_sec: 1.0,
            end_sec: 2.0,
            target_x: 0.5,
            target_y: 0.5,
            zoom: 2.2,
            focus_points: Vec::new(),
            follow_cursor: true,
            auto_generated: true,
            trigger_reason: ZoomTriggerReason::Click,
            auto_target_x: Some(0.5),
            auto_target_y: Some(0.5),
        },
        ZoomSegment {
            id: "z2".into(),
            start_sec: 1.0,
            end_sec: 1.02,
            target_x: 0.6,
            target_y: 0.4,
            zoom: 2.0,
            focus_points: Vec::new(),
            follow_cursor: true,
            auto_generated: false,
            trigger_reason: ZoomTriggerReason::Manual,
            auto_target_x: None,
            auto_target_y: None,
        },
    ];
    let audio = AudioSettings {
        click_sfx_enabled: true,
        click_sfx_volume: 1.0,
        click_sfx_humanize: false,
        click_sfx_double_accent: true,
        click_sfx_preset: "default".into(),
        click_sfx_path: None,
        zoom_sfx_enabled: true,
        zoom_sfx_volume: 1.0,
        zoom_sfx_path: None,
    };

    let (combined, count) = mix_sfx_to_stereo_f32(
        Some(&default_click),
        Some(&whoosh_in),
        Some(&whoosh_out),
        &clicks,
        &zooms,
        &time_map,
        &audio,
    );
    // 4 clicks + 2 zoom-ins + 2 zoom-outs = 8 mixed Foley events
    assert_eq!(count, 8);

    let peak = combined.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
    let neg_1_dbfs = 10.0_f32.powf(-1.0 / 20.0); // ~0.8912509
    assert!(
        peak > 0.78 && peak <= LIMITER_CEILING && peak <= neg_1_dbfs,
        "Combined Click + Whoosh peak must stay strictly <= -1.0 dBFS ({LIMITER_CEILING}), got {peak:.6}"
    );
}
