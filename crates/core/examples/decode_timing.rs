//! What the release profile's size setting costs on the path a user feels.
//!
//! The engine keeps its own speed setting in the profile, so this example times the two
//! pieces that sit outside it and that run whenever a recording is opened or a microphone
//! block arrives: symphonia decoding a file, and the resampler that follows it.
//!
//! CI runs it twice on one machine, once at the shipped profile and once with the size
//! setting lifted, and prints both medians beside the spread of the samples. A difference
//! smaller than that spread is noise, not a cost.
//!
//! Run it by hand with:
//!   cargo run --release -p tinyasr-dictate-core --example decode_timing

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use tinyasr_dictate_core::audio;
use tinyasr_dictate_core::audiofile;

/// Long enough to be a real recording rather than a rounding error: a dictation app sees
/// utterances of a few seconds, and a file import sees minutes.
const SECONDS: u32 = 30;
/// What a sound card or a phone hands over before the resampler touches it.
const MIC_RATE: u32 = 48_000;
/// Odd on purpose: the median of an odd number of runs is one of the runs, not an average
/// of two that hides a stall.
const REPEATS: usize = 9;

/// A fixed recording, written the same way every time: a sweep from 200 Hz to 3 kHz, so the
/// decoder cannot special-case anything, as stereo 16-bit at 44.1 kHz.
fn write_fixture(path: &PathBuf) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer =
        hound::WavWriter::create(path, spec).map_err(|e| format!("the fixture: {e}"))?;
    let frames = 44_100u32 * SECONDS;
    for i in 0..frames {
        let through = i as f32 / frames as f32;
        let hertz = 200.0 + 2_800.0 * through;
        let phase = i as f32 / 44_100.0 * hertz * std::f32::consts::TAU;
        let value = (phase.sin() * 8_000.0) as i16;
        writer.write_sample(value).map_err(|e| format!("a sample: {e}"))?;
        writer.write_sample(value).map_err(|e| format!("a sample: {e}"))?;
    }
    writer.finalize().map_err(|e| format!("the fixture: {e}"))
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn main() {
    let path = std::env::temp_dir().join("tinyasr-decode-timing.wav");
    if let Err(problem) = write_fixture(&path) {
        eprintln!("could not write the fixture: {problem}");
        std::process::exit(1);
    }

    let cancel = AtomicBool::new(false);
    let mut quiet = |_done: u64, _total: u64| {};

    // One decode before timing anything: it fills the page cache and the decoder's own
    // allocations, which would otherwise be charged to whichever run happened to go first.
    let warm = match audiofile::decode_to_16k(&path, &mut quiet, &cancel) {
        Ok(samples) => samples,
        Err(problem) => {
            eprintln!("the fixture does not decode: {problem}");
            std::process::exit(1);
        }
    };

    // A benchmark that quietly measures the wrong amount of audio is worse than one that
    // fails, so the length is checked before any number is printed.
    let expected = SECONDS as usize * audio::SAMPLE_RATE as usize;
    let off = warm.len().abs_diff(expected);
    if off > expected / 100 {
        eprintln!(
            "the fixture decoded to {} samples, expected about {expected}",
            warm.len()
        );
        std::process::exit(1);
    }

    let mut decode = Vec::with_capacity(REPEATS);
    for _ in 0..REPEATS {
        let start = Instant::now();
        match audiofile::decode_to_16k(&path, &mut quiet, &cancel) {
            Ok(samples) => decode.push(start.elapsed()),
            Err(problem) => {
                eprintln!("a timed decode failed: {problem}");
                std::process::exit(1);
            }
        }
    }
    let _ = std::fs::remove_file(&path);

    // The resampler on its own, with what a sound card hands over: 30 seconds of stereo at
    // 48 kHz, mixed to mono and brought to 16 kHz, which is the work every microphone block
    // does while the user is talking.
    let mut interleaved = Vec::with_capacity(SECONDS as usize * MIC_RATE as usize * 2);
    for i in 0..SECONDS as usize * MIC_RATE as usize {
        let phase = i as f32 / MIC_RATE as f32 * 220.0 * std::f32::consts::TAU;
        let value = phase.sin() * 0.5;
        interleaved.push(value);
        interleaved.push(value);
    }

    let mut resample = Vec::with_capacity(REPEATS);
    for _ in 0..REPEATS {
        let start = Instant::now();
        let mono = audio::to_16k_mono(&interleaved, 2, MIC_RATE);
        resample.push(start.elapsed());
        std::hint::black_box(&mono);
    }

    let decode_median = median(decode.clone());
    let resample_median = median(resample.clone());
    println!("TIMING decode_median_ms {:.1}", millis(decode_median));
    println!("TIMING decode_min_ms {:.1}", millis(*decode.iter().min().unwrap()));
    println!("TIMING decode_max_ms {:.1}", millis(*decode.iter().max().unwrap()));
    println!("TIMING resample_median_ms {:.1}", millis(resample_median));
    println!("TIMING resample_min_ms {:.1}", millis(*resample.iter().min().unwrap()));
    println!("TIMING resample_max_ms {:.1}", millis(*resample.iter().max().unwrap()));
    println!("TIMING repeats {REPEATS}");
    println!(
        "TIMING decoded_seconds {:.1}",
        warm.len() as f64 / audio::SAMPLE_RATE as f64
    );
}
