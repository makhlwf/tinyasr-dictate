//! A console build with no window at all.
//!
//! Same engine, same global hotkey, same typing and clipboard delivery, same optional
//! server: only the wxDragon window is missing, so the whole thing builds from pure
//! Rust crates and starts instantly. It is meant for trying the app out, and for
//! machines where a window is in the way.
//!
//! Commands: start, stop, toggle, lang <code>, server on, server off, port <n>,
//! models, status, help, quit. The hotkey works while another program has focus, and
//! the text is typed there.

use crate::app::App;
use crate::catalog;
use crate::config;
use crate::engine::{Cmd, Delivery, Ev};
use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

pub fn run(app: App) {
    println!("tinyasr-dictate, console build");
    println!("Type help for the commands. The hotkey works while another window has focus.");
    let settings = app.settings();
    println!(
        "Hotkey {}, language {}.",
        settings.hotkey, settings.language
    );
    match app.apply_hotkey(&settings.hotkey) {
        Ok(hk) => println!("Hotkey {} is registered.", hk.describe()),
        Err(e) => println!("Hotkey not registered: {e}"),
    }
    if settings.server_enabled {
        match app.apply_server() {
            Ok(Some(url)) => println!("Server running at {url}"),
            Ok(None) => {}
            Err(e) => println!("Server not started: {e}"),
        }
    }
    print_models(&app);

    let (line_tx, line_rx) = channel::<String>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(text) => {
                    if line_tx.send(text).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    loop {
        for event in app.engine.poll() {
            match event {
                Ev::Status(text) => println!("{text}"),
                Ev::Listening(now) => println!("{}", if now { "listening" } else { "stopped" }),
                Ev::Transcript { text, delivery } => {
                    let where_it_went = match delivery {
                        Delivery::Typed => "typed",
                        Delivery::Clipboard => "copied",
                        Delivery::Nothing => "not delivered",
                    };
                    println!("{text}  [{where_it_went}]");
                }
                Ev::Error(message) => println!("error: {message}"),
            }
        }
        if let Some(state) = app.download_state() {
            if state.finished {
                match &state.error {
                    Some(error) => println!("{} failed: {error}", state.label),
                    None => println!("{} finished.", state.label),
                }
                app.clear_download();
                print_models(&app);
            }
        }

        match line_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                let words: Vec<&str> = line.split_whitespace().collect();
                if words.is_empty() {
                    continue;
                }
                match words[0].to_ascii_lowercase().as_str() {
                    "start" | "toggle" => app.engine.send(Cmd::Toggle),
                    "stop" => app.engine.send(Cmd::Stop),
                    "lang" => {
                        if let Some(code) = words.get(1) {
                            let code = code.to_string();
                            let model = catalog::model_for_code(&code).unwrap_or(&code).to_string();
                            app.update(|c| c.language = code.clone());
                            println!("language set to {code} (model {model})");
                            if !app.store.installed(&model) {
                                println!("installing the {model} model first");
                                app.download_models(vec![model]);
                            }
                        } else {
                            println!("usage: lang ar");
                        }
                    }
                    "server" => {
                        let on = matches!(words.get(1).map(|w| *w), Some("on"));
                        app.update(|c| c.server_enabled = on);
                        match app.apply_server() {
                            Ok(Some(url)) => println!("Server running at {url}"),
                            Ok(None) => println!("Server stopped."),
                            Err(e) => println!("Server not started: {e}"),
                        }
                    }
                    "port" => {
                        if let Some(port) = words.get(1).and_then(|p| p.parse::<u16>().ok()) {
                            app.update(|c| c.server_port = port);
                            println!("port set to {port}");
                        } else {
                            println!("usage: port 8765");
                        }
                    }
                    "models" => print_models(&app),
                    "status" => {
                        let settings = app.settings();
                        println!(
                            "language {}, hotkey {}, server {}",
                            settings.language,
                            settings.hotkey,
                            app.server_url().unwrap_or_else(|| "off".to_string())
                        );
                    }
                    "help" => print_help(),
                    "quit" | "exit" => {
                        app.shutdown();
                        return;
                    }
                    other => println!("{other} is not a command; type help"),
                }
                let _ = std::io::stdout().flush();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn print_help() {
    println!("start or toggle  begin listening, and again to stop");
    println!("stop             stop listening now");
    println!("lang ar          choose the language to listen in");
    println!("server on|off    run the OpenAI-compatible endpoint on 127.0.0.1");
    println!("port 8765        choose its port");
    println!("models           list models and whether they are installed");
    println!("status           show the current settings");
    println!("quit             leave");
}

fn print_models(app: &App) {
    println!("models:");
    for model in catalog::MODELS {
        let languages: Vec<&str> = catalog::languages_of(model.id)
            .iter()
            .map(|l| l.name)
            .collect();
        println!(
            "  {} - {} - {} MB - {}",
            model.id,
            languages.join(", "),
            model.size_mib,
            if app.store.installed(model.id) {
                "installed"
            } else {
                "not installed"
            }
        );
    }
    let _ = config::data_dir();
}
