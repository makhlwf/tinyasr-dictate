//! Reading a finished recording from disk.
//!
//! Everything the app does live comes from the microphone at 16 kHz. A file can be
//! anything, so it is decoded with symphonia and then mixed and resampled to the one
//! rate the engine takes, using the same resampler as the microphone.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as CodecError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// What can be opened, for the file dialog and for the message when something else is chosen.
pub const WILDCARD: &str =
    "Audio files|*.wav;*.mp3;*.m4a;*.aac;*.ogg;*.oga;*.flac|All files|*.*";

/// Decode `path` to 16 kHz mono, reporting frames decoded against the total when the
/// container knows it. `Err("cancelled")` means the user asked to stop.
pub fn decode_to_16k(
    path: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<Vec<f32>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("it could not be opened: {e}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("it is not a kind of audio I can read: {e}"))?;

    // The decoder borrows the track's parameters, so it is made here, inside the borrow,
    // and the few numbers the rest of the loop needs are copied out beside it.
    let (track_id, total, channels, rate, mut decoder) = {
        let track = match format.default_track(TrackType::Audio) {
            Some(track) => track,
            None => return Err("it has no sound in it".to_string()),
        };
        let params = match track.codec_params.as_ref().and_then(|params| params.audio()) {
            Some(params) => params,
            None => return Err("its sound is in a form I cannot decode".to_string()),
        };
        let channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(1).max(1);
        let rate = params.sample_rate.unwrap_or(44_100);
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| {
                format!(
                    "its sound is in a form I cannot decode ({e}); wav, mp3, m4a, ogg and flac work"
                )
            })?;
        crate::config::log(&format!(
            "file: {channels} channel(s) at {rate} Hz, {} frames expected, decoding",
            track.num_frames.unwrap_or(0)
        ));
        (track.id, track.num_frames.unwrap_or(0), channels, rate, decoder)
    };

    let mut interleaved: Vec<f32> = Vec::new();
    let mut frames = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(e) => {
                crate::config::log(&format!("file: reading stopped: {e}"));
                break;
            }
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(audio) => {
                let count = audio.samples_interleaved();
                let start = interleaved.len();
                interleaved.resize(start + count, f32::MID);
                audio.copy_to_slice_interleaved(&mut interleaved[start..]);
                frames += (count / channels as usize) as u64;
                progress(frames, total);
            }
            // A damaged packet in the middle of a long recording should not lose the rest.
            Err(CodecError::DecodeError(_)) => continue,
            Err(CodecError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("it stopped part way through: {e}")),
        }
    }
    crate::config::log(&format!(
        "file: decoded {} frames, {} samples of interleaved audio",
        frames,
        interleaved.len()
    ));
    if interleaved.is_empty() {
        return Err("it has no sound in it".to_string());
    }
    Ok(crate::audio::to_16k_mono(&interleaved, channels, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real file through the real decoder: one second of a tone, stereo at 44.1 kHz in,
    /// mono at 16 kHz out. This is the test that would have caught the symphonia 0.6 change
    /// of shape, so it is worth the second it takes.
    #[test]
    fn a_wav_file_comes_back_at_16k_mono() {
        let path = std::env::temp_dir().join("tinyasr-dictate-decode-test.wav");
        {
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: 44_100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&path, spec).expect("the test wav");
            for i in 0..44_100u32 {
                let phase = i as f32 / 44_100.0 * 440.0 * std::f32::consts::TAU;
                let value = (phase.sin() * 8_000.0) as i16;
                writer.write_sample(value).expect("a sample");
                writer.write_sample(value).expect("a sample");
            }
            writer.finalize().expect("the test wav is finished");
        }

        let mut reported = 0u64;
        let cancel = AtomicBool::new(false);
        let samples = decode_to_16k(&path, &mut |done, _total| reported = done, &cancel)
            .expect("the test wav decodes");
        let _ = std::fs::remove_file(&path);

        assert!(
            (15_900..=16_100).contains(&samples.len()),
            "one second at 16 kHz, got {} samples",
            samples.len()
        );
        assert!(reported > 0, "progress was never reported");
        assert!(
            samples.iter().any(|sample| sample.abs() > 0.01),
            "the tone survived"
        );
    }
}
