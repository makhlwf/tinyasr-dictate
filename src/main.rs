//! tinyasr-dictate: press a hotkey, speak, and the words land in the window you were
//! typing in (or on the clipboard).
//!
//! The GUI is built on wxDragon, which puts native Win32 controls on screen, so NVDA
//! and Narrator read them the way they read any other Windows program. The recognizer
//! is tinyasr, which runs entirely on this machine: no audio leaves it.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
mod audiofile;
mod catalog;
mod config;
mod engine;
#[cfg(feature = "gui")]
mod gui;
mod hotkey;
mod http;
mod inject;
mod models;
mod server;
mod wav;

fn main() {
    config::log("tinyasr-dictate starting");
    let app = app::App::new();

    #[cfg(feature = "gui")]
    gui::run(app);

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
