use std::path::Path;
use std::time::Duration;

use crate::capture::audio::Pcm16WavWriter;
use crate::capture::encoder::{
    build_raw_capture_ffmpeg_args, detect_ffmpeg, RawVideoPipeEncoder, VideoEncoderKind,
};
use crate::capture::input_hook::{
    classify_shortcut_chord, is_typing_activity_vk, InputEventProcessor, ModifierState,
    RawInputEvent,
};
use crate::project::schema::{CursorKind, MouseButton};
use crate::capture::pacer::CfrFramePacer;
use crate::capture::region::map_region_to_display;
use crate::capture::session::build_new_session_project;
use crate::capture::wgc::list_capture_targets;
use crate::capture::{round_up_even_dimensions, CaptureBounds, CaptureTargetRequest, DisplayTarget};
use crate::project::defaults::{
    load_user_defaults_at, reset_user_defaults_at, save_user_defaults_at, UserStyleDefaults,
};
use crate::project::schema::{
    AspectRatio, BackgroundStyle, ClickEvent, ClickKind, MotionPreset, ProjectSettings,
    RecordingEvents,
};

#[test]
fn dwm_bounds_normalization_maps_pixel_accurately_across_dpi_and_multimonitor() {
    // Simulated 150% DPI window with DWMWA_EXTENDED_FRAME_BOUNDS (7px shadow excluded):
    // Physical rect starts at (150, 90), size 1800x1200 (1200x800 logical * 1.5)
    let win_150 = CaptureBounds::new(150, 90, 1800, 1200);
    assert_eq!(win_150.normalize_point(150, 90), (0.0, 0.0));
    assert_eq!(win_150.normalize_point(1050, 690), (0.5, 0.5));
    assert_eq!(win_150.normalize_point(1950, 1290), (1.0, 1.0));
    assert!(win_150.contains(150, 90));
    assert!(win_150.contains(1949, 1289));
    assert!(!win_150.contains(149, 90));
    assert!(!win_150.contains(1950, 1290));

    // Secondary left monitor at negative X coordinates with 125% scaling:
    // Physical rect x=-2400, y=120, 2400x1350
    let left_mon_125 = CaptureBounds::new(-2400, 120, 2400, 1350);
    let (nx, ny) = left_mon_125.normalize_point(-1800, 458);
    assert!((nx - 0.25).abs() < 1e-9);
    assert!((ny - (338.0 / 1350.0)).abs() < 1e-9);

    // Out-of-bounds clamping
    assert_eq!(left_mon_125.normalize_point(-3000, -500), (0.0, 0.0));
    assert_eq!(left_mon_125.normalize_point(500, 3000), (1.0, 1.0));
}

#[test]
fn odd_dimensions_round_up_even_and_inject_yuv420p_pad_filter() {
    assert_eq!(round_up_even_dimensions(1920, 1080), (1920, 1080));
    assert_eq!(round_up_even_dimensions(1365, 767), (1366, 768));
    assert_eq!(round_up_even_dimensions(1281, 720), (1282, 720));
    assert_eq!(round_up_even_dimensions(1280, 721), (1280, 722));
    assert_eq!(round_up_even_dimensions(1, 1), (2, 2));

    let out = Path::new("raw.mp4");

    // Odd window -> must inject pad filter so yuv420p never fails
    let odd_args = build_raw_capture_ffmpeg_args(1365, 767, 60, VideoEncoderKind::Libx264, out);
    assert!(odd_args.contains(&"-vf".to_string()));
    assert!(odd_args.contains(&"pad=1366:768:0:0:black".to_string()));
    assert!(odd_args.contains(&"bgra".to_string()));
    assert!(odd_args.contains(&"1365x767".to_string()));
    assert!(odd_args.contains(&"yuv420p".to_string()));
    assert!(odd_args.contains(&"+faststart".to_string()));

    // Even window -> no unnecessary pad filter
    let even_args = build_raw_capture_ffmpeg_args(1920, 1080, 60, VideoEncoderKind::Nvenc, out);
    assert!(!even_args.contains(&"-vf".to_string()));
    assert!(even_args.contains(&"h264_nvenc".to_string()));
    assert!(even_args.contains(&"yuv420p".to_string()));
}

