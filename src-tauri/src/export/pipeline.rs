use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::capture::encoder::{detect_ffmpeg, VideoEncoderKind};
use crate::export::ffmpeg::{configure_no_window, probe_media_file, spawn_stderr_drainer};
use crate::export::presets::{
    build_gif_budget_ladder, build_gif_intermediate_args, build_gif_palettegen_args,
    build_gif_paletteuse_args, build_mp4_export_args_with_timemap, build_raw_rgba_decode_args,
    build_webp_export_args, resolve_output_dimensions, GifBudgetRung, GITHUB_GIF_HARD_LIMIT_BYTES,
    GITHUB_GIF_TARGET_BYTES,
};
use crate::export::sfx_mixer::render_studio_sfx_wav;
use crate::export::{
    ExportError, ExportFormat, ExportProgress, ExportRequest, ExportResult, ExportStage,
};
use crate::motion::{MotionEvaluator, TimelineTimeMap};
use crate::project::storage::ProjectBundle;
use crate::render::{composite_keystroke_hud_rgba, CompositorUniforms, HeadlessCompositor};

/// RAII cleanup guard ensuring temporary intermediate/palette/partial files are always
/// removed on completion, error, or cancellation.
struct TempCleanupGuard {
    paths: Vec<PathBuf>,
}

impl TempCleanupGuard {
    fn new() -> Self {
        Self { paths: Vec::new() }
    }

    fn track(&mut self, path: PathBuf) {
        self.paths.push(path);
    }

    fn untrack(&mut self, path: &Path) {
        self.paths.retain(|p| p != path);
    }
}

