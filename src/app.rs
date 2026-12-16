//! Wiring.
//!
//! One place owns the settings, the model store, the dictation engine, the API server
//! and the global hotkey. The window only talks to this, so the pieces can be started,
//! stopped and swapped without the GUI knowing how any of them work.

use tinyasr_dictate_core::config::{self, Config};
use tinyasr_dictate_core::engine::{self, Cmd};
use crate::hotkey::{self, Hotkey};
use tinyasr_dictate_core::models::Store;
use tinyasr_dictate_core::server;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};


/// One run of work the window shows progress for: model downloads, or a file being
/// transcribed.
#[derive(Debug, Clone)]
pub struct Job {
    /// What is happening now, for example "llama-3-8b, 2 of 3".
    pub label: String,
    pub done: u64,
    pub total: u64,
    pub finished: bool,
    /// Lines for the progress window's text box, oldest first.
    pub lines: Vec<String>,
    pub cancel: Arc<AtomicBool>,
    /// What the work produced, if anything worth telling him, such as the text file's path.
    pub outcome: Option<String>,
}

#[derive(Clone)]
pub struct App {
    pub cfg: Arc<Mutex<Config>>,
    pub store: Arc<Store>,
    pub engine: Arc<engine::Handle>,
    pub server: Arc<Mutex<Option<server::Handle>>>,
    pub download: Arc<Mutex<Option<Job>>>,
    pub transcribe: Arc<Mutex<Option<Job>>>,
    pub hotkey: Arc<Mutex<Option<hotkey::Thread>>>,
    /// The chord and mode the registration in `hotkey` is serving, so a change that does not
    /// touch the chord never has to re-register it.
    pub hotkey_state: Arc<Mutex<Option<(Hotkey, bool)>>>,
}

impl App {
    pub fn new() -> App {
        let cfg = Config::load();
        let store = Arc::new(Store::new(config::models_dir()));
        let cfg = Arc::new(Mutex::new(cfg));
        let engine = Arc::new(engine::Handle::spawn(
            store.clone(),
            cfg.clone(),
            crate::platform::desktop(),
        ));
        App {
            cfg,
            store,
            engine,
            server: Arc::new(Mutex::new(None)),
            download: Arc::new(Mutex::new(None)),
            transcribe: Arc::new(Mutex::new(None)),
            hotkey: Arc::new(Mutex::new(None)),
            hotkey_state: Arc::new(Mutex::new(None)),
        }
    }

