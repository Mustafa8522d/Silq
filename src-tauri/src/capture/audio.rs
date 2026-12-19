use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioTrackKind {
    SystemLoopback,
    Microphone,
}

impl AudioTrackKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SystemLoopback => "System Audio (WASAPI Loopback)",
            Self::Microphone => "Microphone (WASAPI Capture)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioCaptureResult {
    pub path: Option<PathBuf>,
    pub frames_written: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub warning: Option<String>,
}

/// Minimal streaming 16-bit PCM RIFF/WAVE writer that patches final header sizes on close.
pub struct Pcm16WavWriter {
    writer: BufWriter<File>,
    channels: u16,
    sample_rate: u32,
    data_bytes_written: u32,
}

impl Pcm16WavWriter {
    pub fn create(path: &Path, sample_rate: u32, channels: u16) -> std::io::Result<Self> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        write_wav_header(&mut writer, sample_rate, channels, 0)?;
        Ok(Self {
            writer,
            channels,
            sample_rate,
            data_bytes_written: 0,
        })
    }

    pub fn write_i16_samples(&mut self, samples: &[i16]) -> std::io::Result<()> {
        for &s in samples {
            self.writer.write_all(&s.to_le_bytes())?;
        }
        let added = (samples.len() * 2) as u32;
        self.data_bytes_written = self.data_bytes_written.saturating_add(added);
        Ok(())
    }

    pub fn write_silence_frames(&mut self, frames: usize) -> std::io::Result<()> {
        let total_samples = frames * (self.channels as usize);
        const CHUNK: [u8; 4096] = [0u8; 4096];
        let mut remaining_bytes = total_samples * 2;
        while remaining_bytes > 0 {
            let n = remaining_bytes.min(CHUNK.len());
            self.writer.write_all(&CHUNK[..n])?;
            self.data_bytes_written = self.data_bytes_written.saturating_add(n as u32);
            remaining_bytes -= n;
        }
        Ok(())
    }

    pub fn finalize(mut self) -> std::io::Result<u64> {
        self.writer.flush()?;
        let mut file = self.writer.into_inner().map_err(|e| e.into_error())?;
        file.seek(SeekFrom::Start(0))?;
        write_wav_header(
            &mut file,
            self.sample_rate,
            self.channels,
            self.data_bytes_written,
        )?;
        file.flush()?;
        let bytes_per_frame = (self.channels as u64).max(1) * 2;
        Ok(self.data_bytes_written as u64 / bytes_per_frame)
    }
}

fn write_wav_header<W: Write>(
    w: &mut W,
    sample_rate: u32,
    channels: u16,
    data_bytes: u32,
) -> std::io::Result<()> {
    let bits_per_sample: u16 = 16;
    let block_align: u16 = channels.saturating_mul(bits_per_sample / 8);
    let byte_rate: u32 = sample_rate.saturating_mul(block_align as u32);
    let riff_chunk_size: u32 = 36u32.saturating_add(data_bytes);

    w.write_all(b"RIFF")?;
    w.write_all(&riff_chunk_size.to_le_bytes())?;
    w.write_all(b"WAVE")?;
    w.write_all(b"fmt ")?;
    w.write_all(&16u32.to_le_bytes())?; // PCM fmt chunk size
    w.write_all(&1u16.to_le_bytes())?; // AudioFormat = 1 (PCM)
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&byte_rate.to_le_bytes())?;
    w.write_all(&block_align.to_le_bytes())?;
    w.write_all(&bits_per_sample.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_bytes.to_le_bytes())?;
    Ok(())
}

pub struct AudioCaptureHandle {
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<AudioCaptureResult>>,
}

impl AudioCaptureHandle {
    /// Starts an optional WASAPI capture track. Never fails the recording session if no
    /// audio endpoint is available — instead records a clean diagnostic warning.
    pub fn start(
        kind: AudioTrackKind,
        output_path: PathBuf,
        origin: Arc<OnceLock<Instant>>,
        stop_flag: Arc<AtomicBool>,
    ) -> Self {
        let stop_clone = Arc::clone(&stop_flag);
        let (ready_tx, ready_rx) = bounded::<()>(1);

        let worker = thread::Builder::new()
            .name(match kind {
                AudioTrackKind::SystemLoopback => "silq-wasapi-loopback".to_string(),
                AudioTrackKind::Microphone => "silq-wasapi-mic".to_string(),
            })
            .spawn(move || {
                #[cfg(windows)]
                {
                    win_audio::run_wasapi_capture(kind, output_path, origin, stop_clone, ready_tx)
                }
                #[cfg(not(windows))]
                {
                    let _ = ready_tx.send(());
                    let _ = (output_path, origin, stop_clone);
                    AudioCaptureResult {
                        path: None,
                        frames_written: 0,
                        sample_rate: 0,
                        channels: 0,
                        warning: Some(format!(
                            "{} skipped: WASAPI is only available on Windows",
                            kind.label()
                        )),
                    }
                }
            })
            .ok();

        let _ = ready_rx.recv_timeout(Duration::from_millis(800));

        Self { stop_flag, worker }
    }

