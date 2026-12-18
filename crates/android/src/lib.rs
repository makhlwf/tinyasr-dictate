//! The Android front-end.
//!
//! The engine itself is `tinyasr-dictate-core`, unchanged and unaware that it is on a phone.
//! This crate is the seam: it implements the engine's platform traits with a queue of things
//! the Kotlin side should do (insert this text, copy that, play a tone), and it exposes a
//! small JNI surface that speaks JSON in and JSON out. Keeping the boundary to strings means
//! the Kotlin code stays thin, and a mistake in it shows up as a JSON error rather than as a
//! crash inside the recogniser.
//!
//! Audio comes the other way: Kotlin records with AudioRecord and hands blocks in through
//! `nativePushAudio`, which is the same 16 kHz mono the desktop front-ends produce.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JFloatArray, JString};
use jni::{EnvUnowned, Env};
use serde_json::{json, Value};
use tinyasr_dictate_core::audio::{Resampler, BLOCK, SAMPLE_RATE};
use tinyasr_dictate_core::config::{self, Config};
use tinyasr_dictate_core::engine::{self, Cmd, Handle};
use tinyasr_dictate_core::models::Store;
use tinyasr_dictate_core::platform::{Capture, Platform, Tone};

/// One thing the phone should do, in the order the engine asked for it.
#[derive(Debug, Clone)]
enum Action {
    Insert(String),
    Clipboard(String),
    Tone(&'static str),
    /// A line for the app's own log, so a bug report carries the engine's view.
    Note(String),
}

struct Shared {
    config: Arc<Mutex<Config>>,
    store: Arc<Store>,
    engine: Arc<Handle>,
    actions: Mutex<VecDeque<Action>>,
    audio: Mutex<Option<Sender<Vec<f32>>>>,
    ours: AtomicBool,
    resampler: Mutex<Option<Resampler>>,
    rate: AtomicU32,
}

static STATE: OnceLock<Shared> = OnceLock::new();

/// The engine's view of the phone.
struct Phone;

impl Platform for Phone {
    fn tone(&self, tone: Tone) {
        let name = match tone {
            Tone::Start => "start",
            Tone::Stop => "stop",
            Tone::Error => "error",
        };
        push_action(Action::Tone(name));
    }