#[test]
fn cfr_60fps_pacer_maintains_exact_duration_across_static_pauses_and_jitter() {
    let mut pacer = CfrFramePacer::new(60);

    assert_eq!(pacer.deadline_for_frame(0), Duration::ZERO);
    assert_eq!(pacer.deadline_for_frame(60), Duration::from_secs(1));
    assert_eq!(pacer.deadline_for_frame(600), Duration::from_secs(10));

    // Simulate 2.0 seconds in uneven OS wakeups (including a 150ms scheduler stall)
    let mut elapsed_ms = 0u64;
    while elapsed_ms < 2000 {
        // Alternate normal 5ms wakeups with a simulated 150ms hiccup at 500ms
        elapsed_ms += if elapsed_ms == 500 { 150 } else { 5 };
        if elapsed_ms > 1995 {
            elapsed_ms = 1995; // Just before frame 120 deadline (frame 0..119 = 120 frames = 2.000s)
        }
        let due = pacer.frames_due_at(Duration::from_millis(elapsed_ms));
        if due > 0 {
            // Catch-up cap bounds burst size per single tick
            assert!(due <= 6);
            pacer.mark_emitted(due);
        }
        if elapsed_ms == 1995 {
            // Drain any remaining catch-up up to 1995ms
            loop {
                let rem = pacer.frames_due_at(Duration::from_millis(1995));
                if rem == 0 {
                    break;
                }
                pacer.mark_emitted(rem);
            }
            break;
        }
    }

    assert_eq!(
        pacer.frames_emitted(),
        120,
        "2.0s at 60fps CFR must emit exactly 120 frames (0..=119)"
    );
    assert!((pacer.encoded_duration_sec() - 2.0).abs() < 1e-9);
}