impl Drop for TempCleanupGuard {
    fn drop(&mut self) {
        for p in &self.paths {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Runs the complete deadlock-free Decode -> `HeadlessCompositor` (`wgpu`) -> Encode pipeline.
pub fn run_export_pipeline<F>(
    req: &ExportRequest,
    cancel_flag: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<ExportResult, ExportError>
where
    F: FnMut(ExportProgress),
{
    let export_started = Instant::now();

    let detected = detect_ffmpeg().ok_or_else(|| {
        ExportError::FfmpegMissing(
            "FFmpeg binary not found. Install FFmpeg via `winget install Gyan.FFmpeg`.".to_string(),
        )
    })?;
    let ffmpeg_bin = detected.binary_path.as_path();

    let bundle = ProjectBundle::new(&req.project_dir);
    let raw_video_path = bundle.raw_video_path();
    if !raw_video_path.is_file() {
        return Err(ExportError::InvalidConfig(format!(
            "Raw recording '{}' does not exist",
            raw_video_path.display()
        )));
    }

    let events = bundle.load_events()?;
    let project = match &req.project_override {
        Some(p) => p.clone(),
        None => bundle.load_project()?,
    };

    if let Some(parent) = req.output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    // Probe actual decoded video dimensions from `raw.mp4` (handles odd-dimension padded recordings cleanly)
    let probed = probe_media_file(&raw_video_path).ok();
    let (decode_w, decode_h) = probed
        .as_ref()
        .and_then(|m| {
            m.streams
                .iter()
                .find(|s| s.codec_type == "video")
                .and_then(|s| Some((s.width?, s.height?)))
        })
        .unwrap_or((events.source_width.max(2), events.source_height.max(2)));

    let media_duration = probed
        .as_ref()
        .map(|m| m.duration_sec)
        .filter(|&d| d > 0.0)
        .unwrap_or(events.duration_sec)
        .max(events.duration_sec);

    // Resolve trim range cleanly within media bounds
    let trim_start = project.trim.in_sec.clamp(0.0, media_duration.max(0.0));
    let raw_trim_end = if project.trim.out_sec > trim_start + 0.05 {
        project.trim.out_sec.min(media_duration)
    } else {
        media_duration
    };
    let trim_end = raw_trim_end.max(trim_start);
    let source_span_sec = trim_end - trim_start;
    if source_span_sec < 0.05 {
        return Err(ExportError::InvalidConfig(format!(
            "Trimmed duration is too short ({source_span_sec:.3}s)"
        )));
    }

    // Build non-destructive timeline speed map (handles dead-air speed-ups seamlessly)
    let time_map = TimelineTimeMap::new(trim_start, trim_end, &project.speed_segments);
    let duration_sec = time_map.output_duration_sec().max(0.05);

    // Resolve output resolution & FPS per format
    let (base_out_w, base_out_h) =
        resolve_output_dimensions(decode_w, decode_h, project.aspect_ratio, req.resolution);

    let (out_w, out_h, composite_fps, gif_ladder) = match req.format {
        ExportFormat::Mp4 => {
            let fps = req.fps.clamp(15, 120);
            (base_out_w, base_out_h, fps, Vec::new())
        }
        ExportFormat::GithubGif => {
            // Compute adaptive ladder up-front; composite at the top rung's dimensions & fps ONCE
            let ladder = build_gif_budget_ladder(base_out_w, base_out_h, duration_sec);
            let top = ladder[0];
            let aspect = base_out_h as f64 / base_out_w.max(1) as f64;
            let top_h = make_even((top.width as f64 * aspect).round() as u32);
            (top.width, top_h, top.fps, ladder)
        }
        ExportFormat::Webp => {
            let fps = req.fps.clamp(10, 60);
            (base_out_w, base_out_h, fps, Vec::new())
        }
    };

    let total_frames = ((duration_sec * composite_fps as f64).round() as u64).max(1);

    on_progress(ExportProgress {
        stage: ExportStage::Preparing,
        percent: 0.0,
        current_frame: 0,
        total_frames,
        fps: 0.0,
        eta_sec: 0.0,
        output_bytes: 0,
        detail: Some(format!("Initializing GPU compositor ({out_w}×{out_h})")),
    });

    if cancel_flag.load(Ordering::Relaxed) {
        return Err(ExportError::Cancelled);
    }

    // Collect optional audio tracks for MP4 export
    let mut audio_tracks: Vec<PathBuf> = Vec::new();
    if req.format == ExportFormat::Mp4 {
        let sys_wav = bundle.system_audio_path();
        if req.include_system_audio && sys_wav.is_file() {
            audio_tracks.push(sys_wav);
        }
        let mic_wav = bundle.mic_audio_path();
        if req.include_mic_audio && mic_wav.is_file() {
            audio_tracks.push(mic_wav);
        }
    }

    let evaluator = MotionEvaluator::new(&events, &project);
    let mut compositor = HeadlessCompositor::new(out_w, out_h)?;

    let mut cleanup = TempCleanupGuard::new();
    // Track destination file for cleanup until export finishes cleanly
    cleanup.track(req.output_path.clone());

    let unique_tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let temp_dir = req
        .output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    let gif_intermediate_path = temp_dir.join(format!(".silq_gif_tmp_{unique_tag}.mp4"));
    let gif_palette_path = temp_dir.join(format!(".silq_gif_pal_{unique_tag}.png"));
    let click_sfx_wav_path = temp_dir.join(format!(".silq_sfx_tmp_{unique_tag}.wav"));

    if req.format == ExportFormat::GithubGif {
        cleanup.track(gif_intermediate_path.clone());
        cleanup.track(gif_palette_path.clone());
    }

    // Mix sample-accurate Studio Foley track (Click SFX + optional Zoom Whoosh) for MP4 export
    let click_sfx_track: Option<PathBuf> = if req.format == ExportFormat::Mp4 {
        match render_studio_sfx_wav(
            &click_sfx_wav_path,
            &events.click_events,
            &project.zoom_segments,
            &time_map,
            &project.audio,
        ) {
            Ok(Some(_count)) => {
                cleanup.track(click_sfx_wav_path.clone());
                Some(click_sfx_wav_path.clone())
            }
            Ok(None) => None,
            Err(detail) => {
                return Err(ExportError::InvalidConfig(format!(
                    "Studio SFX mixing failed: {detail}"
                )));
            }
        }
    } else {
        None
    };

    // Spawn decoder: raw.mp4 [trim_start..trim_end] -> raw RGBA frames on stdout
    let decode_args =
        build_raw_rgba_decode_args(&raw_video_path, trim_start, source_span_sec, composite_fps);
    let mut dec_cmd = Command::new(ffmpeg_bin);
    dec_cmd
        .args(&decode_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_no_window(&mut dec_cmd);
    let mut decoder = dec_cmd.spawn().map_err(|e| ExportError::FfmpegFailed {
        stage: "spawn_decoder",
        detail: e.to_string(),
    })?;
    let mut dec_stdout = decoder.stdout.take().ok_or_else(|| ExportError::FfmpegFailed {
        stage: "decoder_stdout",
        detail: "Failed to acquire decoder stdout".to_string(),
    })?;
    let dec_stderr_handle = decoder
        .stderr
        .take()
        .map(|s| spawn_stderr_drainer(s, "export-decode"));

    // Spawn encoder (with hardware->libx264 fallback for H.264 outputs)
    let (mut encoder, encoder_used_label) = spawn_export_encoder(
        ffmpeg_bin,
        req.format,
        out_w,
        out_h,
        composite_fps,
        req.webp_quality,
        detected.best_encoder,
        &audio_tracks,
        click_sfx_track.as_deref(),
        &time_map,
        if req.format == ExportFormat::GithubGif {
            &gif_intermediate_path
        } else {
            &req.output_path
        },
    )?;

    let mut enc_stdin = encoder.stdin.take().ok_or_else(|| ExportError::FfmpegFailed {
        stage: "encoder_stdin",
        detail: "Failed to acquire encoder stdin".to_string(),
    })?;
    let enc_stderr_handle = encoder
        .stderr
        .take()
        .map(|s| spawn_stderr_drainer(s, "export-encode"));

    let src_frame_bytes = (decode_w as usize) * (decode_h as usize) * 4;
    let mut src_rgba = vec![0u8; src_frame_bytes];
    let mut out_rgba = Vec::with_capacity((out_w as usize) * (out_h as usize) * 4);

    let comp_weight = if req.format == ExportFormat::GithubGif {
        65.0
    } else {
        98.0
    };
    let loop_started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut frames_exported: u64 = 0;
    let mut have_src_frame = false;
    let mut current_src_idx: u64 = 0;
    let has_speed_changes = time_map.has_speed_changes();

    // Tight zero-allocation decode -> wgpu composite (+ Keystroke HUD) -> encode loop
    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            drop(enc_stdin);
            kill_and_wait(&mut decoder);
            kill_and_wait(&mut encoder);
            let _ = dec_stderr_handle.map(|h| h.join());
            let _ = enc_stderr_handle.map(|h| h.join());
            on_progress(ExportProgress {
                stage: ExportStage::Cancelled,
                percent: 0.0,
                current_frame: frames_exported,
                total_frames,
                fps: 0.0,
                eta_sec: 0.0,
                output_bytes: 0,
                detail: Some("Export cancelled".to_string()),
            });
            return Err(ExportError::Cancelled);
        }

        let t_sec = if has_speed_changes {
            if frames_exported >= total_frames {
                break;
            }
            let out_t = (frames_exported as f64) / (composite_fps as f64);
            let (src_t, _) = time_map.output_to_source(out_t);
            let target_src_idx =
                ((src_t - trim_start).max(0.0) * (composite_fps as f64)).round() as u64;

            let mut eof = false;
            while !have_src_frame || current_src_idx < target_src_idx {
                if !read_exact_or_eof(&mut dec_stdout, &mut src_rgba)? {
                    eof = true;
                    break;
                }
                if have_src_frame {
                    current_src_idx += 1;
                } else {
                    have_src_frame = true;
                    current_src_idx = 0;
                }
            }
            if eof && !have_src_frame {
                break;
            }
            if eof && current_src_idx < target_src_idx {
                break;
            }
            src_t.min(trim_end)
        } else {
            let got_frame = read_exact_or_eof(&mut dec_stdout, &mut src_rgba)?;
            if !got_frame {
                break;
            }
            (trim_start + (frames_exported as f64) / (composite_fps as f64)).min(trim_end)
        };

        let frame_state = evaluator.evaluate_frame(t_sec);
        let uniforms =
            CompositorUniforms::from_frame(out_w, out_h, decode_w, decode_h, &frame_state, &project);

        if let Err(e) =
            compositor.render_rgba_frame(&src_rgba, decode_w, decode_h, &uniforms, &mut out_rgba)
        {
            drop(enc_stdin);
            kill_and_wait(&mut decoder);
            kill_and_wait(&mut encoder);
            let _ = dec_stderr_handle.map(|h| h.join());
            let _ = enc_stderr_handle.map(|h| h.join());
            return Err(ExportError::Compositor(e));
        }

        if let Some(ref active_ks) = frame_state.active_keystroke {
            composite_keystroke_hud_rgba(&mut out_rgba, out_w, out_h, active_ks);
        }

        if let Err(e) = enc_stdin.write_all(&out_rgba) {
            drop(enc_stdin);
            kill_and_wait(&mut decoder);
            let _ = encoder.wait();
            let _ = dec_stderr_handle.map(|h| h.join());
            let err_tail = enc_stderr_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            return Err(ExportError::FfmpegFailed {
                stage: "encoder_pipe_write",
                detail: format!("{e}; stderr: {}", err_tail.trim()),
            });
        }

        frames_exported += 1;

        if last_emit.elapsed() >= Duration::from_millis(66) {
            last_emit = Instant::now();
            let elapsed = loop_started.elapsed().as_secs_f64().max(1e-3);
            let proc_fps = frames_exported as f64 / elapsed;
            let frac = (frames_exported as f64 / total_frames.max(1) as f64).min(1.0);
            let rem_frames = total_frames.saturating_sub(frames_exported) as f64;
            let eta_sec = if proc_fps > 0.1 {
                rem_frames / proc_fps
            } else {
                0.0
            };

            on_progress(ExportProgress {
                stage: ExportStage::Compositing,
                percent: frac * comp_weight,
                current_frame: frames_exported,
                total_frames,
                fps: proc_fps,
                eta_sec,
                output_bytes: 0,
                detail: Some(format!("Rendering frame {frames_exported}/{total_frames}")),
            });
        }
    }

    // Drain any trailing bytes from decoder stdout cleanly so FFmpeg never hits broken pipe on exit
    let _ = io::copy(&mut dec_stdout, &mut io::sink());

    // Close encoder stdin (EOF) so FFmpeg flushes remaining frames & writes container trailers
    let _ = enc_stdin.flush();
    drop(enc_stdin);
    drop(dec_stdout);

    let dec_status = decoder.wait()?;
    let enc_status = encoder.wait()?;
    let dec_stderr = dec_stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let enc_stderr = enc_stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if !dec_status.success() {
        return Err(ExportError::FfmpegFailed {
            stage: "decoder",
            detail: format!("exit {dec_status}: {}", dec_stderr.trim()),
        });
    }
    if !enc_status.success() {
        return Err(ExportError::FfmpegFailed {
            stage: "encoder",
            detail: format!("exit {enc_status}: {}", enc_stderr.trim()),
        });
    }
    if frames_exported == 0 {
        return Err(ExportError::FfmpegFailed {
            stage: "decoder",
            detail: "Decoder produced zero frames for the requested trim range".to_string(),
        });
    }

    // For GitHub README GIF: execute two-pass palettegen/paletteuse adaptive budget ladder
    // directly on the single-pass intermediate clip (NEVER re-runs wgpu!)
    let (final_w, final_h, final_fps, gif_budget_note) = if req.format == ExportFormat::GithubGif {
        let chosen = run_adaptive_gif_ladder(
            ffmpeg_bin,
            &gif_intermediate_path,
            &gif_palette_path,
            &req.output_path,
            &gif_ladder,
            out_w,
            out_h,
            frames_exported,
            total_frames,
            &cancel_flag,
            &mut on_progress,
        )?;
        let aspect = out_h as f64 / out_w.max(1) as f64;
        let fh = make_even((chosen.rung.width as f64 * aspect).round() as u32);
        (
            chosen.rung.width,
            fh,
            chosen.rung.fps,
            Some(chosen.note),
        )
    } else {
        (out_w, out_h, composite_fps, None)
    };

    let file_size_bytes = std::fs::metadata(&req.output_path)
        .map(|m| m.len())
        .unwrap_or(0);

    // Preserve final output on success while letting TempCleanupGuard delete intermediate/palette files
    cleanup.untrack(&req.output_path);

    let elapsed_sec = export_started.elapsed().as_secs_f64();
    on_progress(ExportProgress {
        stage: ExportStage::Completed,
        percent: 100.0,
        current_frame: frames_exported,
        total_frames: frames_exported,
        fps: frames_exported as f64 / elapsed_sec.max(1e-3),
        eta_sec: 0.0,
        output_bytes: file_size_bytes,
        detail: Some(format!(
            "Export complete ({:.2} MB)",
            file_size_bytes as f64 / (1024.0 * 1024.0)
        )),
    });

    Ok(ExportResult {
        output_path: req.output_path.to_string_lossy().into_owned(),
        format: req.format,
        width: final_w,
        height: final_h,
        fps: final_fps,
        duration_sec,
        frames_exported,
        file_size_bytes,
        elapsed_sec,
        encoder_used: encoder_used_label,
        audio_tracks_muxed: audio_tracks.len() + usize::from(click_sfx_track.is_some()),
        gif_budget_note,
    })
}

struct ChosenGifAttempt {
    rung: GifBudgetRung,
    note: String,
}

#[allow(clippy::too_many_arguments)]
fn run_adaptive_gif_ladder<F>(
    ffmpeg_bin: &Path,
    intermediate_path: &Path,
    palette_path: &Path,
    output_path: &Path,
    ladder: &[GifBudgetRung],
    _base_w: u32,
    _base_h: u32,
    frames_exported: u64,
    total_frames: u64,
    cancel_flag: &Arc<AtomicBool>,
    on_progress: &mut F,
) -> Result<ChosenGifAttempt, ExportError>
where
    F: FnMut(ExportProgress),
{
    let total_rungs = ladder.len().max(1);
    let mut last_rung = ladder[0];
    let mut last_size = 0u64;

    for (attempt_idx, &rung) in ladder.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }

        let base_pct = 65.0 + (attempt_idx as f64 / total_rungs as f64) * 30.0;
        on_progress(ExportProgress {
            stage: ExportStage::EncodingGifPalette,
            percent: base_pct,
            current_frame: frames_exported,
            total_frames,
            fps: 0.0,
            eta_sec: 0.0,
            output_bytes: last_size,
            detail: Some(format!(
                "GIF Pass 1/2 (palette): {}px @ {}fps, {} colors",
                rung.width, rung.fps, rung.max_colors
            )),
        });

        let pal_args = build_gif_palettegen_args(intermediate_path, rung, palette_path);
        run_cancellable_ffmpeg(ffmpeg_bin, &pal_args, "gif_palettegen", cancel_flag)?;

        on_progress(ExportProgress {
            stage: ExportStage::EncodingGif,
            percent: (base_pct + 12.0).min(96.0),
            current_frame: frames_exported,
            total_frames,
            fps: 0.0,
            eta_sec: 0.0,
            output_bytes: last_size,
            detail: Some(format!(
                "GIF Pass 2/2 (dither): {}px @ {}fps, {} colors",
                rung.width, rung.fps, rung.max_colors
            )),
        });

        let use_args =
            build_gif_paletteuse_args(intermediate_path, palette_path, rung, output_path);
        run_cancellable_ffmpeg(ffmpeg_bin, &use_args, "gif_paletteuse", cancel_flag)?;

        let size = std::fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
        last_rung = rung;
        last_size = size;

        if size <= GITHUB_GIF_TARGET_BYTES {
            return Ok(ChosenGifAttempt {
                rung,
                note: format!(
                    "GitHub-ready GIF ({:.2} MB <= 9.5 MB target) at {}px @ {}fps ({} colors, attempt {}/{})",
                    size as f64 / (1024.0 * 1024.0),
                    rung.width,
                    rung.fps,
                    rung.max_colors,
                    attempt_idx + 1,
                    total_rungs
                ),
            });
        }
    }

    // Even if every standard rung exceeded 9.5MB, check hard 10MB GitHub limit
    if last_size <= GITHUB_GIF_HARD_LIMIT_BYTES {
        return Ok(ChosenGifAttempt {
            rung: last_rung,
            note: format!(
                "GitHub-ready GIF ({:.2} MB < 10 MB) at {}px @ {}fps ({} colors)",
                last_size as f64 / (1024.0 * 1024.0),
                last_rung.width,
                last_rung.fps,
                last_rung.max_colors
            ),
        });
    }

    // Extreme fallback for very long recordings: compress down to 320px @ 5fps, 48 colors
    let emergency = GifBudgetRung {
        width: 320,
        fps: 5,
        max_colors: 48,
    };
    let pal_args = build_gif_palettegen_args(intermediate_path, emergency, palette_path);
    run_cancellable_ffmpeg(ffmpeg_bin, &pal_args, "gif_palettegen_fallback", cancel_flag)?;
    let use_args =
        build_gif_paletteuse_args(intermediate_path, palette_path, emergency, output_path);
    run_cancellable_ffmpeg(ffmpeg_bin, &use_args, "gif_paletteuse_fallback", cancel_flag)?;

    let final_size = std::fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ChosenGifAttempt {
        rung: emergency,
        note: format!(
            "Compact GitHub GIF ({:.2} MB) at {}px @ {}fps ({} colors)",
            final_size as f64 / (1024.0 * 1024.0),
            emergency.width,
            emergency.fps,
            emergency.max_colors
        ),
    })
}

