//! Optional second movie for full-display Annotate on Windows.
//! CPAL opens a WASAPI loopback stream when the input is a render device.
use super::MovieQuality;
use anyhow::{Context, Result, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use scrawl_capture::win::media::{DISPLAY_EXPORT, FinishDisplay};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Instant,
};

pub(super) fn quality(original: MovieQuality) -> MovieQuality {
    if !matches!(original, MovieQuality::Compact)
        || !crate::labs::feature_on(crate::labs::Feature::AnnotateDisplayAudio)
    {
        return original;
    }
    let labs = crate::app_settings::AppSettings::saved_labs();
    if !labs.annotate_display_audio {
        return original;
    }
    DISPLAY_EXPORT.get_or_init(|| start);
    MovieQuality::AnnotatedDisplay(
        labs.display_fps.clamp(1, 500),
        labs.compact_fps.clamp(1, 500),
    )
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn ffmpeg() -> Result<PathBuf> {
    let bundled = std::env::current_exe()?.with_file_name("ffmpeg.exe");
    if bundled.is_file() {
        return Ok(bundled);
    }
    let paths = std::env::var_os("PATH").context("FFmpeg missing")?;
    std::env::split_paths(&paths)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("ffmpeg.exe"))
        .find(|p| p.is_file())
        .context("FFmpeg missing")
}

fn start(movie: &Path, epoch: Instant, compact: u32) -> Result<FinishDisplay> {
    let exe = ffmpeg()?;
    let movie = movie.to_owned();
    let device = cpal::default_host()
        .default_output_device()
        .context("No playback endpoint")?;
    let config = device.default_output_config()?.config();
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let (tx, rx) = mpsc::sync_channel::<(u64, Vec<f32>)>(128);
    let stream = device.build_input_stream(
        config,
        move |samples: &[f32], info| {
            let stamp = info.timestamp();
            let latency = stamp.callback.duration_since(stamp.capture);
            let elapsed = epoch.elapsed().saturating_sub(latency);
            let frame = (elapsed.as_secs_f64() * f64::from(rate)).round() as u64;
            let _ = tx.try_send((frame, samples.to_vec()));
        },
        |_| eprintln!("Display audio stream interrupted"),
        None,
    )?;
    let path = movie.with_file_name("system.partial.wav");
    let file = fs::File::create_new(&path)?;
    let temp = Temp(path);
    let mut wav = hound::WavWriter::new(
        std::io::BufWriter::new(file),
        hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    let worker = std::thread::Builder::new()
        .name("display-audio".into())
        .spawn(move || -> Result<Temp> {
            let mut cursor = 0;
            for (frame, data) in rx {
                // WASAPI can stop delivering packets while the endpoint is silent.
                if frame > cursor + u64::from(rate) / 100 || cursor == 0 {
                    for _ in cursor..frame {
                        wav.write_sample(0i16)?;
                        wav.write_sample(0i16)?;
                    }
                    cursor = frame;
                }
                for pair in data.chunks_exact(channels) {
                    for value in [pair[0], pair.get(1).copied().unwrap_or(pair[0])] {
                        wav.write_sample((value * 32767.) as i16)?;
                    }
                    cursor += 1;
                }
            }
            // Keep a valid stream even when the device stayed silent.
            for _ in 0..2 {
                wav.write_sample(0i16)?;
            }
            wav.finalize()?;
            Ok(temp)
        })?;
    stream.play()?;
    Ok(Box::new(move || {
        drop(stream);
        Box::new(move |offset| {
            let audio = worker
                .join()
                .map_err(|_| anyhow::anyhow!("Audio writer stopped"))??;
            export(&exe, &movie, &audio.0, compact, offset)
        })
    }))
}

fn export(exe: &Path, movie: &Path, audio: &Path, compact: u32, offset: u64) -> Result<()> {
    let full = Temp(movie.with_file_name("screen.partial.mp4"));
    let small = Temp(movie.with_file_name("compact.partial.mp4"));
    let screen = movie.with_file_name("screen.mp4");
    ensure!(!screen.exists(), "Screen recording already exists");
    let filter = format!(
        "fps={compact},scale=w='min(1920,iw)':h='min(1920,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
    );
    let trim = format!(
        "apad,atrim=start={}.{:03},asetpts=PTS-STARTPTS",
        offset / 1000,
        offset % 1000
    );
    let run = |encoder: &str| -> Result<bool> {
        let status = crate::desktop::background_process::command(exe)
            .args(["-nostdin", "-loglevel", "error", "-y", "-i"])
            .arg(movie)
            .arg("-i")
            .arg(audio)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "copy",
                "-af",
                &trim,
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-shortest",
                "-movflags",
                "+faststart",
            ])
            .arg(&full.0)
            .args([
                "-map",
                "0:v:0",
                "-an",
                "-vf",
                &filter,
                "-c:v",
                encoder,
                "-b:v",
                "5M",
                "-movflags",
                "+faststart",
            ])
            .arg(&small.0)
            .status()?;
        Ok(status.success())
    };
    ensure!(
        run("h264_nvenc")? || run("libx264")?,
        "FFmpeg export failed"
    );
    fs::rename(&full.0, screen)?;
    fs::rename(&small.0, movie)?;
    Ok(())
}