#[test]
fn shortcut_chord_filter_captures_chords_and_rejects_raw_text_typing() {
    let none = ModifierState::default();
    let shift = ModifierState {
        shift: true,
        ..Default::default()
    };
    let ctrl = ModifierState {
        ctrl: true,
        ..Default::default()
    };
    let ctrl_shift = ModifierState {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    let alt = ModifierState {
        alt: true,
        ..Default::default()
    };
    let win = ModifierState {
        win: true,
        ..Default::default()
    };

    // Privacy check: normal typing and Shift+Letter/Digit must NEVER be logged
    assert_eq!(classify_shortcut_chord(none, 0x41), None); // 'a'
    assert_eq!(classify_shortcut_chord(none, 0x35), None); // '5'
    assert_eq!(classify_shortcut_chord(none, 0x20), None); // Space
    assert_eq!(classify_shortcut_chord(shift, 0x41), None); // 'A'
    assert_eq!(classify_shortcut_chord(shift, 0x31), None); // '!'
    assert_eq!(classify_shortcut_chord(ctrl, 0xA2), None); // bare Left Ctrl

    // Command shortcuts & Shift+Nav chords MUST be captured cleanly
    assert_eq!(
        classify_shortcut_chord(ctrl, 0x4B),
        Some(vec!["Ctrl".to_string(), "K".to_string()])
    );
    assert_eq!(
        classify_shortcut_chord(ctrl_shift, 0x50),
        Some(vec!["Ctrl".to_string(), "Shift".to_string(), "P".to_string()])
    );
    assert_eq!(
        classify_shortcut_chord(alt, 0x09),
        Some(vec!["Alt".to_string(), "Tab".to_string()])
    );
    assert_eq!(
        classify_shortcut_chord(win, 0x56),
        Some(vec!["Win".to_string(), "V".to_string()])
    );
    assert_eq!(
        classify_shortcut_chord(shift, 0x09),
        Some(vec!["Shift".to_string(), "Tab".to_string()])
    );
}

#[test]
fn pcm16_wav_writer_produces_valid_riff_wave_header_and_silence_frames() {
    let path = std::env::temp_dir().join(format!("silq_wav_test_{}.wav", uuid::Uuid::new_v4()));
    let mut writer = Pcm16WavWriter::create(&path, 48_000, 2).expect("create wav");
    writer
        .write_i16_samples(&[1000, -1000, 2000, -2000])
        .expect("write samples");
    writer.write_silence_frames(478).expect("write silence");
    let frames = writer.finalize().expect("finalize wav");
    assert_eq!(frames, 480);

    let bytes = std::fs::read(&path).expect("read wav");
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(&bytes[36..40], b"data");
    let data_bytes = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    assert_eq!(data_bytes, 480 * 2 * 2);
    assert_eq!(bytes.len(), 44 + data_bytes as usize);

    let _ = std::fs::remove_file(&path);
}

#[test]
fn windows_smoke_list_capture_targets_and_detect_ffmpeg() {
    let is_ci = std::env::var("CI").is_ok();
    let targets = match list_capture_targets() {
        Ok(t) => t,
        Err(e) if is_ci => {
            eprintln!("[skip] windows_smoke_list_capture_targets_and_detect_ffmpeg: unavailable in headless CI ({e})");
            return;
        }
        Err(e) => panic!("list_capture_targets failed: {e}"),
    };

    println!("=== Silq Windows Capture Smoke Report ===");
    println!("FFmpeg available : {}", targets.ffmpeg_available);
    println!("FFmpeg binary    : {:?}", targets.ffmpeg_path);
    println!("Detected encoder : {}", targets.detected_encoder);
    println!("Displays ({}):", targets.displays.len());
    for d in &targets.displays {
        println!(
            "  - [{}] {} | dev={} | bounds=({}, {}, {}x{}) | dpi={:.2}x | primary={}",
            d.id,
            d.name,
            d.device_name,
            d.bounds.x,
            d.bounds.y,
            d.bounds.width,
            d.bounds.height,
            d.dpi_scale,
            d.is_primary
        );
    }
    println!("Capturable Windows ({}):", targets.windows.len());
    for w in targets.windows.iter().take(8) {
        println!(
            "  - [{}] \"{}\" ({}) | dwm_bounds=({}, {}, {}x{}) | dpi={:.2}x",
            w.id,
            w.title,
            w.process_name,
            w.bounds.x,
            w.bounds.y,
            w.bounds.width,
            w.bounds.height,
            w.dpi_scale
        );
    }

    if is_ci && targets.displays.is_empty() {
        eprintln!("[skip] windows_smoke_list_capture_targets_and_detect_ffmpeg: headless CI runner has no physical display");
        return;
    }

    assert!(
        !targets.displays.is_empty(),
        "Expected at least 1 active display on Windows"
    );
    for d in &targets.displays {
        assert!(d.bounds.width > 0 && d.bounds.height > 0);
        assert!(d.dpi_scale > 0.0);
    }
    for w in &targets.windows {
        assert!(!w.title.is_empty());
        assert!(w.bounds.width >= 64 && w.bounds.height >= 64);
    }
}

#[test]
fn raw_video_pipe_encoder_finalizes_valid_mp4_for_odd_dimensions() {
    if detect_ffmpeg().is_none() {
        eprintln!("[skip] raw_video_pipe_encoder_finalizes_valid_mp4_for_odd_dimensions: ffmpeg binary not found");
        return;
    }

    let mp4_path =
        std::env::temp_dir().join(format!("silq_odd_pipe_test_{}.mp4", uuid::Uuid::new_v4()));
    let width = 321u32;
    let height = 181u32;

    let mut enc =
        RawVideoPipeEncoder::spawn(width, height, 60, &mp4_path).expect("spawn raw pipe encoder");
    let used = enc.encoder_kind().display_name().to_string();

    // Feed 15 synthetic BGRA gradient frames at odd resolution 321x181
    let mut frame = vec![0u8; (width as usize) * (height as usize) * 4];
    for f in 0..15u8 {
        for px in frame.chunks_exact_mut(4) {
            px[0] = f.wrapping_mul(16); // B
            px[1] = 64; // G
            px[2] = 180; // R
            px[3] = 255; // A
        }
        enc.write_bgra_frame(&frame).expect("write bgra frame");
    }

    let count = enc.finish().expect("finalize mp4 cleanly");
    assert_eq!(count, 15);

    let bytes = std::fs::read(&mp4_path).expect("read encoded mp4");
    assert!(bytes.len() > 512, "Expected valid non-empty MP4 output");
    // Verify MP4 container signature (`ftyp`) and finalized `moov` atom
    assert!(
        bytes.windows(4).any(|w| w == b"ftyp"),
        "Encoded MP4 missing ftyp box"
    );
    assert!(
        bytes.windows(4).any(|w| w == b"moov"),
        "Encoded MP4 missing finalized moov atom"
    );
    println!(
        "Odd-dimension 321x181 -> 322x182 pipe encode verified: {} bytes via {}",
        bytes.len(),
        used
    );

    let _ = std::fs::remove_file(&mp4_path);
}

#[test]
fn windows_smoke_wgc_captures_live_first_frame() {
    use crate::capture::wgc::start_wgc_capture;
    use crate::capture::CaptureTargetRequest;

    if std::env::var("CI").is_ok() {
        eprintln!("[skip] windows_smoke_wgc_captures_live_first_frame: headless CI runner has no physical monitor or interactive DWM desktop");
        return;
    }

    let targets = list_capture_targets().expect("list_capture_targets");
    let primary = targets
        .displays
        .iter()
        .find(|d| d.is_primary)
        .or_else(|| targets.displays.first())
        .expect("primary display");

    let handle = start_wgc_capture(CaptureTargetRequest::Display {
        hmonitor: primary.hmonitor,
    })
    .expect("start_wgc_capture");

    let wait_res = handle.wait_for_first_frame(Duration::from_secs(3));
    let (seq, non_zero_bytes) = {
        let (lock, _) = &*handle.frame_slot;
        let g = lock.lock().unwrap();
        let nz = g.bgra.iter().filter(|&&b| b != 0).count();
        (g.seq, nz)
    };
    let warnings = handle.info.warnings.clone();
    handle.stop();

    println!(
        "Live WGC capture test: seq={seq}, non_zero_bytes={non_zero_bytes}, warnings={warnings:?}"
    );
    wait_res.expect("WGC must deliver first live frame from primary display");
    assert!(seq >= 1);
    assert!(non_zero_bytes > 1000, "Expected real desktop pixels in captured frame");
}

#[test]
fn t0_first_frame_latch_discards_pre_roll_aligns_timestamps_and_odd_dim_normalization() {
    use std::sync::OnceLock;
    use std::time::Instant;

    let origin = OnceLock::<Instant>::new();
    // Simulate odd-dimension window (1365x767) whose raw.mp4 is padded to 1366x768 on right/bottom
    let bounds = CaptureBounds::new(100, 50, 1365, 767);
    let (enc_w, enc_h) = round_up_even_dimensions(bounds.width, bounds.height);
    assert_eq!((enc_w, enc_h), (1366, 768));

    let mut proc = InputEventProcessor::new(enc_w, enc_h);
    let t_before = Instant::now();

    // 1. Events arriving BEFORE first WGC frame latches `origin` must be cleanly discarded
    proc.feed(
        RawInputEvent::MouseButton {
            at: t_before,
            x: 500,
            y: 300,
            button: MouseButton::Left,
            down: true,
        },
        &origin,
        |_| bounds,
        || CursorKind::Arrow,
    );

    // 2. First real WGC frame arrives and latches `t0`
    let t0 = t_before + Duration::from_millis(180);
    origin.set(t0).unwrap();

    // 3. Stray event timestamped earlier than `t0` is also discarded
    proc.feed(
        RawInputEvent::MouseButton {
            at: t_before + Duration::from_millis(100),
            x: 500,
            y: 300,
            button: MouseButton::Left,
            down: true,
        },
        &origin,
        |_| bounds,
        || CursorKind::Arrow,
    );

    // 4. Real click at `t0 + 250ms` at physical pixel (783, 434) -> offset (683, 384) inside 1366x768
    proc.feed(
        RawInputEvent::MouseButton {
            at: t0 + Duration::from_millis(250),
            x: 783,
            y: 434,
            button: MouseButton::Left,
            down: true,
        },
        &origin,
        |_| bounds,
        || CursorKind::Pointer,
    );

    // 5. Privacy-safe typing activity pulse (`'A'` = 0x41) -> stores timestamp ONLY (empty keys!)
    assert!(is_typing_activity_vk(ModifierState::default(), 0x41));
    proc.feed(
        RawInputEvent::KeyEvent {
            at: t0 + Duration::from_millis(500),
            vk_code: 0x41,
            down: true,
        },
        &origin,
        |_| bounds,
        || CursorKind::TextBeam,
    );

    // 6. Command shortcut (`Ctrl+K`) -> stores display chord for Keystroke HUD
    proc.feed(
        RawInputEvent::KeyEvent {
            at: t0 + Duration::from_millis(700),
            vk_code: 0xA2, // Left Ctrl down
            down: true,
        },
        &origin,
        |_| bounds,
        || CursorKind::TextBeam,
    );
    proc.feed(
        RawInputEvent::KeyEvent {
            at: t0 + Duration::from_millis(710),
            vk_code: 0x4B, // 'K'
            down: true,
        },
        &origin,
        |_| bounds,
        || CursorKind::TextBeam,
    );

    let out = proc.finish();
    assert_eq!(out.click_events.len(), 1, "Pre-t0 clicks must be discarded");
    let c = &out.click_events[0];
    assert!(
        (c.t_sec - 0.250).abs() < 1e-6,
        "Timestamp must align precisely to latched t0, got {}",
        c.t_sec
    );
    assert!(
        (c.x - 683.0 / 1366.0).abs() < 1e-9 && (c.y - 384.0 / 768.0).abs() < 1e-9,
        "Odd-dimension normalization must match encoded 1366x768 UV, got ({}, {})",
        c.x,
        c.y
    );

    assert_eq!(out.keystroke_events.len(), 2);
    assert!(out.keystroke_events[0].is_text_input);
    assert!(
        out.keystroke_events[0].keys.is_empty(),
        "Typing activity pulse must NEVER record raw characters"
    );
    assert!(out.keystroke_events[1].is_shortcut);
    assert_eq!(out.keystroke_events[1].keys, vec!["Ctrl", "K"]);
}

#[test]
fn region_mapping_clamps_multimonitor_even_dims_and_normalizes_cursor_at_125_dpi() {
    let displays = vec![
        DisplayTarget {
            id: "display:1".into(),
            hmonitor: 101,
            name: "Display 1 (Primary) · 1920×1080".into(),
            device_name: r"\\.\DISPLAY1".into(),
            bounds: CaptureBounds::new(0, 0, 1920, 1080),
            dpi_scale: 1.25,
            is_primary: true,
        },
        DisplayTarget {
            id: "display:2".into(),
            hmonitor: 202,
            name: "Display 2 · 2560×1440".into(),
            device_name: r"\\.\DISPLAY2".into(),
            bounds: CaptureBounds::new(-2560, 0, 2560, 1440),
            dpi_scale: 1.5,
            is_primary: false,
        },
    ];

    // 1. User drags an odd-sized region on primary 1.25x DPI monitor: (320, 180, 1001x603)
    let mapped = map_region_to_display(CaptureBounds::new(320, 180, 1001, 603), &displays)
        .expect("map primary region");
    assert_eq!(mapped.dpi_scale, 1.25);
    assert_eq!(mapped.crop_offset_x, 320);
    assert_eq!(mapped.crop_offset_y, 180);
    assert_eq!(mapped.bounds.width % 2, 0, "Region width must be even");
    assert_eq!(mapped.bounds.height % 2, 0, "Region height must be even");
    assert_eq!(mapped.bounds.width, 1002);
    assert_eq!(mapped.bounds.height, 604);
    assert_eq!(
        mapped.target,
        CaptureTargetRequest::Region {
            hmonitor: 101,
            x: 320,
            y: 180,
            width: 1002,
            height: 604,
        }
    );

    // 2. Verify InputEventProcessor normalizes clicks relative to the CROPPED REGION
    //    (NOT the 1920x1080 monitor!) and ignores clicks outside the cropped region
    let origin = std::sync::OnceLock::new();
    let t0 = std::time::Instant::now();
    origin.set(t0).unwrap();

    let mut proc = InputEventProcessor::new(mapped.bounds.width, mapped.bounds.height);
    // Click outside cropped region (at 100, 100 on full monitor) must be ignored
    proc.feed(
        RawInputEvent::MouseButton {
            at: t0 + Duration::from_millis(100),
            x: 100,
            y: 100,
            button: MouseButton::Left,
            down: true,
        },
        &origin,
        |_| mapped.bounds,
        || CursorKind::Arrow,
    );
    // Click at exact center of cropped region: (320 + 501, 180 + 302) = (821, 482)
    proc.feed(
        RawInputEvent::MouseButton {
            at: t0 + Duration::from_millis(200),
            x: 821,
            y: 482,
            button: MouseButton::Left,
            down: true,
        },
        &origin,
        |_| mapped.bounds,
        || CursorKind::Pointer,
    );
    let collected = proc.finish();
    assert_eq!(collected.click_events.len(), 1);
    let click = &collected.click_events[0];
    assert!(
        (click.x - 0.5).abs() < 1e-9 && (click.y - 0.5).abs() < 1e-9,
        "Center of 1.25x cropped region must normalize to (0.5, 0.5), got ({}, {})",
        click.x,
        click.y
    );

    // 3. Multi-monitor cross-edge drag mostly on secondary left monitor (-2560..0) clamps cleanly
    let mapped_left = map_region_to_display(CaptureBounds::new(-600, 100, 701, 501), &displays)
        .expect("map left monitor region");
    assert_eq!(mapped_left.crop_offset_x, 1960);
    assert_eq!(mapped_left.crop_offset_y, 100);
    assert_eq!(mapped_left.bounds.x, -600);
    // Right edge hits 0 -> 600px wide (even, stays strictly inside monitor [-2560, 0])
    assert_eq!(mapped_left.bounds.width, 600);
    assert_eq!(mapped_left.bounds.height % 2, 0);
    assert!(mapped_left.bounds.x + mapped_left.bounds.width as i32 <= 0);
}

#[test]
fn user_defaults_atomic_roundtrip_reset_and_new_session_inheritance() {
    let dir = std::env::temp_dir().join(format!("silq_defaults_test_{}", uuid::Uuid::new_v4()));
    let path = dir.join("defaults.json");

    // Missing defaults.json falls back cleanly to factory defaults
    let initial = load_user_defaults_at(&path);
    assert_eq!(initial, UserStyleDefaults::default());
    assert!(initial.countdown_enabled);
    assert!(!initial.audio.zoom_sfx_enabled);
    assert_eq!(initial.language, "en");

    // Customize project style and save as defaults atomically
    let mut custom = ProjectSettings::default();
    custom.aspect_ratio = AspectRatio::Ratio9x16;
    custom.background = BackgroundStyle::preset("nordic_dusk");
    custom.frame.padding = 0.095;
    custom.frame.border_radius = 22.0;
    custom.motion.preset = MotionPreset::Snappy;
    custom.motion.default_zoom = 2.4;
    custom.cursor.size = 1.35;
    custom.audio.click_sfx_volume = 0.62;
    custom.audio.click_sfx_preset = "sharp".into();
    custom.audio.zoom_sfx_enabled = true;
    custom.audio.zoom_sfx_volume = 0.24;

    let mut saved_defaults = UserStyleDefaults::from_project(&custom, false);
    saved_defaults.language = "ar".into();
    save_user_defaults_at(&path, &saved_defaults).expect("atomic save defaults.json");
    assert!(path.is_file());
    assert!(!path.with_extension("json.tmp").exists(), "Temp file must be cleaned up");

    let reloaded = load_user_defaults_at(&path);
    assert_eq!(reloaded, saved_defaults);
    assert!(!reloaded.countdown_enabled);
    assert!(reloaded.audio.zoom_sfx_enabled);
    assert_eq!(reloaded.language, "ar");

    // New recording session inherits all saved style preferences + runs Auto-Zoom with custom zoom depth
    let events = RecordingEvents {
        duration_sec: 4.0,
        click_events: vec![ClickEvent {
            t_sec: 1.5,
            x: 0.7,
            y: 0.3,
            button: MouseButton::Left,
            kind: ClickKind::Down,
            drag_distance: 0.0,
        }],
        ..Default::default()
    };
    let inherited = build_new_session_project("Fresh Recording".into(), 4.0, &events, &reloaded);
    assert_eq!(inherited.name, "Fresh Recording");
    assert_eq!(inherited.aspect_ratio, AspectRatio::Ratio9x16);
    assert_eq!(inherited.background.preset_id, "nordic_dusk");
    assert!((inherited.frame.padding - 0.095).abs() < 1e-6);
    assert_eq!(inherited.motion.preset, MotionPreset::Snappy);
    assert!((inherited.motion.default_zoom - 2.4).abs() < 1e-6);
    assert_eq!(inherited.audio.click_sfx_preset, "sharp");
    assert!(inherited.audio.zoom_sfx_enabled);
    assert!(!inherited.zoom_segments.is_empty());
    assert!((inherited.zoom_segments[0].zoom - 2.4).abs() < 1e-6);

    // Reset removes defaults.json and returns factory defaults
    let reset = reset_user_defaults_at(&path).expect("reset defaults");
    assert!(!path.exists());
    assert_eq!(reset, UserStyleDefaults::default());
    assert_eq!(reset.language, "en");
    assert_eq!(load_user_defaults_at(&path), UserStyleDefaults::default());

    let _ = std::fs::remove_dir_all(&dir);
}
