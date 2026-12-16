//! Reading a finished recording from disk.
//!
//! Everything the app does live comes from the microphone at 16 kHz. A file can be
//! anything, so it is decoded with symphonia and then mixed and resampled to the one
//! rate the engine takes, using the same resampler as the microphone.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as CodecError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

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
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("it is not a kind of audio I can read: {e}"))?;
    let mut format = probed.format;

    let track = match format.default_track() {
        Some(track) => track,
        None => return Err("it has no sound in it".to_string()),
    };
    let track_id = track.id;
    let params = track.codec_params.clone();
    let channels = params.channels.map(|c| c.count()).unwrap_or(1).max(1);
    let rate = params.sample_rate.unwrap_or(44_100);
    let total = params.n_frames.unwrap_or(0);

    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|e| {
            format!(
                "its sound is in a form I cannot decode ({e}); wav, mp3, m4a, ogg and flac work"
            )
        })?;

    let mut interleaved: Vec<f32> = Vec::new();
    let mut frames = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(audio) => {
                let spec = *audio.spec();
                let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
                buffer.copy_interleaved_ref(audio);
                let samples = buffer.samples();
                interleaved.extend_from_slice(samples);
                frames += (samples.len() / channels) as u64;
                progress(frames, total);
            }
            // A damaged packet in the middle of a long recording should not lose the rest.
            Err(CodecError::DecodeError(_)) => continue,
            Err(CodecError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("it stopped part way through: {e}")),
        }
    }
    if interleaved.is_empty() {
        return Err("it has no sound in it".to_string());
    }
    Ok(crate::audio::to_16k_mono(&interleaved, channels, rate))
}