    pub fn stop(mut self) -> AudioCaptureResult {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.worker
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or(AudioCaptureResult {
                path: None,
                frames_written: 0,
                sample_rate: 0,
                channels: 0,
                warning: Some("Audio capture thread did not complete cleanly".to_string()),
            })
    }
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
mod win_audio {
    use super::*;

    use crossbeam_channel::Sender;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eRender, IAudioCaptureClient, IAudioClient,
        IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
        WAVEFORMATEXTENSIBLE,
    };
    use windows::Win32::Media::KernelStreaming::KSDATAFORMAT_SUBTYPE_PCM;
    use windows::Win32::Media::Multimedia::{
        KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    const WAVE_FORMAT_PCM_TAG: u16 = 1;
    const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;

    #[derive(Debug, Clone, Copy)]
    enum SampleFormat {
        Float32,
        Int16,
        Int24,
        Int32,
    }

    fn parse_sample_format(fmt_ptr: *const WAVEFORMATEX) -> Option<(u32, u16, SampleFormat)> {
        let base = unsafe { std::ptr::read_unaligned(fmt_ptr) };
        let sample_rate = base.nSamplesPerSec;
        let channels = base.nChannels;
        let bits = base.wBitsPerSample;
        let tag = base.wFormatTag;

        if sample_rate == 0 || channels == 0 {
            return None;
        }

        let is_float = if tag == WAVE_FORMAT_IEEE_FLOAT as u16 {
            true
        } else if tag == WAVE_FORMAT_EXTENSIBLE_TAG && base.cbSize >= 22 {
            let ext = unsafe { std::ptr::read_unaligned(fmt_ptr as *const WAVEFORMATEXTENSIBLE) };
            let sub = ext.SubFormat;
            if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                true
            } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
                false
            } else {
                return None;
            }
        } else if tag == WAVE_FORMAT_PCM_TAG {
            false
        } else {
            return None;
        };

        let fmt = match (is_float, bits) {
            (true, 32) => SampleFormat::Float32,
            (false, 16) => SampleFormat::Int16,
            (false, 24) => SampleFormat::Int24,
            (false, 32) => SampleFormat::Int32,
            _ => return None,
        };

