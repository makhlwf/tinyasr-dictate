//! tinyasr-dictate: press a hotkey, speak, and the words land in the window you were
//! typing in (or on the clipboard).
//!
//! The GUI is built on wxDragon, which puts native Win32 controls on screen, so NVDA
//! and Narrator read them the way they read any other Windows program. The recognizer
//! is tinyasr, which runs entirely on this machine: no audio leaves it.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod capture;
mod diag;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "gui")]
mod theme;
mod hotkey;
mod inject;
mod platform;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(feature = "gui")]
mod updater;

use tinyasr_dictate_core::config;

// The translations of this crate and of the engine crate, embedded in the binary. Nothing is
// read from disk and nothing is decompressed at runtime.
patois::embed_domain!();
#[cfg(feature = "gui")]
patois::embed_wx_translations!();

fn main() {
    diag::install();
    config::log("tinyasr-dictate starting");

    // Before any window exists, so the first thing on screen is already in his language. A saved
    // choice wins; with nothing saved, the system's own language is used when a catalog for it
    // exists, and English otherwise.
    patois::init_auto(env!("CARGO_PKG_NAME"));
    let saved = config::Config::load().language_ui;
    if !saved.is_empty() && !patois::LanguageManager::new(env!("CARGO_PKG_NAME")).set(&saved) {
        config::log(&format!("no catalog for the saved interface language {saved}"));
    }
    config::log(&format!("interface language: {}", patois::locale()));
    diag::note(&format!(
        "diagnostics go to {}",
        diag::directory().display()
    ));
    #[cfg(target_os = "linux")]
    config::log(x11::session_note());

    // GTK reads this before wxWidgets initialises, and it is the only way to force the dark
    // variant on a desktop whose own theme is light. set_appearance then asks wxWidgets.
    #[cfg(target_os = "linux")]
    std::env::set_var("GTK_THEME", "Adwaita:dark");

    let app = app::App::new();

    #[cfg(feature = "gui")]
    {
        gui::run(app);
        // Reaching here means the event loop ended, which is worth knowing about.
        diag::note("the window loop returned; the process is ending");
    }

    #[cfg(not(feature = "gui"))]
    {
        config::log("built without the GUI: serving the API only");
        if let Err(e) = app.apply_server() {
            config::log(&format!("server: {e}"));
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
}
