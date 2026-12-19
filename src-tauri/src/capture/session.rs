use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::capture::audio::{AudioCaptureHandle, AudioTrackKind};
use crate::capture::encoder::RawVideoPipeEncoder;
use crate::capture::input_hook::InputHookHandle;
use crate::capture::pacer::CfrFramePacer;
use crate::capture::wgc::{
    ensure_thread_per_monitor_dpi_aware, prepare_wgc_capture, refresh_window_bounds,
    WgcSessionHandle,
};
use crate::capture::{
    round_up_even_dimensions, CaptureError, CaptureTargetRequest, RecordingConfig, RecordingResult,
    RecordingStatus,
};
use crate::motion::plan_auto_zoom;
use crate::project::defaults::{load_user_defaults, UserStyleDefaults};
use crate::project::schema::{ProjectSettings, RecordingEvents, TrimRange, SCHEMA_VERSION};
use crate::project::storage::ProjectBundle;

struct PacerOutcome {
    frames_encoded: u64,
    encoded_duration_sec: f64,
    error: Option<CaptureError>,
}

struct ActiveSession {
    bundle: ProjectBundle,
    project_name: String,
    target_label: String,
    encoder_name: String,
    fps: u32,
    width: u32,
    height: u32,
    dpi_scale: f64,
    t0: Instant,
    stop_flag: Arc<AtomicBool>,
    frames_encoded: Arc<AtomicU64>,
    warnings: Vec<String>,
    wgc: WgcSessionHandle,
    input: InputHookHandle,
    system_audio: Option<AudioCaptureHandle>,
    mic_audio: Option<AudioCaptureHandle>,
    pacer_thread: JoinHandle<PacerOutcome>,
}

/// Thread-safe recording session manager stored in Tauri managed state.
#[derive(Default)]
pub struct CaptureManager {
    active: Mutex<Option<ActiveSession>>,
}