        Some((sample_rate, channels, fmt))
    }

    fn convert_packet_to_i16(
        data: &[u8],
        frames: usize,
        channels: usize,
        fmt: SampleFormat,
        out: &mut Vec<i16>,
    ) {
        out.clear();
        let total_samples = frames * channels;
        out.reserve(total_samples);

        match fmt {
            SampleFormat::Float32 => {
                for chunk in data.chunks_exact(4).take(total_samples) {
                    let v = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    let clamped = v.clamp(-1.0, 1.0);
                    out.push((clamped * 32767.0).round() as i16);
                }
            }
            SampleFormat::Int16 => {
                for chunk in data.chunks_exact(2).take(total_samples) {
                    out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
                }
            }
            SampleFormat::Int24 => {
                for chunk in data.chunks_exact(3).take(total_samples) {
                    // Sign-extend 24-bit little-endian integer into upper bits of i32 then >> 16
                    let raw = ((chunk[0] as i32) << 8)
                        | ((chunk[1] as i32) << 16)
                        | ((chunk[2] as i32) << 24);
                    out.push((raw >> 16) as i16);
                }
            }
            SampleFormat::Int32 => {
                for chunk in data.chunks_exact(4).take(total_samples) {
                    let v = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    out.push((v >> 16) as i16);
                }
            }
        }
    }

    pub fn run_wasapi_capture(
        kind: AudioTrackKind,
        output_path: PathBuf,
        origin: Arc<OnceLock<Instant>>,
        stop_flag: Arc<AtomicBool>,
        ready_tx: Sender<()>,
    ) -> AudioCaptureResult {
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };

        let result = (|| -> Result<AudioCaptureResult, String> {
            let enumerator: IMMDeviceEnumerator =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                    .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;

            let device = match kind {
                AudioTrackKind::SystemLoopback => {
                    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
                        .map_err(|e| format!("No active audio playback device for loopback: {e}"))?
                }
                AudioTrackKind::Microphone => unsafe {
                    enumerator
                        .GetDefaultAudioEndpoint(eCapture, eCommunications)
                        .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eConsole))
                }
                .map_err(|e| format!("No active microphone capture device found: {e}"))?,
            };

            let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
                .map_err(|e| format!("Failed to activate IAudioClient: {e}"))?;

            let mix_fmt_ptr = unsafe { audio_client.GetMixFormat() }
                .map_err(|e| format!("Failed to query WASAPI mix format: {e}"))?;

            let parsed = parse_sample_format(mix_fmt_ptr);
            let stream_flags = match kind {
                AudioTrackKind::SystemLoopback => AUDCLNT_STREAMFLAGS_LOOPBACK,
                AudioTrackKind::Microphone => 0,
            };

            // 100ms shared-mode ring buffer (10_000_000 reference-time units per second)
            let init_res = unsafe {
                audio_client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    stream_flags,
                    1_000_000,
                    0,
                    mix_fmt_ptr,
                    None,
                )
            };
            unsafe {
                CoTaskMemFree(Some(mix_fmt_ptr.cast()));
            }
            init_res.map_err(|e| format!("IAudioClient::Initialize failed: {e}"))?;

            let (sample_rate, channels, sample_fmt) = parsed.ok_or_else(|| {
                "Unsupported WASAPI mix format (expected PCM16/24/32 or Float32)".to_string()
            })?;

            let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService() }
                .map_err(|e| format!("Failed to acquire IAudioCaptureClient: {e}"))?;

            let mut wav = Pcm16WavWriter::create(&output_path, sample_rate, channels)
                .map_err(|e| format!("Failed creating WAV output '{}': {e}", output_path.display()))?;

            unsafe { audio_client.Start() }
                .map_err(|e| format!("IAudioClient::Start failed: {e}"))?;

            // Notify session controller that WASAPI is armed and ready
            let _ = ready_tx.send(());

            let mut scratch_i16: Vec<i16> = Vec::with_capacity(4096);
            let mut frames_written: u64 = 0;
            let bytes_per_sample: usize = match sample_fmt {
                SampleFormat::Float32 | SampleFormat::Int32 => 4,
                SampleFormat::Int24 => 3,
                SampleFormat::Int16 => 2,
            };
            let bytes_per_frame = (channels as usize) * bytes_per_sample;
            let silence_deadband_frames = (sample_rate as u64 / 40).max(256); // ~25ms

            while !stop_flag.load(Ordering::Relaxed) {
                let mut packet_frames = unsafe { capture_client.GetNextPacketSize() }.unwrap_or(0);
                let mut got_packet = false;

                while packet_frames > 0 {
                    got_packet = true;
                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;

                    if unsafe {
                        capture_client.GetBuffer(
                            &mut data_ptr,
                            &mut num_frames,
                            &mut flags,
                            None,
                            None,
                        )
                    }
                    .is_err()
                    {
                        break;
                    }

                    if let Some(&t0) = origin.get() {
                        let _ = t0;
                        let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0
                            || data_ptr.is_null();
                        if is_silent {
                            let _ = wav.write_silence_frames(num_frames as usize);
                        } else {
                            let byte_len = (num_frames as usize) * bytes_per_frame;
                            let slice = unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                            convert_packet_to_i16(
                                slice,
                                num_frames as usize,
                                channels as usize,
                                sample_fmt,
                                &mut scratch_i16,
                            );
                            let _ = wav.write_i16_samples(&scratch_i16);
                        }
                        frames_written += num_frames as u64;
                    }

                    let _ = unsafe { capture_client.ReleaseBuffer(num_frames) };
                    packet_frames = unsafe { capture_client.GetNextPacketSize() }.unwrap_or(0);
                }

                // WASAPI loopback emits 0 packets during desktop silence; pad silence frames
                // against wall-clock `t0` so WAV tracks stay sample-synced with `raw.mp4`.
                if !got_packet {
                    if let Some(&t0) = origin.get() {
                        let elapsed = Instant::now().saturating_duration_since(t0);
                        let target_frames =
                            ((elapsed.as_nanos() * sample_rate as u128) / 1_000_000_000u128) as u64;
                        if target_frames > frames_written + silence_deadband_frames {
                            let deficit = (target_frames - frames_written) as usize;
                            let _ = wav.write_silence_frames(deficit);
                            frames_written += deficit as u64;
                        }
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }

            let _ = unsafe { audio_client.Stop() };
            let finalized_frames = wav
                .finalize()
                .map_err(|e| format!("Failed finalizing WAV header: {e}"))?;

            Ok(AudioCaptureResult {
                path: Some(output_path.clone()),
                frames_written: finalized_frames,
                sample_rate,
                channels,
                warning: None,
            })
        })();

        if com_ok {
            unsafe {
                CoUninitialize();
            }
        }

        match result {
            Ok(res) => res,
            Err(err_msg) => {
                let _ = ready_tx.send(());
                let _ = std::fs::remove_file(&output_path);
                AudioCaptureResult {
                    path: None,
                    frames_written: 0,
                    sample_rate: 0,
                    channels: 0,
                    warning: Some(format!("{} skipped gracefully: {err_msg}", kind.label())),
                }
            }
        }
    }
}
