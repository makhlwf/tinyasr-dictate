//! The dictation engine.
//!
//! One thread owns the loaded model, the microphone and the tinyasr session. The GUI
//! sends it commands and reads its events, so a model load (seconds) or a decode never
//! freezes the window, and audio capture never waits on the recognizer.

use crate::config::{self, Config};
use crate::inject::{self, Tone};
use crate::models::Store;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tinyasr::{Event, Session, Word};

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
    Error(String),
}

pub struct Handle {
    tx: Sender<Cmd>,
    rx: Mutex<Receiver<Ev>>,
}

impl Handle {
    pub fn spawn(store: Arc<Store>, cfg: Arc<Mutex<Config>>) -> Handle {
        let (cmd_tx, cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        std::thread::Builder::new()
            .name("dictation".to_string())
            .spawn(move || run(store, cfg, cmd_rx, ev_tx))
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

fn run(store: Arc<Store>, cfg: Arc<Mutex<Config>>, cmds: Receiver<Cmd>, events: Sender<Ev>) {
    loop {
        let command = match cmds.recv() {
            Ok(command) => command,
            Err(_) => break,
        };
        match command {
            Cmd::Shutdown => break,
            Cmd::Start | Cmd::Toggle => match dictate(&store, &cfg, &cmds, &events) {
                Ok(Some(text)) => deliver(text, &cfg, &events),
                Ok(None) => break,
                Err(message) => {
                    inject::tone(Tone::Error);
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
    cmds: &Receiver<Cmd>,
    events: &Sender<Ev>,
) -> Result<Option<String>, String> {
    let config = settings(cfg);
    let model_id = model_for(&config.language).to_string();

    if !store.installed(&model_id) {
        let _ = events.send(Ev::Status(format!("Downloading the {model_id} model…")));
        let mut last_report = 0u64;
        store
            .install(&model_id, &mut |done, total| {
                if done.saturating_sub(last_report) >= 2_000_000 {
                    last_report = done;
                    let text = if total > 0 {
                        format!(
                            "Downloading the {model_id} model… {} of {} MB",
                            done / 1_000_000,
                            total / 1_000_000
                        )
                    } else {
                        format!("Downloading the {model_id} model… {} MB", done / 1_000_000)
                    };
                    let _ = events.send(Ev::Status(text));
                }
            })
            .map_err(|e| format!("the {model_id} model could not be installed: {e}"))?;
    }

    let _ = events.send(Ev::Status(format!("Loading the {model_id} model…")));
    let models = store.get(&model_id, config.paragraphs)?;

    let mut options = tinyasr::Options::default();
    options.beam = (config.beam.max(1)) as usize;
    options.start_lang = config.language.clone();
    let language = config.language.as_str();
    let mut session = Session::new(&models, &[language], options);

    let (audio_tx, audio_rx) = channel::<Vec<f32>>();
    let capture = crate::audio::start(audio_tx).map_err(|e| format!("{e}"))?;

    if config.sounds {
        inject::tone(Tone::Start);
    }
    let _ = events.send(Ev::Listening(true));
    let _ = events.send(Ev::Status("Listening… press the hotkey again to stop.".to_string()));

    let mut words: Vec<Word> = Vec::new();
    let mut last_live = String::new();
    let mut last_live_at = std::time::Instant::now();
    let mut stopping = false;
    while !stopping {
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
            collect(&mut words, session.push(&block));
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
        }
    }

    drop(capture);
    while let Ok(block) = audio_rx.try_recv() {
        collect(&mut words, session.push(&block));
    }
    let _ = events.send(Ev::Status("Finishing…".to_string()));
    collect(&mut words, session.finish());
    let final_text = join_words(&words);
    if final_text != last_live {
        let _ = events.send(Ev::Live(final_text));
    }
    if config.sounds {
        inject::tone(Tone::Stop);
    }
    let _ = events.send(Ev::Listening(false));
    Ok(Some(join_words(&words)))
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

fn deliver(text: String, cfg: &Arc<Mutex<Config>>, events: &Sender<Ev>) {
    let config = settings(cfg);
    if text.trim().is_empty() {
        let _ = events.send(Ev::Status(
            "Nothing was heard. Press the hotkey and speak.".to_string(),
        ));
        return;
    }

    let mut delivery = Delivery::Nothing;
    let focused_is_ours = inject::foreground_is_ours();

    if config.insert_into_focused && !focused_is_ours && inject::type_text(&text) {
        delivery = Delivery::Typed;
    } else if config.insert_into_focused && !focused_is_ours {
        config::log("typing into the focused window was refused; using the clipboard");
        inject::tone(Tone::Error);
    }

    if config.copy_also || delivery == Delivery::Nothing {
        if inject::copy_to_clipboard(&text) && delivery == Delivery::Nothing {
            delivery = Delivery::Clipboard;
        }
    }

    if delivery == Delivery::Nothing {
        inject::tone(Tone::Error);
        let _ = events.send(Ev::Error(
            "The text could not be typed or copied. It is in the log.".to_string(),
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