fn run_cancellable_ffmpeg(
    ffmpeg_bin: &Path,
    args: &[String],
    stage: &'static str,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<(), ExportError> {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    configure_no_window(&mut cmd);

    let mut child = cmd.spawn().map_err(|e| ExportError::FfmpegFailed {
        stage,
        detail: e.to_string(),
    })?;
    let stderr_handle = child
        .stderr
        .take()
        .map(|s| spawn_stderr_drainer(s, stage));

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            kill_and_wait(&mut child);
            let _ = stderr_handle.map(|h| h.join());
            return Err(ExportError::Cancelled);
        }
        match child.try_wait()? {
            Some(status) => {
                let err_tail = stderr_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if !status.success() {
                    return Err(ExportError::FfmpegFailed {
                        stage,
                        detail: format!("exit {status}: {}", err_tail.trim()),
                    });
                }
                return Ok(());
            }
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_export_encoder(
    ffmpeg_bin: &Path,
    format: ExportFormat,
    width: u32,
    height: u32,
    fps: u32,
    webp_quality: u8,
    preferred_h264: VideoEncoderKind,
    audio_tracks: &[PathBuf],
    click_sfx_track: Option<&Path>,
    time_map: &TimelineTimeMap,
    output_path: &Path,
) -> Result<(Child, String), ExportError> {
    let build_and_spawn = |enc_kind: VideoEncoderKind| -> Result<(Child, String), ExportError> {
        let (args, label) = match format {
            ExportFormat::Mp4 => (
                build_mp4_export_args_with_timemap(
                    width,
                    height,
                    fps,
                    enc_kind,
                    audio_tracks,
                    click_sfx_track,
                    time_map,
                    output_path,
                ),
                enc_kind.display_name().to_string(),
            ),
            ExportFormat::GithubGif => (
                build_gif_intermediate_args(width, height, fps, enc_kind, output_path),
                format!("Two-Pass Palette GIF (via {})", enc_kind.codec_name()),
            ),
            ExportFormat::Webp => (
                build_webp_export_args(width, height, fps, webp_quality, output_path),
                "Animated WebP (libwebp_anim)".to_string(),
            ),
        };

        let mut cmd = Command::new(ffmpeg_bin);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        configure_no_window(&mut cmd);

        let child = cmd.spawn().map_err(|e| ExportError::FfmpegFailed {
            stage: "spawn_encoder",
            detail: e.to_string(),
        })?;
        Ok((child, label))
    };

    match build_and_spawn(preferred_h264) {
        Ok(res) => Ok(res),
        Err(_)
            if format != ExportFormat::Webp && preferred_h264 != VideoEncoderKind::Libx264 =>
        {
            build_and_spawn(VideoEncoderKind::Libx264)
        }
        Err(e) => Err(e),
    }
}

fn read_exact_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<bool> {
    let mut offset = 0usize;
    while offset < buf.len() {
        match reader.read(&mut buf[offset..]) {
            Ok(0) => {
                if offset == 0 {
                    return Ok(false);
                }
                // Trailing partial frame at stream end — treat as clean EOF
                return Ok(false);
            }
            Ok(n) => offset += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

fn kill_and_wait(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn make_even(v: u32) -> u32 {
    let c = v.max(2);
    if c % 2 == 0 {
        c
    } else {
        c + 1
    }
}