    fn foreground_is_ours(&self) -> bool {
        STATE
            .get()
            .map(|state| state.ours.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    fn type_text(&self, text: &str) -> bool {
        push_action(Action::Insert(text.to_string()));
        true
    }

    fn copy_to_clipboard(&self, text: &str) -> bool {
        push_action(Action::Clipboard(text.to_string()));
        true
    }

    fn has_hotkey(&self) -> bool {
        false
    }

    fn start_capture(&self, sink: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, String> {
        let state = STATE
            .get()
            .ok_or_else(|| "the engine is not started".to_string())?;
        *state
            .audio
            .lock()
            .map_err(|_| "the microphone is stuck".to_string())? = Some(sink);
        Ok(Box::new(OpenMicrophone))
    }
}

/// Dropping this tells the engine the microphone is closed, so no more audio is taken.
struct OpenMicrophone;

impl Capture for OpenMicrophone {}

impl Drop for OpenMicrophone {
    fn drop(&mut self) {
        if let Some(state) = STATE.get() {
            if let Ok(mut slot) = state.audio.lock() {
                *slot = None;
            }
        }
    }
}

fn push_action(action: Action) {
    if let Some(state) = STATE.get() {
        if let Ok(mut queue) = state.actions.lock() {
            // A runaway queue would be a bug in itself; the cap keeps memory honest.
            if queue.len() < 256 {
                queue.push_back(action);
            }
        }
    }
}

fn actions_since_last_call() -> Vec<Value> {
    let Some(state) = STATE.get() else {
        return Vec::new();
    };
    let Ok(mut queue) = state.actions.lock() else {
        return Vec::new();
    };
    queue
        .drain(..)
        .map(|action| match action {
            Action::Insert(text) => json!({ "do": "insert", "text": text }),
            Action::Clipboard(text) => json!({ "do": "clipboard", "text": text }),
            Action::Tone(tone) => json!({ "do": "tone", "tone": tone }),
            Action::Note(line) => json!({ "do": "note", "text": line }),
        })
        .collect()
}

fn events_since_last_call() -> Vec<Value> {
    let Some(state) = STATE.get() else {
        return Vec::new();
    };
    state
        .engine
        .poll()
        .into_iter()
        .map(|event| match event {
            engine::Ev::Listening(on) => json!({ "event": "listening", "on": on }),
            engine::Ev::Live(text) => json!({ "event": "live", "text": text }),
            engine::Ev::Language(name) => json!({ "event": "language", "name": name }),
            engine::Ev::Status(text) => json!({ "event": "status", "text": text }),
            engine::Ev::Error(text) => json!({ "event": "error", "text": text }),
            engine::Ev::Transcript { text, delivery } => {
                json!({ "event": "transcript", "text": text, "delivery": format!("{delivery:?}") })
            }
        })
        .collect()
}

fn error(message: impl Into<String>) -> Value {
    json!({ "ok": false, "error": message.into() })
}

/// Hand a JSON reply back to Kotlin. Everything that can fail has already happened in plain
/// Rust; the only thing left here is making the Java string.
fn respond<'caller>(mut unowned: EnvUnowned<'caller>, value: Value) -> JString<'caller> {
    let text = value.to_string();
    let outcome = unowned.with_env(|env| -> Result<JString, jni::errors::Error> {
        JString::from_str(env, text.as_str())
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

/// Make sure the `jni` crate knows the JavaVM before any argument is read.
///
/// `JString` is formatted through the crate's JavaVM singleton, and that singleton is only
/// registered by the first `with_env` call. Formatting a string before that prints the literal
/// text "<JNI Not Initialized>" instead of the string, and that is not a harmless typo: it is
/// what the app's data directory used to become. The engine then tried to create its models
/// folder at "<JNI Not Initialized>/models", Android said "Read-only file system (os error 30)",
/// and every model download failed. A single empty `with_env` at the top of each entry point that
/// reads a string is the fix; it costs nothing and registers the VM.
fn attach(unowned: &mut EnvUnowned<'_>) {
    let _ = unowned.with_env(|_env| -> Result<(), jni::errors::Error> { Ok(()) });
}

/// Start the engine: where its files live, and which language to listen in.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeStart<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    data_dir: JString<'caller>,
    language: JString<'caller>,
) -> JString<'caller> {
    attach(&mut unowned);
    let dir = data_dir.to_string();
    let language = language.to_string();
    let reply = if dir.is_empty() {
        error("the app gave no data directory")
    } else if STATE.get().is_some() {
        json!({ "ok": true, "already": true })
    } else {
        config::set_data_dir(std::path::PathBuf::from(&dir));
        let mut settings = Config::load();
        if !language.is_empty() {
            settings.language = language;
        }
        let config = Arc::new(Mutex::new(settings));
        let store = Arc::new(Store::new(config::models_dir()));
        let engine = Arc::new(Handle::spawn(
            store.clone(),
            config.clone(),
            Arc::new(Phone),
        ));
        let language = config
            .lock()
            .map(|cfg| cfg.language.clone())
            .unwrap_or_default();
        let shared = Shared {
            config,
            store,
            engine,
            actions: Mutex::new(VecDeque::new()),
            audio: Mutex::new(None),
            ours: AtomicBool::new(false),
            resampler: Mutex::new(None),
            rate: AtomicU32::new(0),
        };
        match STATE.set(shared) {
            Ok(()) => json!({
                "ok": true,
                "dataDir": dir,
                "language": language,
                "sampleRate": SAMPLE_RATE,
            }),
            Err(_) => error("the engine was started twice"),
        }
    };
    respond(unowned, reply)
}

/// The settings, as the JSON the Kotlin side stores and shows.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeSettings<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => match state.config.lock() {
            Ok(config) => match serde_json::to_value(&*config) {
                Ok(value) => json!({ "ok": true, "settings": value }),
                Err(e) => error(format!("the settings could not be read: {e}")),
            },
            Err(_) => error("the settings are stuck"),
        },
    };
    respond(unowned, reply)
}

