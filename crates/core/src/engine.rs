//! The dictation engine.
//!
//! One thread owns the loaded model, the microphone and the tinyasr session. The GUI
//! sends it commands and reads its events, so a model load (seconds) or a decode never
//! freezes the window, and audio capture never waits on the recognizer.

use crate::config::{self, Config};
use crate::platform::{Platform, Tone};
use crate::models::Store;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tinyasr::{Event, Session, Word};
use patois::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    /// Start listening, or stop if already listening.
    Toggle,
    Start,
    Stop,
    /// Reload the model on the next start.
    Reload,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Typed,
    Clipboard,
    Nothing,
}

#[derive(Debug, Clone)]
pub enum Ev {
    Status(String),
    Listening(bool),
    Transcript {
        text: String,
        delivery: Delivery,
    },
    /// The text so far, as it is being recognized, for the window to show live.
    Live(String),
    /// The language the identifier chose, by its spoken name.
    Language(String),
    Error(String),
}

pub struct Handle {
    tx: Sender<Cmd>,
    rx: Mutex<Receiver<Ev>>,
}

impl Handle {
    pub fn spawn(store: Arc<Store>, cfg: Arc<Mutex<Config>>, platform: Arc<dyn Platform>) -> Handle {
        let (cmd_tx, cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        std::thread::Builder::new()
            .name("dictation".to_string())
            .spawn(move || run(store, cfg, platform, cmd_rx, ev_tx))
            .expect("the dictation thread could not start");
        Handle {
            tx: cmd_tx,
            rx: Mutex::new(ev_rx),
        }
    }

    /// A sender the hotkey thread and the buttons can keep, without holding the handle.
    pub fn sender(&self) -> Sender<Cmd> {
        self.tx.clone()
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    /// Everything the engine has said since the last call.
    pub fn poll(&self) -> Vec<Ev> {
        let mut events = Vec::new();
        if let Ok(rx) = self.rx.lock() {
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
        }
        events
    }
}

fn run(
    store: Arc<Store>,
    cfg: Arc<Mutex<Config>>,
    platform: Arc<dyn Platform>,
    cmds: Receiver<Cmd>,
    events: Sender<Ev>,
) {
    loop {
        let command = match cmds.recv() {
            Ok(command) => command,
            Err(_) => break,
        };
        match command {
            Cmd::Shutdown => break,
            Cmd::Start | Cmd::Toggle => match dictate(&store, &cfg, &platform, &cmds, &events) {
                Ok(Some((text, samples))) => deliver(text, samples, &cfg, &platform, &events),
                Ok(None) => break,
                Err(message) => {
                    platform.tone(Tone::Error);
                    let _ = events.send(Ev::Listening(false));
                    let _ = events.send(Ev::Error(message));
                }
            },
            Cmd::Stop | Cmd::Reload => {}
        }
    }
}

fn settings(cfg: &Arc<Mutex<Config>>) -> Config {
    cfg.lock().map(|c| c.clone()).unwrap_or_default()
}

fn model_for(language: &str) -> &str {
    crate::catalog::model_for_code(language).unwrap_or(language)
}

/// Record and transcribe one utterance. `Ok(None)` means the app is shutting down.
fn dictate(
    store: &Store,
    cfg: &Arc<Mutex<Config>>,
    platform: &Arc<dyn Platform>,
    cmds: &Receiver<Cmd>,
    events: &Sender<Ev>,
) -> Result<Option<(String, usize)>, String> {
    let config = settings(cfg);
    let model_id = model_for(&config.language).to_string();

    if !store.installed(&model_id) {
        let _ = events.send(Ev::Status(
            t("Downloading the %s model…").replace("%s", &model_id),
        ));
        let mut last_report = 0u64;
        store
            .install(&model_id, &mut |done, total| {
                if done.saturating_sub(last_report) >= 2_000_000 {
                    last_report = done;
                    let text = if total > 0 {
                        t("Downloading the %s model… %s of %s megabytes")
                            .replacen("%s", &model_id, 1)
                            .replacen("%s", &(done / 1_000_000).to_string(), 1)
                            .replacen("%s", &(total / 1_000_000).to_string(), 1)
                    } else {
                        t("Downloading the %s model… %s megabytes")
                            .replacen("%s", &model_id, 1)
                            .replacen("%s", &(done / 1_000_000).to_string(), 1)
                    };
                    let _ = events.send(Ev::Status(text));
                }
            })
            .map_err(|e| format!("the {model_id} model could not be installed: {e}"))?;
    }

    let _ = events.send(Ev::Status(
        t("Loading the %s model…").replace("%s", &model_id),
    ));

    // The language identifier, when following the spoken language is on. Anything wrong with
    // it only turns the feature off for this utterance; dictation carries on as it was.
    let lid = if config.auto_language {
        let loaded = store.lid_path().and_then(|path| {
            std::fs::read(&path).map_err(|e| format!("the language identifier could not be read: {e}"))
        });
        match loaded {
            Ok(bytes) => match tinyasr::lid::Model::from_bytes(&bytes) {
                Ok(mut model) => {
                    // The VAD is what says how much of a sentence is actually speech; the
                    // identifier needs at least two seconds of it to be worth asking.
                    match std::fs::read(store.dir().join(crate::models::VAD_FILE)) {
                        Ok(vad) => {
                            if let Err(e) = model.set_vad(&vad) {
                                config::log(&format!("language following has no VAD: {e}"));
                            }
                        }
                        Err(e) => config::log(&format!("language following has no VAD: {e}")),
                    }
                    Some(model)
                }
                Err(e) => {
                    config::log(&format!("language following is off: {e}"));
                    let _ = events.send(Ev::Status(format!("Language following is off: {e}")));
                    None
                }
            },
            Err(e) => {
                config::log(&format!("language following is off: {e}"));
                let _ = events.send(Ev::Status(format!("Language following is off: {e}")));
                None
            }
        }
    } else {
        None
    };

    let (audio_tx, audio_rx) = channel::<Vec<f32>>();
    let capture = platform
        .start_capture(audio_tx)
        .map_err(|e| format!("{e}"))?;

    if config.sounds {
        platform.tone(Tone::Start);
    }
    let _ = events.send(Ev::Listening(true));
    let _ = events.send(Ev::Status("Listening… press the hotkey again to stop.".to_string()));

    let mut words: Vec<Word> = Vec::new();
    let mut last_live = String::new();
    let mut last_live_at = std::time::Instant::now();
    let mut stopping = false;
    let mut current_model = model_id;
    let mut language = config.language.clone();
    let mut sentence: Vec<f32> = Vec::new();
    // What the microphone actually handed over, so a session that heard nothing can say
    // whether it was silent or never arrived at all. Those are different problems.
    let mut blocks = 0usize;
    let mut samples = 0usize;
    let mut peak = 0f32;

    // One session at a time: a session belongs to one model, and Arabic and English live in
    // different ones. A switch drops this session and starts the other model at a sentence
    // end, which is why it can never cut a sentence in half.
    'utterance: loop {
        let models = store.get(&current_model, config.paragraphs)?;
        let mut options = tinyasr::Options::default();
        options.beam = (config.beam.max(1)) as usize;
        options.start_lang = language.clone();
        let mut session = Session::new(&models, &[language.as_str()], options);

        loop {
            if stopping {
                break;
            }
            match cmds.recv_timeout(Duration::from_millis(20)) {
                Ok(Cmd::Stop) | Ok(Cmd::Toggle) => stopping = true,
                Ok(Cmd::Shutdown) => {
                    drop(capture);
                    return Ok(None);
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    drop(capture);
                    return Ok(None);
                }
            }
            while let Ok(block) = audio_rx.try_recv() {
                blocks += 1;
                samples += block.len();
                for sample in &block {
                    let level = sample.abs();
                    if level > peak {
                        peak = level;
                    }
                }
                if lid.is_some() {
                    sentence.extend_from_slice(&block);
                }
                let pushed = session.push(&block);
                let mut ended = false;
                for event in &pushed {
                    if let Event::Eou { p, .. } = event {
                        if *p >= 0.5 {
                            ended = true;
                        }
                    }
                }
                collect(&mut words, pushed);
                // The window shows the words as they arrive, but not on every chunk: a screen
                // reader cannot keep up with that, and neither can a reader.
                if last_live_at.elapsed() >= Duration::from_millis(150) {
                    let text = join_words(&words);
                    if text != last_live {
                        last_live = text.clone();
                        last_live_at = std::time::Instant::now();
                        let _ = events.send(Ev::Live(text));
                    }
                }
                if ended {
                    if let Some(identifier) = lid.as_ref() {
                        match heard_language(identifier, &sentence, &language) {
                            Some(next) if next.code != language && next.model != current_model => {
                                // The name is isolated so a right-to-left name cannot drag the
                                // rest of the sentence to the wrong side of the line.
                                let _ = events.send(Ev::Language(crate::catalog::isolate(&next.name)));
                                let _ = events.send(Ev::Status(format!(
                                    "Heard {}; switching to it.",
                                    crate::catalog::isolate(&next.name)
                                )));
                                config::log(&format!(
                                    "language switch: {} ({}) on {:.1} s of speech, {} samples heard",
                                    next.name,
                                    next.code,
                                    next.speech_seconds,
                                    sentence.len()
                                ));
                                sentence.clear();
                                current_model = next.model.to_string();
                                language = next.code;
                                continue 'utterance;
                            }
                            _ => sentence.clear(),
                        }
                    }
                }
            }
        }

        // Stopping: everything still in the queue belongs to this session.
        while let Ok(block) = audio_rx.try_recv() {
            blocks += 1;
            samples += block.len();
            for sample in &block {
                let level = sample.abs();
                if level > peak {
                    peak = level;
                }
            }
            collect(&mut words, session.push(&block));
        }
        let _ = events.send(Ev::Status("Finishing…".to_string()));
        collect(&mut words, session.finish());
        break 'utterance;
    }

    drop(capture);

    // One line per session, in the log the user can open on the phone: it says whether the
    // microphone delivered anything, how loud it was, and what came out. Without it a session
    // that heard nothing leaves no trace at all.
    config::log(&format!(
        "session: {blocks} blocks, {samples} samples ({:.1} s), peak {peak:.3}, {} words",
        samples as f32 / crate::audio::SAMPLE_RATE as f32,
        words.len()
    ));

    let final_text = join_words(&words);
    if final_text != last_live {
        let _ = events.send(Ev::Live(final_text));
    }
    if config.sounds {
        platform.tone(Tone::Stop);
    }
    let _ = events.send(Ev::Listening(false));
    Ok(Some((join_words(&words), samples)))
}

/// A language the identifier is sure enough about to change model for.
struct Heard {
    code: String,
    name: String,
    model: &'static str,
    /// Seconds of speech the VAD found in what it was asked about.
    speech_seconds: f32,
}

/// What the language identifier makes of `audio`, or nothing when it is not sure enough.
///
/// Two things keep it honest. It needs at least two seconds of speech, as the VAD counts it:
/// measured on real audio, one second is a coin toss (Arabic 40% right, English unsure), two
/// seconds is usable and three is solid. And the best language needs 0.50 of the probability
/// and a 0.25 lead over the language in use; every wrong prediction measured sat at 0.12-0.29,
/// far below that. Anything less keeps the current model.
fn heard_language(identifier: &tinyasr::lid::Model, audio: &[f32], current: &str) -> Option<Heard> {
    const TEN_SECONDS: usize = 16_000 * 10;
    let window = if audio.len() > TEN_SECONDS {
        &audio[audio.len() - TEN_SECONDS..]
    } else {
        audio
    };
    // Speech, not wall time: a long pause is not evidence of anything.
    let speech_seconds = match identifier.speech_ranges(window) {
        Some(ranges) => {
            ranges
                .iter()
                .map(|(from, to)| to.saturating_sub(*from))
                .sum::<usize>() as f32
                / 16_000.0
        }
        None => window.len() as f32 / 16_000.0,
    };
    if speech_seconds < 2.0 {
        return None;
    }
    // `Mode::Fast` is exact = 0: only the real audio, no padding to 30 s. Padding collapses
    // the accuracy and costs two seconds a call.
    let probabilities = identifier.predict(window, tinyasr::lid::Mode::Fast);
    let ranked = identifier.top(&probabilities, 3);
    let (best, best_p) = *ranked.first()?;
    if best_p < 0.50 {
        return None;
    }
    let current_p = identifier
        .languages()
        .iter()
        .position(|code| code == current)
        .map(|index| probabilities[index])
        .unwrap_or(0.0);
    if best_p - current_p < 0.25 {
        return None;
    }
    let model = crate::catalog::model_for_code(best)?;
    let name = crate::catalog::LANGUAGES
        .iter()
        .find(|language| language.code == best)
        .map(|language| language.name.to_string())
        .unwrap_or_else(|| best.to_string());
    Some(Heard {
        code: best.to_string(),
        name,
        model,
        speech_seconds,
    })
}

fn collect(words: &mut Vec<Word>, events: Vec<Event>) {
    for event in events {
        match event {
            Event::Commit(new_words) => words.extend(new_words),
            Event::Replace(new_words) => {
                words.clear();
                words.extend(new_words);
            }
            _ => {}
        }
    }
}

/// Words carry whether they join the previous one without a space (Chinese, Khmer).
/// Transcribe a whole decoded file, reporting progress as it goes. The recogniser's words
/// are handed to `on_words` in the order it produces them, so a caller can show progress
/// or stop early by returning false from it.
pub fn transcribe_file(
    models: &tinyasr::Models,
    audio: &[f32],
    language: &str,
    beam: usize,
    mut on_words: impl FnMut(&[tinyasr::Word]) -> bool,
) -> Result<Vec<tinyasr::Word>, String> {
    let mut words: Vec<tinyasr::Word> = Vec::new();
    for piece in tinyasr::Transcription::new(models, audio, &[language], beam.max(1)) {
        if !on_words(&piece) {
            return Err("stopped".to_string());
        }
        words.extend(piece);
    }
    Ok(words)
}

pub fn join_words(words: &[Word]) -> String {
    let mut out = String::new();
    for word in words {
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(text);
    }
    out
}

fn deliver(
    text: String,
    samples: usize,
    cfg: &Arc<Mutex<Config>>,
    platform: &Arc<dyn Platform>,
    events: &Sender<Ev>,
) {
    let config = settings(cfg);
    if text.trim().is_empty() {
        // Silence and a dead microphone look the same in the transcript and are nothing like
        // each other to fix, so they do not get the same sentence.
        let _ = events.send(Ev::Status(if samples == 0 {
            t("The microphone gave no audio. Check that no other app is using it, then start again.")
        } else if platform.has_hotkey() {
            t("Nothing was heard. Press the hotkey and speak.")
        } else {
            t("Nothing was heard. Tap Start listening and speak.")
        }));
        return;
    }

    let mut delivery = Delivery::Nothing;
    let focused_is_ours = platform.foreground_is_ours();

    if config.insert_into_focused && !focused_is_ours && platform.type_text(&text) {
        delivery = Delivery::Typed;
    } else if config.insert_into_focused && !focused_is_ours {
        config::log("typing into the focused window was refused; using the clipboard");
        platform.tone(Tone::Error);
    }

    if config.copy_also || delivery == Delivery::Nothing {
        if platform.copy_to_clipboard(&text) && delivery == Delivery::Nothing {
            delivery = Delivery::Clipboard;
        }
    }

    if delivery == Delivery::Nothing {
        platform.tone(Tone::Error);
        let _ = events.send(Ev::Error(
            t("The text could not be typed or copied. It is in the log."),
        ));
    }
    config::log(&format!("transcript ({} chars, {delivery:?})", text.chars().count()));
    let _ = events.send(Ev::Transcript { text, delivery });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word {
            text: text.to_string(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn words_are_joined_with_spaces() {
        let words = vec![word("Hello,", false), word("world", false), word(".", true)];
        assert_eq!(join_words(&words), "Hello, world.");
    }

    #[test]
    fn joined_words_take_no_space() {
        let words = vec![word("你好", false), word("世界", true)];
        assert_eq!(join_words(&words), "你好世界");
    }

    #[test]
    fn empty_words_are_skipped() {
        let words = vec![word("  ", false), word("hi", false)];
        assert_eq!(join_words(&words), "hi");
    }

    #[test]
    fn languages_map_to_models() {
        assert_eq!(model_for("ar"), "ar");
        assert_eq!(model_for("en"), "en-ru-uk");
        assert_eq!(model_for("zz"), "zz");
    }
}
