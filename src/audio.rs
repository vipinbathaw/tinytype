use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream};

use crate::models::resample_16k;
use crate::overlay::Indicator;

/// An active microphone capture. cpal delivers native-rate mono f32 frames into
/// a shared buffer; no inference or network work happens on the audio thread.
pub struct Recorder {
    stream: Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    channels: usize,
    started: Instant,
}

pub struct Captured {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub elapsed: Duration,
}

impl Recorder {
    pub fn start(indicator: Arc<Indicator>) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .context("no microphone input device found")?;
        let config = device
            .default_input_config()
            .context("could not read the microphone's default input format")?;
        let sample_format = config.sample_format();
        let sample_rate = config.sample_rate();
        let channels = config.channels() as usize;
        if channels == 0 {
            bail!("microphone reported zero channels");
        }
        let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(16_000 * 8)));

        let stream = match sample_format {
            SampleFormat::F32 => build_stream::<f32>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::F64 => build_stream::<f64>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::I8 => build_stream::<i8>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::I16 => build_stream::<i16>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::I32 => build_stream::<i32>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::I64 => build_stream::<i64>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::U8 => build_stream::<u8>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::U16 => build_stream::<u16>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::U32 => build_stream::<u32>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            SampleFormat::U64 => build_stream::<u64>(
                &device,
                &config,
                samples.clone(),
                channels,
                indicator.clone(),
            )?,
            other => bail!("unsupported microphone sample format: {other:?}"),
        };
        stream
            .play()
            .context("could not start microphone capture")?;
        Ok(Self {
            stream,
            samples,
            sample_rate,
            channels,
            started: Instant::now(),
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn stop(self) -> Result<Captured> {
        let Self {
            stream,
            samples,
            sample_rate,
            channels,
            started,
        } = self;
        drop(stream);
        let data = samples
            .lock()
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default();
        let _ = channels;
        Ok(Captured {
            samples: data,
            sample_rate,
            elapsed: started.elapsed(),
        })
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    samples: Arc<Mutex<Vec<f32>>>,
    channels: usize,
    indicator: Arc<Indicator>,
) -> Result<Stream>
where
    T: SizedSample + Sample,
    f32: FromSample<T>,
{
    let err_fn = |err: cpal::Error| eprintln!("audio stream error: {err}");
    let stream = device
        .build_input_stream(
            config.config(),
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                // RMS over this callback's frames, fed to the HUD level meter.
                let mut energy = 0.0f64;
                let mut frames = 0usize;
                if let Ok(mut out) = samples.lock() {
                    out.reserve(data.len() / channels + 1);
                    for frame in data.chunks_exact(channels) {
                        let mut sum = 0.0f32;
                        for &sample in frame {
                            sum += f32::from_sample(sample);
                        }
                        let mono = sum / channels as f32;
                        energy += (mono as f64) * (mono as f64);
                        frames += 1;
                        out.push(mono);
                    }
                }
                if frames > 0 {
                    let rms = (energy / frames as f64).sqrt() as f32;
                    indicator.update_level(rms);
                }
            },
            err_fn,
            None,
        )
        .with_context(|| format!("could not open microphone stream ({config:?})"))?;
    Ok(stream)
}

impl Captured {
    /// Convert the captured audio to 16 kHz mono and enforce the safety cap.
    /// Returns the samples and whether the recording was cut at `max_secs`.
    pub fn into_pcm_16k(self, max_secs: u64) -> Result<(Vec<f32>, bool)> {
        let mut pcm = resample_16k(&self.samples, self.sample_rate)?;
        let limit = (max_secs as usize).saturating_mul(tinyasr::SAMPLE_RATE as usize);
        let truncated = pcm.len() > limit;
        if truncated {
            pcm.truncate(limit);
        }
        Ok((pcm, truncated))
    }
}

pub fn input_device_name() -> Result<String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .context("no microphone input device found")?;
    let name = device.to_string();
    let config = device
        .default_input_config()
        .context("could not read microphone format")?;
    Ok(format!(
        "{name} ({} Hz, {} ch, {:?})",
        config.sample_rate(),
        config.channels(),
        config.sample_format()
    ))
}

/// Write 16 kHz mono f32 audio as a 16-bit PCM WAV (used by debug capture and tests).
pub fn write_wav_16k(path: &Path, pcm: &[f32]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: tinyasr::SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .with_context(|| format!("create WAV {}", path.display()))?;
    for &sample in pcm {
        let s = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        writer.write_sample(s)?;
    }
    writer.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_at_safety_limit() {
        let captured = Captured {
            samples: vec![0.0; 16_000 * 7],
            sample_rate: 16_000,
            elapsed: Duration::from_secs(7),
        };
        let (pcm, truncated) = captured.into_pcm_16k(5).unwrap();
        assert!(truncated);
        assert_eq!(pcm.len(), 16_000 * 5);
    }
}
