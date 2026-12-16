//! The window.
//!
//! Native Win32 controls only.

use crate::app::App;
use crate::catalog;
use crate::config::{self, Config};
use crate::engine::{Cmd, Delivery, Ev};
use live_region::{announce_with_priority, set_live_region, Priority};
use wxdragon::prelude::{
    Bitmap, BoxSizer, Button, ButtonEvents, CheckBox, Choice, Frame, ID_OK, ListBox, Menu,
    MenuBar, MessageDialog, Orientation, Panel, Size, SizerFlag, StaticText, SystemOptions,
    TaskBarIcon, TaskBarIconType, TextCtrl, TextCtrlStyle, TextEntryDialog, Timer, WindowEventData,
    WindowEvents, WxWidget,
};

const GAP: i32 = 6;

pub fn run(app: App) {
    SystemOptions::set_option_by_int("msw.no-manifest-check", 1);
    let result = wxdragon::main(move |_| build(app));
    if let Err(e) = result {
        config::log(&format!("the window could not start: {e}"));
    }
}

fn code_in(choice: &str) -> Option<String> {
    let start = choice.rfind('(')?;
    let end = choice.rfind(')')?;
    if end > start + 1 {
        Some(choice[start + 1..end].to_string())
    } else {
        None
    }
}

/// Put text in the status line and have the screen reader say it. Silence would leave a
/// blind user guessing whether the hotkey took, so the tone and the speech go together.
fn say(status: &StaticText, text: &str, priority: Priority) {
    status.set_label(text);
    announce_with_priority(*status, text, priority);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShortcutAction {
    Dictate,
}

/// The one shortcut this app has, in the shape the shortcuts dialog wants.
#[derive(Clone)]
struct Keymap {
    chord: Option<wx_utils::shortcuts::KeyChord>,
    default_chord: Option<wx_utils::shortcuts::KeyChord>,
}

impl wx_utils::shortcuts::ShortcutModel for Keymap {
    type Action = ShortcutAction;

    fn tabs(&self) -> Vec<String> {
        vec!["Dictation".to_string()]
    }

    fn tab_scope(&self, _tab: usize) -> wx_utils::shortcuts::TabScope {
        wx_utils::shortcuts::TabScope::Global
    }

    fn actions(&self, _tab: usize) -> Vec<ShortcutAction> {
        vec![ShortcutAction::Dictate]
    }

    fn action_name(&self, _action: ShortcutAction) -> String {
        "Start and stop listening".to_string()
    }

    fn chord(&self, _tab: usize, _action: ShortcutAction) -> Option<wx_utils::shortcuts::KeyChord> {
        self.chord.clone()
    }

    fn set_chord(
        &mut self,
        _tab: usize,
        _action: ShortcutAction,
        chord: Option<wx_utils::shortcuts::KeyChord>,
    ) {
        self.chord = chord;
    }

    fn reset_action(&mut self, _tab: usize, _action: ShortcutAction) {
        self.chord = self.default_chord.clone();
    }

    fn reset_all(&mut self, _tab: usize) {
        self.chord = self.default_chord.clone();
    }
}

/// Write a chord the way the settings file stores it, for example "ctrl+alt+space".
fn chord_text(chord: &wx_utils::shortcuts::KeyChord) -> String {
    let mut parts: Vec<String> = Vec::new();
    if chord.ctrl || chord.raw_ctrl {
        parts.push("ctrl".to_string());
    }
    if chord.alt {
        parts.push("alt".to_string());
    }
    if chord.shift {
        parts.push("shift".to_string());
    }
    if chord.win {
        parts.push("win".to_string());
    }
    parts.push(chord.key.to_lowercase());
    parts.join("+")
}

fn model_entries(app: &App, marked: &[bool]) -> Vec<String> {
    catalog::MODELS
        .iter()
        .enumerate()
        .map(|(index, model)| {
            let languages: Vec<&str> = catalog::languages_of(model.id)
                .iter()
                .map(|l| l.name)
                .collect();
            let installed = if app.store.installed(model.id) {
                "downloaded"
            } else if marked.get(index).copied().unwrap_or(false) {
                "marked for download"
            } else {
                "not downloaded"
            };
            format!(
                "{} - {} - {} MB - {}",
                model.id,
                languages.join(", "),
                model.size_mib,
                installed
            )
        })
        .collect()
}

fn fill_models(app: &App, models: &ListBox, marked: &[bool]) {
    let entries = model_entries(app, marked);
    let refs: Vec<&str> = entries.iter().map(|s| s.as_str()).collect();
    models.set_items(&refs);
}

fn language_entries(app: &App) -> Vec<String> {
    app.store
        .installed_languages()
        .iter()
        .map(|l| format!("{} ({})", l.name, l.code))
        .collect()
}

const MENU_SHOW: i32 = 9001;
const MENU_TOGGLE: i32 = 9002;
const MENU_QUIT: i32 = 9003;
const MENU_HIDE: i32 = 9004;
const MENU_SERVER_START: i32 = 9010;
const MENU_SERVER_STOP: i32 = 9011;
const MENU_SERVER_PORT: i32 = 9012;
const MENU_SERVER_ADDRESS: i32 = 9013;
const MENU_ABOUT: i32 = 9020;

/// A small tray picture drawn here rather than shipped as a file: a filled circle with a
/// white stem, legible at 16 by 16.
fn tray_bitmap() -> Bitmap {
    let size = 16u32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let index = ((y * size + x) * 4) as usize;
            let dx = x as i32 - 8;
            let dy = y as i32 - 8;
            let inside = dx * dx + dy * dy <= 56;
            let white = x >= 7 && x <= 8 && y >= 9 && y <= 13;
            let (r, g, b, a) = if white {
                (255, 255, 255, 255)
            } else if inside {
                (24, 96, 168, 255)
            } else {
                (0, 0, 0, 0)
            };
            pixels[index] = r;
            pixels[index + 1] = g;
            pixels[index + 2] = b;
            pixels[index + 3] = a;
        }
    }
    Bitmap::from_rgba(&pixels, size, size).expect("a 16 by 16 tray picture")
}

