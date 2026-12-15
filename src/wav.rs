//! Decoding an uploaded WAV file into what tinyasr wants: mono f32 at 16 kHz.

use crate::audio;

/// Decode a RIFF/WAVE file. Only WAV is supported, which is what the OpenAI-compatible
/// endpoint documents for this server.
pub fn decode_wav(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("that file is not a readable WAV: {e}"))?;
    let spec = reader.spec();
    if spec.channels == 0 {
        return Err("that WAV has no channels".to_string());
    }
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| format!("could not read the WAV: {e}"))?,
        hound::SampleFormat::Int => {
            let scale = match spec.bits_per_sample {
                8 => 128.0,
                16 => 32_768.0,
                24 => 8_388_608.0,
                32 => 2_147_483_648.0,
                other => return Err(format!("{other}-bit WAV is not supported")),
            };
            reader
                .samples::<i32>()
                .collect::<Result<Vec<i32>, _>>()
                .map_err(|e| format!("could not read the WAV: {e}"))?
                .into_iter()
                .map(|v| v as f32 / scale)
                .collect()
        }
    };
    if interleaved.is_empty() {
        return Err("that WAV holds no audio".to_string());
    }
    Ok(audio::to_16k_mono(
        &interleaved,
        spec.channels as usize,
        spec.sample_rate,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let spec = hound::WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut out = std::io::Cursor::new(Vec::new());
        {
            let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
            for s in samples {
                writer.write_sample(*s).unwrap();
            }
            writer.finalize().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn stereo_44k_is_mixed_and_resampled() {
        let data = wav(44_100, 2, &[1000i16; 44_100 * 2]);
        let audio = decode_wav(&data).unwrap();
        assert!((audio.len() as i64 - 16_000).abs() < 50, "got {}", audio.len());
        assert!(audio.iter().all(|s| (*s - 1000.0 / 32_768.0).abs() < 0.01));
    }

    #[test]
    fn junk_is_rejected_with_a_message() {
        assert!(decode_wav(b"not a wav").is_err());
    }
}