    pub fn settings(&self) -> Config {
        self.cfg.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn update<F: FnOnce(&mut Config)>(&self, change: F) -> Config {
        let mut guard = match self.cfg.lock() {
            Ok(guard) => guard,
            Err(_) => return Config::default(),
        };
        change(&mut guard);
        let settings = guard.clone();
        drop(guard);
        settings.save();
        settings
    }

    /// Register the global hotkey, replacing any previous one.
    pub fn apply_hotkey(&self, text: &str, hold: bool) -> Result<Hotkey, String> {
        let parsed = hotkey::parse(text)?;
        let mode = if hold {
            hotkey::Mode::Hold
        } else {
            hotkey::Mode::Toggle
        };
        let mut state = self
            .hotkey_state
            .lock()
            .map_err(|_| "the hotkey state is poisoned".to_string())?;
        if *state == Some((parsed, hold)) {
            // Nothing about the key changed, so leave the working registration alone. This is
            // what made switching between press-once and hold-to-talk look like a clash.
            return Ok(parsed);
        }
        let mut slot = self
            .hotkey
            .lock()
            .map_err(|_| "the hotkey slot is poisoned".to_string())?;
        // Let go of the old registration before asking for the new one: Windows refuses a chord
        // this process already holds, and the refusal would be reported as another program's.
        if let Some(mut old) = slot.take() {
            old.stop();
        }
        *state = None;
        let press = self.engine.sender();
        let release = self.engine.sender();
        let thread = hotkey::Thread::start(
            parsed,
            mode,
            move || {
                let _ = press.send(if mode == hotkey::Mode::Hold {
                    Cmd::Start
                } else {
                    Cmd::Toggle
                });
            },
            move || {
                let _ = release.send(Cmd::Stop);
            },
        )?;
        *slot = Some(thread);
        *state = Some((parsed, hold));
        config::log(&format!(
            "hotkey registered: {} ({})",
            parsed.describe(),
            if hold { "hold to talk" } else { "press to toggle" }
        ));
        Ok(parsed)
    }

    /// Start or stop the API server to match the settings.
    pub fn apply_server(&self) -> Result<Option<String>, String> {
        let settings = self.settings();
        let mut slot = self
            .server
            .lock()
            .map_err(|_| "the server slot is poisoned".to_string())?;
        if let Some(mut running) = slot.take() {
            running.stop();
        }
        if !settings.server_enabled {
            return Ok(None);
        }
        let handle = server::Handle::start(self.store.clone(), self.cfg.clone())?;
        let url = handle.base_url();
        *slot = Some(handle);
        config::log(&format!("api listening on {url}"));
        Ok(Some(url))
    }

    /// Download these models one after another, reporting through [`download_state`](Self::download_state).
    pub fn download_models(&self, models: Vec<String>) {
        let mut models = models;
        models.retain(|m| !m.trim().is_empty());
        models.dedup();
        if models.is_empty() {
            return;
        }
        let store = self.store.clone();
        let slot = self.download.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(Job {
                label: "Starting".to_string(),
                done: 0,
                total: 0,
                finished: false,
                lines: Vec::new(),
                cancel: cancel.clone(),
                outcome: None,
            });
        }
        std::thread::spawn(move || {
            let count = models.len();
            for (index, model) in models.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    if let Ok(mut guard) = slot.lock() {
                        if let Some(state) = guard.as_mut() {
                            state.lines.push("Stopped at your request.".to_string());
                        }
                    }
                    break;
                }
                if let Ok(mut guard) = slot.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.label = format!("{model}, {} of {count}", index + 1);
                        state.done = 0;
                        state.total = 0;
                        state.lines.push(format!("Getting {model}, {} of {count}", index + 1));
                    }
                }
                let result = store.install(model, &mut |done, total| {
                    if let Ok(mut guard) = slot.lock() {
                        if let Some(state) = guard.as_mut() {
                            state.done = done;
                            state.total = total;
                        }
                    }
                });
                if let Ok(mut guard) = slot.lock() {
                    if let Some(state) = guard.as_mut() {
                        match result {
                            Ok(()) => state.lines.push(format!("Finished {model}")),
                            Err(e) => state.lines.push(format!("Failed {model}: {e}")),
                        }
                    }
                }
            }
            if let Ok(mut guard) = slot.lock() {
                if let Some(state) = guard.as_mut() {
                    state.finished = true;
                }
            }
        });
    }

    pub fn download_state(&self) -> Option<Job> {
        self.download.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn transcribe_state(&self) -> Option<Job> {
        self.transcribe.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn cancel_download(&self) {
        if let Some(state) = self.download.lock().ok().and_then(|guard| guard.clone()) {
            state.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn clear_download(&self) {
        if let Ok(mut guard) = self.download.lock() {
            *guard = None;
        }
    }

    pub fn cancel_transcribe(&self) {
        if let Some(state) = self.transcribe.lock().ok().and_then(|guard| guard.clone()) {
            state.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn clear_transcribe(&self) {
        if let Ok(mut guard) = self.transcribe.lock() {
            *guard = None;
        }
    }

    /// Transcribe a recording from disk, on a worker thread, reporting through
    /// [`transcribe_state`](Self::transcribe_state). The text goes into a `.txt` beside the audio.
    pub fn transcribe_file(&self, path: String) {
        let cfg = self.cfg.clone();
        let store = self.store.clone();
        let slot = self.transcribe.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(Job {
                label: "Opening the file".to_string(),
                done: 0,
                total: 0,
                finished: false,
                lines: vec![format!("Reading {path}")],
                cancel: cancel.clone(),
                outcome: None,
            });
        }

        let note = {
            let slot = slot.clone();
            move |line: String| {
                if let Ok(mut guard) = slot.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.lines.push(line);
                    }
                }
            }
        };
        let set_progress = {
            let slot = slot.clone();
            move |label: &str, done: u64, total: u64| {
                if let Ok(mut guard) = slot.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.label = label.to_string();
                        state.done = done;
                        state.total = total;
                    }
                }
            }
        };
        let finish = {
            let slot = slot.clone();
            move |outcome: Option<String>, error: Option<String>| {
                if let Ok(mut guard) = slot.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.finished = true;
                        state.outcome = outcome;
                        if let Some(error) = error {
                            state.lines.push(format!("Failed: {error}"));
                        }
                    }
                }
            }
        };

        std::thread::spawn(move || {
            let config = cfg.lock().map(|c| c.clone()).unwrap_or_default();
            let source = std::path::PathBuf::from(&path);

            let mut last_report = 0u64;
            let mut progress = |done: u64, total: u64| {
                if done.saturating_sub(last_report) >= 8_000 {
                    last_report = done;
                    set_progress("Reading the file", done, total);
                }
            };
            let audio = match tinyasr_dictate_core::audiofile::decode_to_16k(&source, &mut progress, &cancel) {
                Ok(audio) => audio,
                Err(e) if e == "cancelled" => {
                    note("Stopped at your request.".to_string());
                    finish(None, None);
                    return;
                }
                Err(e) => {
                    finish(None, Some(e));
                    return;
                }
            };
            let seconds = audio.len() as f64 / 16_000.0;
            note(format!("Read {seconds:.0} seconds of sound"));

            let model_id = tinyasr_dictate_core::catalog::model_for_code(&config.language)
                .unwrap_or(config.language.as_str())
                .to_string();
            if !store.installed(&model_id) {
                set_progress("Downloading the model", 0, 0);
                note(format!("Downloading the {model_id} model"));
                if let Err(e) = store.install(&model_id, &mut |done, total| {
                    set_progress("Downloading the model", done, total);
                }) {
                    finish(None, Some(format!("the {model_id} model could not be got: {e}")));
                    return;
                }
            }

            set_progress("Loading the model", 0, 0);
            note(format!("Loading the {model_id} model"));
            let models = match store.get(&model_id, config.paragraphs) {
                Ok(models) => models,
                Err(e) => {
                    finish(None, Some(e));
                    return;
                }
            };

            set_progress("Transcribing", 0, audio.len() as u64);
            note("Transcribing".to_string());
            let language = config.language.clone();
            let beam = config.beam.max(1) as usize;
            let mut last_end = 0.0f32;
            let mut stopped = false;
            let words = match tinyasr_dictate_core::engine::transcribe_file(
                &models,
                &audio,
                &language,
                beam,
                |piece| {
                    if cancel.load(Ordering::Relaxed) {
                        stopped = true;
                        return false;
                    }
                    if let Some(last) = piece.last() {
                        last_end = last.end;
                    }
                    set_progress("Transcribing", (last_end * 16_000.0) as u64, audio.len() as u64);
                    true
                },
            ) {
                Ok(words) => words,
                Err(_) if stopped => {
                    note("Stopped at your request.".to_string());
                    finish(None, None);
                    return;
                }
                Err(e) => {
                    finish(None, Some(format!("the file could not be transcribed: {e}")));
                    return;
                }
            };

            let text = tinyasr_dictate_core::engine::join_words(&words);
            if text.trim().is_empty() {
                finish(None, Some("nothing was heard in it".to_string()));
                return;
            }
            let target = text_beside(&source);
            match std::fs::write(&target, format!("{text}\n")) {
                Ok(()) => {
                    note(format!("Wrote {}", target.display()));
                    finish(Some(target.display().to_string()), None);
                }
                Err(e) => finish(None, Some(format!("the text could not be written: {e}"))),
            }
        });
    }

    pub fn server_url(&self) -> Option<String> {
        self.server
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|handle| handle.base_url()))
    }

    pub fn shutdown(&self) {
        self.engine.send(Cmd::Shutdown);
        if let Ok(mut slot) = self.server.lock() {
            if let Some(mut running) = slot.take() {
                running.stop();
            }
        }
        if let Ok(mut slot) = self.hotkey.lock() {
            if let Some(mut thread) = slot.take() {
                thread.stop();
            }
        }
    }
}

/// The `.txt` to write beside `audio`, adding a number if that name is taken.
fn text_beside(audio: &std::path::Path) -> std::path::PathBuf {
    let mut candidate = audio.with_extension("txt");
    let mut number = 2;
    while candidate.exists() {
        let stem = audio
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "transcript".to_string());
        candidate = audio.with_file_name(format!("{stem}-{number}.txt"));
        number += 1;
        if number > 1000 {
            break;
        }
    }
    candidate
}