/// Change settings: only the fields present in the JSON are changed.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeSetSettings<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    json_settings: JString<'caller>,
) -> JString<'caller> {
    attach(&mut unowned);
    let text = json_settings.to_string();
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => match serde_json::from_str::<Value>(&text) {
            Err(e) => error(format!("that is not settings JSON: {e}")),
            Ok(patch) => match state.config.lock() {
                Err(_) => error("the settings are stuck"),
                Ok(mut config) => match config.apply_json(&patch) {
                    Err(e) => error(e),
                    Ok(()) => {
                        config.save();
                        let saved = serde_json::to_value(&*config).unwrap_or(Value::Null);
                        json!({ "ok": true, "settings": saved })
                    }
                },
            },
        },
    };
    respond(unowned, reply)
}

/// The model catalogue, with what is installed, for the model screen.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeModels<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => {
            let models: Vec<Value> = tinyasr_dictate_core::catalog::MODELS
                .iter()
                .map(|model| {
                    let languages: Vec<&str> = tinyasr_dictate_core::catalog::LANGUAGES
                        .iter()
                        .filter(|language| language.model == model.id)
                        .map(|language| language.code)
                        .collect();
                    json!({
                        "id": model.id,
                        "name": tinyasr_dictate_core::catalog::display_name(model.id),
                        "english": tinyasr_dictate_core::catalog::english_name(model.id),
                        "primary": tinyasr_dictate_core::catalog::primary_name(model.id),
                        "languages": languages,
                        "installed": state.store.installed(model.id),
                        "sizeMib": model.size_mib,
                    })
                })
                .collect();
            json!({ "ok": true, "models": models })
        }
    };
    respond(unowned, reply)
}

/// Download and install one model. Blocking: call it from a background thread.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeDownloadModel<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    model_id: JString<'caller>,
) -> JString<'caller> {
    attach(&mut unowned);
    let id = model_id.to_string();
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(_) if id.is_empty() => error("no model was named"),
        Some(state) => match state.store.install(&id, &mut |done, total| {
            push_action(Action::Note(format!("download {id} {done}/{total}")));
        }) {
            Ok(()) => json!({ "ok": true, "model": id }),
            Err(e) => error(e),
        },
    };
    respond(unowned, reply)
}

/// Start or stop listening, the same way the hotkey does on a desktop.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeToggle<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => {
            state.engine.send(Cmd::Toggle);
            json!({ "ok": true })
        }
    };
    respond(unowned, reply)
}

#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeStop<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => {
            state.engine.send(Cmd::Stop);
            json!({ "ok": true })
        }
    };
    respond(unowned, reply)
}

/// Tell the engine whether its own window is the one in front, so it does not type into itself.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeSetForegroundOurs<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    ours: u8,
) -> JString<'caller> {
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => {
            state.ours.store(ours != 0, Ordering::Relaxed);
            json!({ "ok": true })
        }
    };
    respond(unowned, reply)
}

/// Audio from the phone's microphone: mono floats at `rate`, resampled here to 16 kHz.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativePushAudio<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    samples: JFloatArray<'caller>,
    rate: i32,
) -> JString<'caller> {
    let reply = {
        let outcome = unowned.with_env(|env: &mut Env| -> Result<Value, jni::errors::Error> {
            let Some(state) = STATE.get() else {
                return Ok(error("the engine is not started"));
            };
            let length = samples.len(env)?;
            let mut buffer = vec![0f32; length];
            if length > 0 {
                samples.get_region(env, 0, &mut buffer)?;
            }
            let rate = rate.max(1) as u32;
            let Ok(slot) = state.audio.lock() else {
                return Ok(error("the microphone is stuck"));
            };
            let Some(sink) = slot.as_ref() else {
                // Not listening: the block is dropped rather than queued, which keeps the
                // latency between speaking and hearing it honest.
                return Ok(json!({ "ok": true, "blocks": 0 }));
            };
            let Ok(mut resampler) = state.resampler.lock() else {
                return Ok(error("the resampler is stuck"));
            };
            if state.rate.load(Ordering::Relaxed) != rate || resampler.is_none() {
                *resampler = Some(Resampler::new(rate, SAMPLE_RATE));
                state.rate.store(rate, Ordering::Relaxed);
            }
            let Some(resampler) = resampler.as_mut() else {
                return Ok(error("the resampler could not be made"));
            };
            let mut converted: Vec<f32> = Vec::with_capacity(
                buffer.len() * SAMPLE_RATE as usize / rate as usize + 2,
            );
            resampler.push(&buffer, &mut converted);
            let mut sent = 0usize;
            let mut pending = converted;
            while pending.len() >= BLOCK {
                let block: Vec<f32> = pending.drain(..BLOCK).collect();
                if sink.send(block).is_err() {
                    break;
                }
                sent += 1;
            }
            Ok(json!({ "ok": true, "blocks": sent }))
        });
        outcome.resolve::<ThrowRuntimeExAndDefault>()
    };
    respond(unowned, reply)
}

