//! The microphone, for the desktop builds.
//!
//! tinyasr wants mono f32 at 16 kHz, and a microphone hands over whatever rate and channel
//! count it likes, so this converts and resamples on the audio callback thread and passes
//! whole 100 ms blocks to the recognizer. Nothing heavy runs on the callback, so recording
//! never glitches while the model is decoding.

use std::sync::mpsc::Sender;
use tinyasr_dictate_core::audio::{Resampler, BLOCK, SAMPLE_RATE};
use tinyasr_dictate_core::platform::Capture as CaptureHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// An open microphone. Dropping it stops the recording.
struct Open {
    _stream: cpal::Stream,
}

impl CaptureHandle for Open {}

pub fn start(sink: Sender<Vec<f32>>) -> Result<Box<dyn CaptureHandle>, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "no microphone was found".to_string())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("could not open the microphone: {e}"))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    // cpal 0.18 made the sample rate a plain number and takes the configuration by value.
    let rate = config.sample_rate;
    let channels = config.channels;

    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, config, rate, channels, sink),
        cpal::SampleFormat::I16 => build::<i16>(&device, config, rate, channels, sink),
        cpal::SampleFormat::U16 => build::<u16>(&device, config, rate, channels, sink),
        other => Err(format!("the microphone uses an unsupported sample format ({other:?})")),
    }?;
    stream
        .play()
        .map_err(|e| format!("could not start the microphone: {e}"))?;
    Ok(Box::new(Open { _stream: stream }))
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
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
            |err| tinyasr_dictate_core::config::log(&format!("microphone: {err}")),
            None,
        )
        .map_err(|e| format!("could not open the microphone: {e}"))
}
