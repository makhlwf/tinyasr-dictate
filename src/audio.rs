//! Microphone capture, and the resampling every audio path shares.
//!
//! tinyasr wants mono f32 at 16 kHz. A microphone hands over whatever rate and channel
//! count it likes, so capture converts and resamples on the audio callback thread and
//! passes whole 100 ms blocks to the recognizer thread. Nothing heavy ever runs on the
//! callback, so recording never glitches while decoding.

pub const SAMPLE_RATE: u32 = 16_000;
pub const BLOCK: usize = 1_600; // 100 ms

/// Streaming linear resampler: feed it blocks at one rate, get them back at another.
pub struct Resampler {
    step: f64,
    pos: f64,
    prev: f32,
    primed: bool,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Resampler {
        Resampler {
            step: if to == 0 { 1.0 } else { from as f64 / to as f64 },
            pos: 0.0,
            prev: 0.0,
            primed: false,
        }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if (self.step - 1.0).abs() < f64::EPSILON {
            out.extend_from_slice(input);
            return;
        }
        for &sample in input {
            if !self.primed {
                self.prev = sample;
                self.primed = true;
                out.push(sample);
                continue;
            }
            self.pos += 1.0;
            while self.pos >= self.step {
                self.pos -= self.step;
                let t = (self.pos / self.step) as f32;
                out.push(self.prev + (sample - self.prev) * t);
            }
            self.prev = sample;
        }
    }
}

/// Mix interleaved samples down to mono.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Whole-buffer conversion, used for uploaded audio.
pub fn to_16k_mono(interleaved: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    let mono = to_mono(interleaved, channels);
    if rate == SAMPLE_RATE {
        return mono;
    }
    let mut resampler = Resampler::new(rate, SAMPLE_RATE);
    let mut out = Vec::with_capacity(mono.len() * SAMPLE_RATE as usize / rate.max(1) as usize + 1);
    resampler.push(&mono, &mut out);
    out
}

#[cfg(windows)]
mod platform {
    use super::{Resampler, BLOCK, SAMPLE_RATE};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::mpsc::Sender;

    /// An open microphone. Dropping it stops the recording.
    pub struct Capture {
        _stream: cpal::Stream,
        pub rate: u32,
        pub channels: u16,
    }

    pub fn start(sink: Sender<Vec<f32>>) -> Result<Capture, String> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "no microphone was found".to_string())?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("could not open the microphone: {e}"))?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let rate = config.sample_rate.0;
        let channels = config.channels;

        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, rate, channels, sink),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, rate, channels, sink),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, rate, channels, sink),
            other => Err(format!("the microphone uses an unsupported sample format ({other:?})")),
        }?;
        stream
            .play()
            .map_err(|e| format!("could not start the microphone: {e}"))?;
        Ok(Capture {
            _stream: stream,
            rate,
            channels,
        })
    }

    fn build<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        rate: u32,
        channels: u16,
        sink: Sender<Vec<f32>>,
    ) -> Result<cpal::Stream, String>
    where
        T: cpal::SizedSample + cpal::Sample,
        f32: cpal::FromSample<T>,
    {
        let mut resampler = Resampler::new(rate, SAMPLE_RATE);
        let mut mono: Vec<f32> = Vec::new();
        let mut resampled: Vec<f32> = Vec::new();
        let mut pending: Vec<f32> = Vec::new();
        let frame_count = channels.max(1) as usize;
        device
            .build_input_stream(
                config,
                move |data: &[T], _| {
                    mono.clear();
                    for frame in data.chunks(frame_count) {
                        let mut sum = 0.0f32;
                        for sample in frame {
                            sum += sample.to_sample::<f32>();
                        }
                        mono.push(sum / frame.len() as f32);
                    }
                    resampled.clear();
                    resampler.push(&mono, &mut resampled);
                    pending.extend_from_slice(&resampled);
                    while pending.len() >= BLOCK {
                        let block: Vec<f32> = pending.drain(..BLOCK).collect();
                        if sink.send(block).is_err() {
                            break;
                        }
                    }
                },
                |err| crate::config::log(&format!("microphone: {err}")),
                None,
            )
            .map_err(|e| format!("could not open the microphone: {e}"))
    }
}

#[cfg(not(windows))]
mod platform {
    use std::sync::mpsc::Sender;

    pub struct Capture {
        pub rate: u32,
        pub channels: u16,
    }

    pub fn start(_sink: Sender<Vec<f32>>) -> Result<Capture, String> {
        Err("microphone capture is Windows only".to_string())
    }
}

pub use platform::start;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_mix_averages_channels() {
        let mono = to_mono(&[1.0, 0.0, 0.5, 0.5], 2);
        assert_eq!(mono, vec![0.5, 0.5]);
    }

    #[test]
    fn resampling_keeps_duration() {
        let input: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.01).sin()).collect();
        let mut resampler = Resampler::new(48_000, SAMPLE_RATE);
        let mut out = Vec::new();
        resampler.push(&input, &mut out);
        let expected = 16_000;
        assert!(
            (out.len() as i64 - expected).abs() <= 2,
            "got {} samples, expected about {expected}",
            out.len()
        );
    }

    #[test]
    fn same_rate_passes_through() {
        let input = vec![0.1f32; 100];
        let mut resampler = Resampler::new(SAMPLE_RATE, SAMPLE_RATE);
        let mut out = Vec::new();
        resampler.push(&input, &mut out);
        assert_eq!(out, input);
    }
}
