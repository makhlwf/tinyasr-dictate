//! Wiring.
//!
//! One place owns the settings, the model store, the dictation engine, the API server
//! and the global hotkey. The window only talks to this, so the pieces can be started,
//! stopped and swapped without the GUI knowing how any of them work.

use crate::config::{self, Config};
use crate::engine::{self, Cmd};
use crate::hotkey::{self, Hotkey};
use crate::models::Store;
use crate::server;
use std::sync::{Arc, Mutex};


#[derive(Clone)]
pub struct App {
    pub cfg: Arc<Mutex<Config>>,
    pub store: Arc<Store>,
    pub engine: Arc<engine::Handle>,
    pub server: Arc<Mutex<Option<server::Handle>>>,
    pub hotkey: Arc<Mutex<Option<hotkey::Thread>>>,
}

impl App {
    pub fn new() -> App {
        let cfg = Config::load();
        let store = Arc::new(Store::new(config::models_dir()));
        let cfg = Arc::new(Mutex::new(cfg));
        let engine = Arc::new(engine::Handle::spawn(store.clone(), cfg.clone()));
        App {
            cfg,
            store,
            engine,
            server: Arc::new(Mutex::new(None)),
            hotkey: Arc::new(Mutex::new(None)),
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
        let mut slot = self
            .hotkey
            .lock()
            .map_err(|_| "the hotkey slot is poisoned".to_string())?;
        if let Some(mut old) = slot.take() {
            old.stop();
        }
        *slot = Some(thread);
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