/// Everything the engine has to say, and everything it wants the phone to do, since last call.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativePoll<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    let reply = if STATE.get().is_none() {
        error("the engine is not started")
    } else {
        json!({
            "ok": true,
            "events": events_since_last_call(),
            "actions": actions_since_last_call(),
        })
    };
    respond(unowned, reply)
}

/// Transcribe a file and write the text beside it. Blocking: call it from a background thread.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeTranscribeFile<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    path: JString<'caller>,
    out_path: JString<'caller>,
) -> JString<'caller> {
    attach(&mut unowned);
    let source = std::path::PathBuf::from(path.to_string());
    let target = std::path::PathBuf::from(out_path.to_string());
    let reply = match STATE.get() {
        None => error("the engine is not started"),
        Some(state) => {
            let cancel = AtomicBool::new(false);
            match tinyasr_dictate_core::audiofile::decode_to_16k(
                &source,
                &mut |done, total| push_action(Action::Note(format!("decode {done}/{total}"))),
                &cancel,
            ) {
                Err(e) => error(e),
                Ok(audio) => {
                    let settings = state.config.lock().map(|cfg| {
                        (
                            cfg.language.clone(),
                            cfg.beam.max(1) as usize,
                            cfg.paragraphs,
                        )
                    });
                    match settings {
                        Err(_) => error("the settings are stuck"),
                        Ok((language, beam, paragraphs)) => {
                            let model_id = tinyasr_dictate_core::catalog::model_for_code(&language)
                                .unwrap_or(language.as_str())
                                .to_string();
                            if !state.store.installed(&model_id) {
                                error(format!("the {model_id} model is not installed"))
                            } else {
                                match state.store.get(&model_id, paragraphs) {
                                    Err(e) => error(e),
                                    Ok(models) => {
                                        match engine::transcribe_file(
                                            &models,
                                            &audio,
                                            &language,
                                            beam,
                                            |_piece| true,
                                        ) {
                                            Err(e) => error(e),
                                            Ok(words) => {
                                                let text = engine::join_words(&words);
                                                if text.trim().is_empty() {
                                                    error("nothing was heard in it")
                                                } else if let Err(e) =
                                                    std::fs::write(&target, format!("{text}\n"))
                                                {
                                                    error(format!(
                                                        "the text could not be written: {e}"
                                                    ))
                                                } else {
                                                    json!({
                                                        "ok": true,
                                                        "text": text,
                                                        "path": target.display().to_string(),
                                                    })
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    respond(unowned, reply)
}

/// The last lines of the engine's log, for the screen that shows what happened.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeLog<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    max_lines: i32,
) -> JString<'caller> {
    let wanted = max_lines.clamp(1, 500) as usize;
    respond(unowned, json!({ "ok": true, "lines": config::log_tail(wanted) }))
}

/// One line in the engine's log, written by the phone's own side.
///
/// The microphone, the clipboard and the accessibility service live in Kotlin, and a failure
/// there used to leave no trace anywhere the user could reach. This puts it in the same log the
/// app can show on the screen.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeNote<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    text: JString<'caller>,
) -> JString<'caller> {
    let message = text.to_string();
    config::log(&message);
    respond(unowned, json!({ "ok": true }))
}

/// The version the app shows, so a bug report says which build it came from.
#[no_mangle]
pub extern "system" fn Java_app_tinyasr_dictate_Native_nativeVersion<'caller>(
    unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> JString<'caller> {
    respond(
        unowned,
        json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }),
    )
}