impl CaptureManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
        }
    }

    pub fn status(&self) -> RecordingStatus {
        let guard = self.active.lock().unwrap();
        match guard.as_ref() {
            Some(sess) => RecordingStatus {
                is_recording: true,
                elapsed_sec: Instant::now()
                    .saturating_duration_since(sess.t0)
                    .as_secs_f64(),
                frames_encoded: sess.frames_encoded.load(Ordering::Relaxed),
                target_label: Some(sess.target_label.clone()),
                encoder: Some(sess.encoder_name.clone()),
                project_dir: Some(sess.bundle.root().to_string_lossy().into_owned()),
            },
            None => RecordingStatus::default(),
        }
    }

    pub fn start_recording(&self, config: RecordingConfig) -> Result<RecordingStatus, CaptureError> {
        let mut guard = self.active.lock().unwrap();
        if guard.is_some() {
            return Err(CaptureError::AlreadyRecording);
        }

        let fps = config.fps.clamp(15, 120);
        let project_dir = config.output_dir.clone().unwrap_or_else(default_session_dir);
        let bundle = ProjectBundle::new(&project_dir);
        bundle.ensure_dir()?;

        let tracked_hwnd = match config.target {
            CaptureTargetRequest::Window { hwnd } => Some(hwnd),
            _ => None,
        };

        // 1. Prepare free-threaded WGC (without starting capture yet) and create shared `t0` latch
        let origin = Arc::new(OnceLock::<Instant>::new());
        let mut wgc = prepare_wgc_capture(config.target.clone(), Arc::clone(&origin))?;

        let width = wgc.info.width;
        let height = wgc.info.height;
        let (encoded_w, encoded_h) = round_up_even_dimensions(width, height);
        let dpi_scale = wgc.info.dpi_scale;
        let target_label = wgc.info.target_label.clone();
        let mut warnings = wgc.info.warnings.clone();

        // 2. Spawn streaming FFmpeg encoder BEFORE starting WGC so it is warm and ready for frame 0
        let encoder = match RawVideoPipeEncoder::spawn(width, height, fps, &bundle.raw_video_path())
        {
            Ok(enc) => enc,
            Err(e) => {
                wgc.stop();
                return Err(e);
            }
        };
        let encoder_name = encoder.encoder_kind().display_name().to_string();

        // 3. Arm input hooks & optional WASAPI audio workers waiting on the shared `origin` latch
        let stop_flag = Arc::new(AtomicBool::new(false));
        let frames_encoded = Arc::new(AtomicU64::new(0));

        let input = match InputHookHandle::start(
            Arc::clone(&origin),
            Arc::clone(&wgc.live_bounds),
            tracked_hwnd,
            (encoded_w, encoded_h),
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = encoder.finish();
                wgc.stop();
                return Err(e);
            }
        };

        let system_audio = if config.capture_system_audio {
            Some(AudioCaptureHandle::start(
                AudioTrackKind::SystemLoopback,
                bundle.system_audio_path(),
                Arc::clone(&origin),
                Arc::clone(&stop_flag),
            ))
        } else {
            None
        };

        let mic_audio = if config.capture_mic_audio {
            Some(AudioCaptureHandle::start(
                AudioTrackKind::Microphone,
                bundle.mic_audio_path(),
                Arc::clone(&origin),
                Arc::clone(&stop_flag),
            ))
        } else {
            None
        };

        // 4. Spawn deterministic Constant Frame Rate (CFR) pacer waiting on the first real WGC frame.
        //    The instant WGC delivers frame 1 and latches `origin` (`t0`), the pacer wakes immediately
        //    and pipes frame 0 into the warm FFmpeg stdin (<16ms sync with events.json!).
        let frame_slot = Arc::clone(&wgc.frame_slot);
        let live_bounds = Arc::clone(&wgc.live_bounds);
        let pacer_stop = Arc::clone(&stop_flag);
        let pacer_counter = Arc::clone(&frames_encoded);
        let pacer_origin = Arc::clone(&origin);
        let frame_bytes = (width as usize) * (height as usize) * 4;

        let pacer_spawn = thread::Builder::new()
            .name("silq-cfr-pacer".to_string())
            .spawn(move || {
                ensure_thread_per_monitor_dpi_aware();
                let mut encoder = encoder;
                let mut pacer = CfrFramePacer::new(fps);
                let mut local_buf = vec![0u8; frame_bytes];
                let mut pipe_error: Option<CaptureError> = None;
                let mut tick_count: u64 = 0;

                // Wait cleanly for first real WGC frame arrival & `t0` latch (or early stop)
                let t0 = loop {
                    if pacer_stop.load(Ordering::Relaxed) {
                        let _ = encoder.finish();
                        return PacerOutcome {
                            frames_encoded: 0,
                            encoded_duration_sec: 0.0,
                            error: None,
                        };
                    }
                    let (lock, cvar) = &*frame_slot;
                    let guard = lock.lock().unwrap();
                    let (guard, _) = cvar
                        .wait_timeout_while(guard, Duration::from_millis(25), |f| f.seq == 0)
                        .unwrap();
                    if guard.seq > 0 {
                        if let Some(&latched) = pacer_origin.get() {
                            break latched;
                        }
                        break Instant::now();
                    }
                };

                while !pacer_stop.load(Ordering::Relaxed) {
                    let elapsed = Instant::now().saturating_duration_since(t0);
                    let due = pacer.frames_due_at(elapsed);

                    if due == 0 {
                        let next = pacer.next_deadline();
                        if next > elapsed {
                            let rem = next - elapsed;
                            if rem > Duration::from_millis(2) {
                                thread::sleep(rem - Duration::from_millis(2));
                            } else {
                                thread::yield_now();
                            }
                        }
                        continue;
                    }

                    // Keep tracked window DWM bounds up-to-date (~15Hz) even during static paints
                    tick_count += 1;
                    if let Some(hwnd) = tracked_hwnd {
                        if tick_count % 4 == 0 {
                            if let Some(fresh) = refresh_window_bounds(hwnd) {
                                if let Ok(mut b) = live_bounds.lock() {
                                    *b = fresh;
                                }
                            }
                        }
                    }

                    // Copy latest WGC frame once, then emit `due` CFR frames (duplicating on static screen)
                    {
                        let (lock, _) = &*frame_slot;
                        if let Ok(latest) = lock.lock() {
                            if latest.bgra.len() == local_buf.len() {
                                local_buf.copy_from_slice(&latest.bgra);
                            }
                        }
                    }

                    for _ in 0..due {
                        if let Err(e) = encoder.write_bgra_frame(&local_buf) {
                            pipe_error = Some(e);
                            break;
                        }
                        let total = pacer.mark_emitted(1);
                        pacer_counter.store(total, Ordering::Relaxed);
                    }

                    if pipe_error.is_some() {
                        break;
                    }
                }

                // Guarantee at least 1 frame was written so FFmpeg outputs a valid MP4
                if pipe_error.is_none() && pacer.frames_emitted() == 0 {
                    let (lock, _) = &*frame_slot;
                    if let Ok(latest) = lock.lock() {
                        if latest.bgra.len() == local_buf.len() {
                            local_buf.copy_from_slice(&latest.bgra);
                        }
                    }
                    if let Err(e) = encoder.write_bgra_frame(&local_buf) {
                        pipe_error = Some(e);
                    } else {
                        let total = pacer.mark_emitted(1);
                        pacer_counter.store(total, Ordering::Relaxed);
                    }
                }

                // Flush stdin EOF and finalize MP4 moov atom cleanly
                if let Err(e) = encoder.finish() {
                    if pipe_error.is_none() {
                        pipe_error = Some(e);
                    }
                }

                PacerOutcome {
                    frames_encoded: pacer.frames_emitted(),
                    encoded_duration_sec: pacer.encoded_duration_sec(),
                    error: pipe_error,
                }
            });

        let pacer_thread = match pacer_spawn {
            Ok(h) => h,
            Err(e) => {
                stop_flag.store(true, Ordering::SeqCst);
                let _ = input.stop();
                if let Some(a) = system_audio {
                    let _ = a.stop();
                }
                if let Some(a) = mic_audio {
                    let _ = a.stop();
                }
                wgc.stop();
                return Err(CaptureError::Io(e));
            }
        };

        // 5. Start WGC delivery & wait for the very first real frame to latch `t0`
        if let Err(e) = wgc.begin_capture() {
            stop_flag.store(true, Ordering::SeqCst);
            let _ = input.stop();
            let _ = pacer_thread.join();
            if let Some(a) = system_audio {
                let _ = a.stop();
            }
            if let Some(a) = mic_audio {
                let _ = a.stop();
            }
            wgc.stop();
            return Err(e);
        }

        let t0 = match wgc.wait_for_first_frame(Duration::from_secs(3)) {
            Ok(latched) => latched,
            Err(e) => {
                stop_flag.store(true, Ordering::SeqCst);
                let _ = input.stop();
                let _ = pacer_thread.join();
                if let Some(a) = system_audio {
                    let _ = a.stop();
                }
                if let Some(a) = mic_audio {
                    let _ = a.stop();
                }
                wgc.stop();
                return Err(e);
            }
        };

        let project_name = config
            .project_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| target_label.clone());

        if warnings.is_empty() {
            warnings = Vec::new();
        }

        let status = RecordingStatus {
            is_recording: true,
            elapsed_sec: 0.0,
            frames_encoded: 0,
            target_label: Some(target_label.clone()),
            encoder: Some(encoder_name.clone()),
            project_dir: Some(bundle.root().to_string_lossy().into_owned()),
        };

        *guard = Some(ActiveSession {
            bundle,
            project_name,
            target_label,
            encoder_name,
            fps,
            width: encoded_w,
            height: encoded_h,
            dpi_scale,
            t0,
            stop_flag,
            frames_encoded,
            warnings,
            wgc,
            input,
            system_audio,
            mic_audio,
            pacer_thread,
        });

        Ok(status)
    }

    pub fn stop_recording(&self) -> Result<RecordingResult, CaptureError> {
        let session = {
            let mut guard = self.active.lock().unwrap();
            guard.take().ok_or(CaptureError::NotRecording)?
        };

        // 1. Signal atomic stop across all capture threads
        session.stop_flag.store(true, Ordering::SeqCst);

        // 2. Shut down Win32 input hook cleanly via WM_QUIT and collect synchronized events
        let mut collected = session.input.stop();
        let mut warnings = session.warnings;
        if collected.dropped_events > 0 {
            warnings.push(format!(
                "Input hook dropped {} overflow events under heavy load",
                collected.dropped_events
            ));
        }

        // 3. Join CFR pacer -> closes FFmpeg stdin & finalizes MP4 moov atom
        let pacer_outcome = session
            .pacer_thread
            .join()
            .map_err(|_| CaptureError::Ffmpeg("CFR pacer thread panicked".to_string()))?;

        // 4. Stop free-threaded WGC session cleanly
        session.wgc.stop();

        // 5. Finalize optional WASAPI audio tracks
        let system_audio_path = session.system_audio.and_then(|h| {
            let res = h.stop();
            if let Some(w) = res.warning {
                warnings.push(w);
            }
            res.path.map(|p| p.to_string_lossy().into_owned())
        });
        let mic_audio_path = session.mic_audio.and_then(|h| {
            let res = h.stop();
            if let Some(w) = res.warning {
                warnings.push(w);
            }
            res.path.map(|p| p.to_string_lossy().into_owned())
        });

        if let Some(err) = pacer_outcome.error {
            return Err(err);
        }

        let duration_sec = pacer_outcome.encoded_duration_sec;

        // Clamp event timestamps cleanly within encoded CFR duration
        for s in &mut collected.cursor_samples {
            s.t_sec = s.t_sec.clamp(0.0, duration_sec);
        }
        for c in &mut collected.click_events {
            c.t_sec = c.t_sec.clamp(0.0, duration_sec);
        }
        for k in &mut collected.keystroke_events {
            k.t_sec = k.t_sec.clamp(0.0, duration_sec);
        }
        for sc in &mut collected.scroll_events {
            sc.t_sec = sc.t_sec.clamp(0.0, duration_sec);
        }

        // 6. Write events.json + auto-planned project.json atomically into bundle directory
        let events = RecordingEvents {
            schema_version: SCHEMA_VERSION,
            source_width: session.width,
            source_height: session.height,
            fps: session.fps as f64,
            duration_sec,
            dpi_scale: session.dpi_scale,
            cursor_samples: collected.cursor_samples,
            click_events: collected.click_events,
            keystroke_events: collected.keystroke_events,
            scroll_events: collected.scroll_events,
        };

        let user_defaults = load_user_defaults();
        let project = build_new_session_project(
            session.project_name,
            duration_sec,
            &events,
            &user_defaults,
        );

        session.bundle.save_events(&events)?;
        session.bundle.save_project(&project)?;

        Ok(RecordingResult {
            project_dir: session.bundle.root().to_string_lossy().into_owned(),
            raw_video_path: session.bundle.raw_video_path().to_string_lossy().into_owned(),
            events_path: session.bundle.events_path().to_string_lossy().into_owned(),
            project_path: session.bundle.project_path().to_string_lossy().into_owned(),
            system_audio_path,
            mic_audio_path,
            duration_sec,
            frames_encoded: pacer_outcome.frames_encoded,
            source_width: session.width,
            source_height: session.height,
            encoder_used: session.encoder_name,
            warnings,
        })
    }
}

/// Builds initial `ProjectSettings` for a freshly recorded session by inheriting
/// saved `UserStyleDefaults` (background, frame, motion, cursor, audio) and running
/// Auto-Zoom with the user's preferred motion parameters.
pub fn build_new_session_project(
    project_name: String,
    duration_sec: f64,
    events: &RecordingEvents,
    defaults: &UserStyleDefaults,
) -> ProjectSettings {
    let mut project = ProjectSettings::default();
    defaults.apply_to_project(&mut project);
    project.name = project_name;
    project.trim = TrimRange {
        in_sec: 0.0,
        out_sec: duration_sec,
    };
    project.zoom_segments = plan_auto_zoom(events, &project.motion);
    project
}

fn default_session_dir() -> PathBuf {
    let base = crate::project::storage::default_projects_root();
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
    base.join(format!("recording-{ts_ms}-{short_id}"))
}