fn build(app: App) {
    let settings = app.settings();

    let frame = Frame::builder()
        .with_title("tinyasr-dictate")
        .with_size(Size::new(880, 780))
        .build();
    let panel = Panel::builder(&frame).build();
    let root = BoxSizer::builder(Orientation::Vertical).build();

    let status_caption = StaticText::builder(&panel).with_label("Status").build();
    status_caption.set_accessibility_label("Status heading");
    let status = StaticText::builder(&panel)
        .with_label("Ready. Press the hotkey and speak.")
        .build();
    status.set_accessibility_label("Status");
    set_live_region(&status);
    root.add(&status_caption, 0, SizerFlag::All, GAP);
    root.add(&status, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let toggle = Button::builder(&panel)
        .with_label(&format!("Start listening ({})", settings.hotkey))
        .build();
    toggle.set_accessibility_label("Start or stop listening");
    root.add(&toggle, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let language_caption = StaticText::builder(&panel).with_label("Language").build();
    language_caption.set_accessibility_label("Language heading");
    let languages = language_entries(&app);
    let language = Choice::builder(&panel)
        .with_choices(languages.clone())
        .with_selection(if languages.is_empty() { None } else { Some(0) })
        .build();
    language.set_accessibility_label("Language to listen in");
    root.add(&language_caption, 0, SizerFlag::All, GAP);
    root.add(&language, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let insert = CheckBox::builder(&panel)
        .with_label("Type the text into the focused window")
        .with_value(settings.insert_into_focused)
        .build();
    insert.set_accessibility_label("Type the text into the focused window");
    root.add(&insert, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let copy = CheckBox::builder(&panel)
        .with_label("Also copy it to the clipboard")
        .with_value(settings.copy_also)
        .build();
    copy.set_accessibility_label("Also copy it to the clipboard");
    root.add(&copy, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let paragraphs = CheckBox::builder(&panel)
        .with_label("Add paragraphs and line breaks")
        .with_value(settings.paragraphs)
        .build();
    paragraphs.set_accessibility_label("Add paragraphs and line breaks");
    root.add(&paragraphs, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let sounds = CheckBox::builder(&panel)
        .with_label("Play a tone when listening starts and stops")
        .with_value(settings.sounds)
        .build();
    sounds.set_accessibility_label("Play a tone when listening starts and stops");
    root.add(&sounds, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let hotkey_caption = StaticText::builder(&panel)
        .with_label("Hotkey, for example ctrl+alt+space")
        .build();
    hotkey_caption.set_accessibility_label("Hotkey heading");
    let hotkey = TextCtrl::builder(&panel).with_value(&settings.hotkey).build();
    hotkey.set_accessibility_label("Hotkey, for example control alt space");
    root.add(&hotkey_caption, 0, SizerFlag::All, GAP);
    root.add(&hotkey, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let mode_caption = StaticText::builder(&panel)
        .with_label("How the hotkey works")
        .build();
    mode_caption.set_accessibility_label("How the hotkey works heading");
    let mode = Choice::builder(&panel)
        .with_choices(vec![
            "Press it once to start and once to stop".to_string(),
            "Hold it down to talk and let go to stop".to_string(),
        ])
        .with_selection(Some(if settings.hotkey_hold { 1 } else { 0 }))
        .build();
    mode.set_accessibility_label("How the hotkey works");
    root.add(&mode_caption, 0, SizerFlag::All, GAP);
    root.add(&mode, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let shortcut_button = Button::builder(&panel)
        .with_label("Choose the hotkey by pressing it")
        .build();
    shortcut_button.set_accessibility_label("Choose the hotkey by pressing it");
    root.add(&shortcut_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let apply_button = Button::builder(&panel).with_label("Apply settings").build();
    apply_button.set_accessibility_label("Apply settings");
    root.add(&apply_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let models_caption = StaticText::builder(&panel).with_label("Models").build();
    models_caption.set_accessibility_label("Models heading");
    let marked: std::rc::Rc<std::cell::RefCell<Vec<bool>>> =
        std::rc::Rc::new(std::cell::RefCell::new(vec![false; catalog::MODELS.len()]));
    let models = ListBox::builder(&panel)
        .with_choices(model_entries(&app, &marked.borrow()))
        .with_size(Size::new(-1, 190))
        .build();
    models.set_accessibility_label("Models. Mark the ones to download, then install them");
    let mark_button = Button::builder(&panel)
        .with_label("Mark or unmark the selected model")
        .build();
    mark_button.set_accessibility_label("Mark or unmark the selected model for download");
    let install_button = Button::builder(&panel)
        .with_label("Install the marked models")
        .build();
    install_button.set_accessibility_label("Install the marked models");
    root.add(&models_caption, 0, SizerFlag::All, GAP);
    root.add(&models, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    root.add(&mark_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    root.add(&install_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let log_caption = StaticText::builder(&panel).with_label("Log").build();
    log_caption.set_accessibility_label("Log heading");
    let log_box = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .with_size(Size::new(-1, 130))
        .build();
    log_box.set_accessibility_label("Log");
    root.add(&log_caption, 0, SizerFlag::All, GAP);
    root.add(&log_box, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let hide_button = Button::builder(&panel)
        .with_label("Hide to the tray icon")
        .build();
    hide_button.set_accessibility_label("Hide to the tray icon");
    let quit_button = Button::builder(&panel).with_label("Quit").build();
    quit_button.set_accessibility_label("Quit tinyasr-dictate");
    root.add(&hide_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    root.add(&quit_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let file_menu = Menu::builder()
        .append_item(MENU_HIDE, "Hide to the tray icon", "Keep waiting for the hotkey with no window")
        .append_separator()
        .append_item(MENU_QUIT, "Quit tinyasr-dictate", "Stop the app completely")
        .build();
    let server_menu = Menu::builder()
        .append_item(MENU_SERVER_START, "Start the server", "Serve the OpenAI-compatible endpoint on this machine")
        .append_item(MENU_SERVER_STOP, "Stop the server", "Stop serving")
        .append_separator()
        .append_item(MENU_SERVER_PORT, "Change the port", "Choose the port the server listens on")
        .append_item(MENU_SERVER_ADDRESS, "Copy the endpoint address", "Put the endpoint on the clipboard")
        .build();
    let help_menu = Menu::builder()
        .append_item(MENU_ABOUT, "About tinyasr-dictate", "Version and licence")
        .build();
    let menu_bar = MenuBar::builder()
        .append(file_menu, "&File")
        .append(server_menu, "&Server")
        .append(help_menu, "&Help")
        .build();
    frame.set_menu_bar(menu_bar);

    panel.set_sizer(root, true);

    {
        let app = app.clone();
        toggle.on_click(move |_| {
            app.engine.send(Cmd::Toggle);
        });
    }

    {
        let app = app.clone();
        hide_button.on_click(move |_| {
            frame.show(false);
            status.set_label(&format!(
                "Hidden in the tray icon. {} still starts and stops listening; open the window from the tray.",
                app.settings().hotkey
            ));
        });
    }

    {
        let app = app.clone();
        quit_button.on_click(move |_| {
            app.shutdown();
            std::process::exit(0);
        });
    }

    {
        let app = app.clone();
        shortcut_button.on_click(move |_| {
            let typed = hotkey.get_value();
            let map = Keymap {
                chord: wx_utils::shortcuts::KeyChord::parse(&typed),
                default_chord: wx_utils::shortcuts::KeyChord::parse(&Config::default().hotkey),
            };
            let Some(chosen) = wx_utils::shortcuts::prompt_for_shortcuts(&frame, &map) else {
                return;
            };
            let Some(chord) = chosen.chord else {
                say(
                    &status,
                    "No hotkey is set now. The old one is still in use.",
                    Priority::Medium,
                );
                return;
            };
            let text = chord_text(&chord);
            hotkey.set_value(&text);
            let saved: Config = app.update(|c| c.hotkey = text);
            match app.apply_hotkey(&saved.hotkey, saved.hotkey_hold) {
                Ok(hk) => {
                    toggle.set_label(&format!("Start listening ({})", hk.describe()));
                    say(
                        &status,
                        &format!("Hotkey {}.", hk.describe()),
                        Priority::Medium,
                    );
                }
                Err(e) => say(
                    &status,
                    &format!("{} could not be registered: {e}", chord.to_display_string()),
                    Priority::High,
                ),
            }
        });
    }

    {
        let app = app.clone();
        apply_button.on_click(move |_| {
            let hotkey_text = hotkey.get_value();
            let hold = mode.get_selection() == Some(1);
            let code = language.get_string_selection().and_then(|c| code_in(&c));
            let insert_value = insert.get_value();
            let copy_value = copy.get_value();
            let sounds_value = sounds.get_value();
            let paragraphs_value = paragraphs.get_value();

            let saved: Config = app.update(|c| {
                c.hotkey = hotkey_text.clone();
                c.hotkey_hold = hold;
                if let Some(code) = code.clone() {
                    c.language = code;
                }
                c.insert_into_focused = insert_value;
                c.copy_also = copy_value;
                c.sounds = sounds_value;
                c.paragraphs = paragraphs_value;
            });

            let mut notes: Vec<String> = Vec::new();
            match app.apply_hotkey(&saved.hotkey, saved.hotkey_hold) {
                Ok(hk) => {
                    notes.push(if saved.hotkey_hold {
                        format!("Hold {} down to talk.", hk.describe())
                    } else {
                        format!("Press {} to start and stop.", hk.describe())
                    });
                    toggle.set_label(&format!("Start listening ({})", hk.describe()));
                }
                Err(e) => notes.push(format!("Hotkey not changed: {e}")),
            }
            let message = notes.join(" ");
            say(&status, &message, Priority::Medium);
            log_box.append_text(&format!("{message}\n"));
        });
    }

    {
        let app = app.clone();
        let marked = marked.clone();
        mark_button.on_click(move |_| {
            let Some(index) = models.get_selection() else {
                status.set_label("Pick a model in the list first.");
                return;
            };
            let at = index as usize;
            let (state, count) = {
                let mut flags = marked.borrow_mut();
                if at >= flags.len() {
                    status.set_label("Pick a model in the list first.");
                    return;
                }
                flags[at] = !flags[at];
                let count = flags.iter().filter(|m| **m).count();
                (flags[at], count)
            };
            fill_models(&app, &models, &marked.borrow());
            models.set_selection(index, true);
            let name = catalog::MODELS[at].id;
            let note = if state {
                format!("{name} marked for download. {count} marked in all.")
            } else {
                format!("{name} unmarked. {count} marked in all.")
            };
            say(&status, &note, Priority::Medium);
            log_box.append_text(&format!("{note}\n"));
        });
    }

    {
        let app = app.clone();
        let marked = marked.clone();
        install_button.on_click(move |_| {
            let chosen: Vec<String> = catalog::MODELS
                .iter()
                .enumerate()
                .filter(|(index, _)| marked.borrow().get(*index).copied().unwrap_or(false))
                .map(|(_, model)| model.id.to_string())
                .collect();
            if chosen.is_empty() {
                say(
                    &status,
                    "Mark one or more models in the list first, with the mark button.",
                    Priority::Medium,
                );
                return;
            }
            let names = chosen.join(", ");
            let count = chosen.len();
            log_box.append_text(&format!("installing {names}\n"));
            let store = app.store.clone();
            let app_after = app.clone();
            let marked_after = marked.clone();
            wx_utils::progress::run_with_progress(
                &frame,
                "Downloading models",
                &format!("Getting {names}"),
                move |progress| {
                    let mut done: Vec<String> = Vec::new();
                    let mut failed: Vec<String> = Vec::new();
                    for (index, model) in chosen.iter().enumerate() {
                        if progress.is_cancelled() {
                            break;
                        }
                        progress.set_message(&format!("Getting {model}, {} of {count}", index + 1));
                        progress.set(0, None);
                        let outcome = store.install(model, &mut |written, total| {
                            progress.set(written, if total > 0 { Some(total) } else { None });
                        });
                        match outcome {
                            Ok(()) => done.push(model.clone()),
                            Err(e) => failed.push(format!("{model} ({e})")),
                        }
                    }
                    (done, failed)
                },
                move |(done, failed), ended| {
                    {
                        let mut flags = marked_after.borrow_mut();
                        for (index, model) in catalog::MODELS.iter().enumerate() {
                            if let Some(flag) = flags.get_mut(index) {
                                if app_after.store.installed(model.id) {
                                    *flag = false;
                                }
                            }
                        }
                    }
                    fill_models(&app_after, &models, &marked_after.borrow());
                    let languages = language_entries(&app_after);
                    language.clear();
                    for entry in &languages {
                        language.append(entry);
                    }
                    if !languages.is_empty() {
                        language.set_selection(0);
                    }
                    let mut note = String::new();
                    if !done.is_empty() {
                        note.push_str(&format!("Downloaded {}.", done.join(", ")));
                    }
                    if !failed.is_empty() {
                        note.push_str(&format!(" Could not download {}.", failed.join("; ")));
                    }
                    if ended == wx_utils::progress::Ended::Cancelled {
                        note.push_str(" Stopped when you pressed Cancel.");
                    }
                    if note.trim().is_empty() {
                        note = "Nothing was downloaded.".to_string();
                    }
                    let urgency = if failed.is_empty() {
                        Priority::Medium
                    } else {
                        Priority::High
                    };
                    say(&status, &note, urgency);
                    log_box.append_text(&format!("{note}\n"));
                },
            );
        });
    }

    let mut tray_menu = Menu::builder()
        .append_item(MENU_SHOW, "Show the window", "Bring the window back")
        .append_item(MENU_TOGGLE, "Start or stop listening", "Same as the hotkey")
        .append_separator()
        .append_item(MENU_QUIT, "Quit tinyasr-dictate", "Stop the app completely")
        .build();
    let tray = TaskBarIcon::builder()
        .with_icon_type(TaskBarIconType::CustomStatusItem)
        .with_icon(tray_bitmap())
        .with_tooltip(&format!("tinyasr-dictate: {} to dictate", settings.hotkey))
        .build();
    tray.set_popup_menu(&mut tray_menu);
    {
        let app = app.clone();
        tray.on_menu(move |event| match event.get_id() {
            MENU_SHOW => frame.show(true),
            MENU_TOGGLE => app.engine.send(Cmd::Toggle),
            MENU_QUIT => {
                app.shutdown();
                std::process::exit(0);
            }
            _ => {}
        });
    }
    tray.on_left_double_click(move |_| frame.show(true));

    let app_for_close = app.clone();
    frame.on_close(move |event| {
        frame.show(false);
        status.set_label(&format!(
            "Hidden in the tray icon. {} still starts and stops listening; open the window from the tray.",
            app_for_close.settings().hotkey
        ));
        if let WindowEventData::General(inner) = event {
            inner.veto();
        }
    });

    match app.apply_hotkey(&settings.hotkey, settings.hotkey_hold) {
        Ok(hk) => say(
            &status,
            &if settings.hotkey_hold {
                format!("Ready. Hold {} down and speak.", hk.describe())
            } else {
                format!("Ready. Press {} and speak.", hk.describe())
            },
            Priority::Medium,
        ),
        Err(e) => say(
            &status,
            &format!(
                "The hotkey {} could not be registered: {e}. Type another one below and press Apply settings.",
                settings.hotkey
            ),
            Priority::High,
        ),
    }

    {
        let app = app.clone();
        frame.on_menu(move |event| match event.get_id() {
            MENU_HIDE => {
                frame.show(false);
                status.set_label(&format!(
                    "Hidden in the tray icon. {} still starts and stops listening.",
                    app.settings().hotkey
                ));
            }
            MENU_QUIT => {
                app.shutdown();
                std::process::exit(0);
            }
            MENU_SERVER_START => {
                app.update(|c| c.server_enabled = true);
                match app.apply_server() {
                    Ok(Some(url)) => status.set_label(&format!("Server running at {url}")),
                    Ok(None) => status.set_label("The server did not start."),
                    Err(e) => status.set_label(&format!("The server could not start: {e}")),
                }
            }
            MENU_SERVER_STOP => {
                app.update(|c| c.server_enabled = false);
                let _ = app.apply_server();
                status.set_label("Server stopped.");
            }
            MENU_SERVER_PORT => {
                let current = app.settings().server_port.to_string();
                let dialog = TextEntryDialog::builder(
                    &frame,
                    "Port for the OpenAI-compatible server, between 1024 and 65535",
                    "Server port",
                )
                .with_default_value(&current)
                .build();
                if dialog.show_modal() == ID_OK {
                    if let Some(text) = dialog.get_value() {
                        match text.trim().parse::<u16>() {
                            Ok(port) if port >= 1024 => {
                                app.update(|c| c.server_port = port);
                                if app.settings().server_enabled {
                                    let _ = app.apply_server();
                                }
                                status.set_label(&format!("Server port set to {port}."));
                            }
                            _ => status.set_label("That is not a port number between 1024 and 65535."),
                        }
                    }
                }
            }
            MENU_SERVER_ADDRESS => match app.server_url() {
                Some(url) => {
                    let copied = crate::inject::copy_to_clipboard(&url);
                    status.set_label(&if copied {
                        format!("Copied {url}")
                    } else {
                        format!("The endpoint is {url}")
                    });
                }
                None => status.set_label("The server is not running. Start it from the Server menu."),
            },
            MENU_ABOUT => {
                let text = format!(
                    "tinyasr-dictate {}\n\nDictation on your own machine with tinyasr.\nWindow by wxDragon. GPL-3.0-or-later.",
                    env!("CARGO_PKG_VERSION")
                );
                let dialog = MessageDialog::builder(&frame, &text, "About tinyasr-dictate").build();
                dialog.show_modal();
            }
            _ => {}
        });
    }

    let timer = Timer::new(&frame);
    {
        let app = app.clone();
        timer.on_tick(move |_| {
            for event in app.engine.poll() {
                match event {
                    Ev::Status(text) => say(&status, &text, Priority::Medium),
                    Ev::Listening(now) => {
                        let hotkey_text = app.settings().hotkey;
                        if now {
                            toggle.set_label(&format!("Stop listening ({hotkey_text})"));
                            say(&status, "Listening.", Priority::Medium);
                        } else {
                            toggle.set_label(&format!("Start listening ({hotkey_text})"));
                            say(&status, "Stopped.", Priority::Medium);
                        }
                    }
                    Ev::Transcript { text, delivery } => {
                        let where_it_went = match delivery {
                            Delivery::Typed => "typed into the focused window",
                            Delivery::Clipboard => "copied to the clipboard",
                            Delivery::Nothing => "not delivered",
                        };
                        status.set_label(&format!("{text} ({where_it_went})"));
                        log_box.append_text(&format!("{text}\n"));
                        // The words are already typed where the user is working, so only
                        // say something when they went somewhere else or nowhere.
                        match delivery {
                            Delivery::Typed => {}
                            Delivery::Clipboard => say(&status, "Copied to the clipboard.", Priority::High),
                            Delivery::Nothing => say(&status, "The text was not delivered.", Priority::High),
                        }
                    }
                    Ev::Error(message) => {
                        say(&status, &message, Priority::High);
                        log_box.append_text(&format!("error: {message}\n"));
                    }
                }
            }

        });
    }
    timer.start(250, false);
    std::mem::forget(timer);

    frame.show(true);
    frame.centre();
}
