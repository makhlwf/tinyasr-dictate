//! The window.
//!
//! Native Win32 controls only.

use crate::app::App;
use tinyasr_dictate_core::catalog;
use tinyasr_dictate_core::config::{self, Config};
use tinyasr_dictate_core::engine::{Cmd, Delivery, Ev};
use live_region::{announce_with_priority, set_live_region, Priority};
use wxdragon::dialogs::file_dialog::FileDialog;
use wxdragon::widgets::checklistbox::CheckListBoxEventData;
use wxdragon::prelude::{
    Bitmap, BoxSizer, Button, ButtonEvents, CheckBox, CheckListBox, Choice, Frame, Gauge, ID_OK,
    ID_YES, Menu,
    MenuBar, MessageDialog, MessageDialogStyle, Orientation, Panel, Size, SizerFlag, StaticText, SystemOptions,
    TaskBarIcon, TaskBarIconType, TextCtrl, TextCtrlStyle, TextEntryDialog, Timer, Window,
    WindowEventData, WindowEvents, WxWidget,
};
use patois::t;

const GAP: i32 = 6;

pub fn run(app: App) {
    SystemOptions::set_option_by_int("msw.no-manifest-check", 1);
    let result = wxdragon::main(move |wx_app| {
        // The window follows the system, in both directions. It used to force dark, which made
        // the app disagree with every other program on the machine and gave it a light that could
        // not be turned off; and forcing an appearance is not the same as colouring the controls,
        // which is why the panels stayed white under a dark frame. This has to happen before any
        // window exists: wxWidgets answers CannotChange once one does. One call covers Windows,
        // macOS and GTK, since wxWidgets 3.3 carries it on all three; the result is logged, not
        // assumed.
        {
            use wxdragon::appearance::{Appearance, AppearanceResult};
            match wxdragon::app::set_appearance(Appearance::System) {
                AppearanceResult::Ok => config::log("appearance: following the system"),
                AppearanceResult::Failure => config::log(
                    "appearance: this platform would not follow the system, so the window keeps its default colours",
                ),
                AppearanceResult::CannotChange => config::log(
                    "appearance: it was too late to follow the system, so the window keeps its default colours",
                ),
            }
        }

        // Nothing but the Quit item may end the process: deleting the last frame must not.
        wx_app.set_exit_on_frame_delete(false);
        crate::diag::note(&format!(
            "exit on frame delete is now {}",
            wx_app.get_exit_on_frame_delete()
        ));
        build(app)
    });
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
        vec![t("Dictation")]
    }

    fn tab_scope(&self, _tab: usize) -> wx_utils::shortcuts::TabScope {
        wx_utils::shortcuts::TabScope::Global
    }

    fn actions(&self, _tab: usize) -> Vec<ShortcutAction> {
        vec![ShortcutAction::Dictate]
    }

    fn action_name(&self, _action: ShortcutAction) -> String {
        t("Start and stop listening")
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

/// The model id out of a list row, which reads "Arabic (ar) - 30 MB - not downloaded".
fn model_id_of(row: &str) -> String {
    row.split_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(id, _)| id.to_string())
        .unwrap_or_default()
}

fn model_entries(app: &App) -> Vec<String> {
    catalog::MODELS
        .iter()
        .map(|model| {
            let state = if app.store.installed(model.id) {
                t("downloaded")
            } else {
                t("not downloaded")
            };
            // The language names lead, because that is what a person is looking for; the code
            // stays in brackets so the row still says which file it is. The whole row is one
            // translatable sentence, because a language that puts the size first would otherwise
            // get the fragments in the wrong order.
            // "megabytes", not "MB": the row is one sentence a person hears, and a screen reader
            // reads "MB" as two letters.
            t("%s (%s) - %s megabytes - %s")
                .replacen("%s", &catalog::display_name(model.id), 1)
                .replacen("%s", model.id, 1)
                .replacen("%s", &model.size_mib.to_string(), 1)
                .replacen("%s", &state, 1)
        })
        .collect()
}

/// Ask him which recording to transcribe.
fn ask_for_audio(parent: &Frame) -> Option<String> {
    let dialog = FileDialog::builder(parent)
        .with_message(&t("Choose the audio file to transcribe"))
        .with_wildcard(tinyasr_dictate_core::audiofile::WILDCARD)
        .build();
    if dialog.show_modal() == ID_OK {
        dialog.get_path()
    } else {
        None
    }
}

/// A window that shows one long job: what it is doing, how far along, and a log he can read.
#[derive(Clone)]
struct JobWindow {
    window: Frame,
    line: StaticText,
    gauge: Gauge,
    log: TextCtrl,
    button: Button,
    shown: std::rc::Rc<std::cell::Cell<usize>>,
    done: std::rc::Rc<std::cell::Cell<bool>>,
}

fn job_window(_parent: &Frame, title: &str) -> JobWindow {
    let window = Frame::builder()
        .with_title(title)
        .with_size(Size::new(620, 420))
        .build();
    let panel = Panel::builder(&window).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let line = StaticText::builder(&panel).with_label(&t("Starting.")).build();
    line.set_accessibility_label(&t("What is happening now"));
    let gauge = Gauge::builder(&panel).with_range(1000).build();
    gauge.set_accessibility_label(&t("Progress"));
    let caption = StaticText::builder(&panel)
        .with_label(&t("What has happened, newest last"))
        .build();
    caption.set_accessibility_label(&t("Log heading"));
    let log = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .with_size(Size::new(-1, 220))
        .build();
    log.set_accessibility_label(&t("Log, one line per event"));
    let button = Button::builder(&panel).with_label(&t("Cancel")).build();
    button.set_accessibility_label(&t("Cancel this, or close this window"));
    sizer.add(&line, 0, SizerFlag::Expand | SizerFlag::All, GAP);
    sizer.add(&gauge, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    sizer.add(&caption, 0, SizerFlag::All, GAP);
    sizer.add(&log, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    sizer.add(&button, 0, SizerFlag::Expand | SizerFlag::All, GAP);
    panel.set_sizer(sizer, true);
    let closing = window;
    window.on_close(move |event| {
        closing.show(false);
        if let WindowEventData::General(inner) = event {
            inner.veto();
        }
    });
    JobWindow {
        window,
        line,
        gauge,
        log,
        button,
        shown: std::rc::Rc::new(std::cell::Cell::new(0)),
        done: std::rc::Rc::new(std::cell::Cell::new(false)),
    }
}

impl JobWindow {
    /// Start showing a new job: empty the log and go back to Cancel.
    fn restart(&self) {
        self.log.set_value("");
        self.shown.set(0);
        self.done.set(false);
        self.button.set_label(&t("Cancel"));
        self.line.set_label(&t("Starting."));
        self.gauge.set_value(0);
        self.window.show(true);
        self.window.centre();
    }

    /// Show the state; true when it has just finished.
    fn pump(&self, state: &crate::app::Job) -> bool {
        self.line.set_label(&state.label);
        let fraction = if state.total > 0 {
            state.done as f64 / state.total as f64
        } else {
            0.0
        };
        self.gauge.set_value((fraction * 1000.0) as i32);
        let shown = self.shown.get();
        for line in state.lines.iter().skip(shown) {
            self.log.append_text(&format!("{line}\n"));
        }
        self.shown.set(state.lines.len());
        if state.finished && !self.done.get() {
            self.done.set(true);
            self.button.set_label(&t("Close"));
            self.line.set_label(&t("Finished. Press Close to put this window away."));
            return true;
        }
        false
    }
}

/// Refill the list, keeping the boxes the user has already checked.
fn fill_models(app: &App, models: &CheckListBox) {
    let checked: Vec<String> = (0..models.get_count())
        .filter(|index| models.is_checked(*index))
        .filter_map(|index| models.get_string(index as usize))
        .map(|row| model_id_of(&row))
        .collect();
    models.clear();
    for entry in model_entries(app) {
        models.append(&entry);
    }
    for index in 0..models.get_count() {
        if let Some(row) = models.get_string(index as usize) {
            let id = model_id_of(&row);
            if checked.iter().any(|c| c == &id) {
                models.check(index, true);
            }
        }
    }
}

fn language_entries(app: &App) -> Vec<String> {
    app.store
        .installed_languages()
        .iter()
        // The name is isolated: the list mixes right-to-left names with a code in brackets.
        .map(|l| format!("{} ({})", catalog::isolate(&l.name), l.code))
        .collect()
}

const TRAY_SHOW: i32 = 9100;
const TRAY_TOGGLE: i32 = 9101;
const TRAY_QUIT: i32 = 9102;
const MENU_QUIT: i32 = 9003;
const MENU_HIDE: i32 = 9004;
/// macOS only: opens the Accessibility pane where typing and the hotkey are allowed.
#[cfg(target_os = "macos")]
const MENU_PERMISSION: i32 = 9010;
const MENU_SERVER_START: i32 = 9010;
const MENU_SERVER_STOP: i32 = 9011;
const MENU_SERVER_PORT: i32 = 9012;
const MENU_SERVER_ADDRESS: i32 = 9013;
const MENU_TRANSCRIBE: i32 = 9005;
const MENU_ABOUT: i32 = 9020;
const MENU_CHECK_UPDATES: i32 = 9030;

/// Menu ids for the interface languages. The entry at the base is "follow the computer", and each
/// catalog the app ships takes the next number, in the order the translation manager lists them.
const MENU_LANGUAGE_BASE: i32 = 9040;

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

    let status_caption = StaticText::builder(&panel).with_label(&t("Status")).build();
    status_caption.set_accessibility_label(&t("Status heading"));
    // The platform decides what is possible, so it is said up front rather than discovered
    // when a keystroke goes nowhere.
    #[cfg(target_os = "linux")]
    let ready = t("Ready. %s").replace("%s", crate::x11::session_note());
    #[cfg(target_os = "macos")]
    let ready = t("Ready. %s").replace("%s", crate::macos::permission_note());
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let ready = "Ready. Press the hotkey and speak.".to_string();

    let status = StaticText::builder(&panel).with_label(&ready).build();
    status.set_accessibility_label(&t("Status"));
    set_live_region(&status);
    root.add(&status_caption, 0, SizerFlag::All, GAP);
    root.add(&status, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let live_caption = StaticText::builder(&panel)
        .with_label(&t("What it hears, as you speak"))
        .build();
    live_caption.set_accessibility_label(&t("What it hears, as you speak, heading"));
    let live_box = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .with_size(Size::new(-1, 110))
        .build();
    live_box.set_accessibility_label(&t("What it hears, as you speak. Arrow through it while you dictate."));
    root.add(&live_caption, 0, SizerFlag::All, GAP);
    root.add(&live_box, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    let live_shown: std::rc::Rc<std::cell::RefCell<String>> =
        std::rc::Rc::new(std::cell::RefCell::new(String::new()));

    // Close and quit sit at the top, where he can find them without scrolling, and Alt+F4
    // does exactly what the first of them does.
    let hide_button = Button::builder(&panel)
        .with_label(&t("Close the window and keep listening"))
        .build();
    hide_button.set_accessibility_label(&t("Close the window and keep listening in the tray"));
    let quit_button = Button::builder(&panel).with_label(&t("Quit tinyasr-dictate")).build();
    quit_button.set_accessibility_label(&t("Quit tinyasr-dictate"));
    root.add(&hide_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    root.add(&quit_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let language_caption = StaticText::builder(&panel).with_label(&t("Language")).build();
    language_caption.set_accessibility_label(&t("Language heading"));
    let languages = language_entries(&app);
    let language = Choice::builder(&panel)
        .with_choices(languages.clone())
        .with_selection(if languages.is_empty() { None } else { Some(0) })
        .build();
    language.set_accessibility_label(&t("Language to listen in"));
    root.add(&language_caption, 0, SizerFlag::All, GAP);
    root.add(&language, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let insert = CheckBox::builder(&panel)
        .with_label(&t("Type the text into the focused window"))
        .with_value(settings.insert_into_focused)
        .build();
    insert.set_accessibility_label(&t("Type the text into the focused window"));
    root.add(&insert, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let copy = CheckBox::builder(&panel)
        .with_label(&t("Also copy it to the clipboard"))
        .with_value(settings.copy_also)
        .build();
    copy.set_accessibility_label(&t("Also copy it to the clipboard"));
    root.add(&copy, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let paragraphs = CheckBox::builder(&panel)
        .with_label(&t("Add paragraphs and line breaks"))
        .with_value(settings.paragraphs)
        .build();
    paragraphs.set_accessibility_label(&t("Add paragraphs and line breaks"));
    root.add(&paragraphs, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let follow = CheckBox::builder(&panel)
        .with_label(&t("Follow the language being spoken, and switch models when it changes"))
        .with_value(settings.auto_language)
        .build();
    follow.set_accessibility_label(&t("Follow the language being spoken"));
    root.add(&follow, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let sounds = CheckBox::builder(&panel)
        .with_label(&t("Play a tone when listening starts and stops"))
        .with_value(settings.sounds)
        .build();
    sounds.set_accessibility_label(&t("Play a tone when listening starts and stops"));
    root.add(&sounds, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let hotkey_caption = StaticText::builder(&panel)
        .with_label(&t("Hotkey, for example ctrl+alt+space"))
        .build();
    hotkey_caption.set_accessibility_label(&t("Hotkey heading"));
    let hotkey = TextCtrl::builder(&panel).with_value(&settings.hotkey).build();
    hotkey.set_accessibility_label(&t("Hotkey, for example control alt space"));
    root.add(&hotkey_caption, 0, SizerFlag::All, GAP);
    root.add(&hotkey, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let mode_caption = StaticText::builder(&panel)
        .with_label(&t("How the hotkey works"))
        .build();
    mode_caption.set_accessibility_label(&t("How the hotkey works heading"));
    let mode = Choice::builder(&panel)
        // Through t(): these two are the only words on the panel that reached the screen in
        // English whatever the interface language was, which the accessibility tree caught.
        .with_choices(vec![
            t("Press it once to start and once to stop"),
            t("Hold it down to talk and let go to stop"),
        ])
        .with_selection(Some(if settings.hotkey_hold { 1 } else { 0 }))
        .build();
    mode.set_accessibility_label(&t("How the hotkey works"));
    root.add(&mode_caption, 0, SizerFlag::All, GAP);
    root.add(&mode, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let shortcut_button = Button::builder(&panel)
        .with_label(&t("Choose the hotkey by pressing it"))
        .build();
    shortcut_button.set_accessibility_label(&t("Choose the hotkey by pressing it"));
    root.add(&shortcut_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let apply_button = Button::builder(&panel).with_label(&t("Apply settings")).build();
    apply_button.set_accessibility_label(&t("Apply settings"));
    root.add(&apply_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let models_caption = StaticText::builder(&panel).with_label(&t("Models")).build();
    models_caption.set_accessibility_label(&t("Models heading"));
    let models = CheckListBox::builder(&panel)
        .with_choices(model_entries(&app))
        .with_size(Size::new(-1, 190))
        .build();
    models.set_accessibility_label(&t("Models. Press Space to check the ones to download"));
    let install_button = Button::builder(&panel)
        .with_label(&t("Install the checked models"))
        .build();
    install_button.set_accessibility_label(&t("Install the checked models"));
    root.add(&models_caption, 0, SizerFlag::All, GAP);
    root.add(&models, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);
    root.add(&install_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let download_ui = job_window(&frame, "Downloading models");
    let transcribe_ui = job_window(&frame, "Transcribing an audio file");

    let transcribe_button = Button::builder(&panel)
        .with_label(&t("Transcribe an audio file…"))
        .build();
    transcribe_button.set_accessibility_label(&t("Transcribe an audio file"));
    root.add(&transcribe_button, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let log_caption = StaticText::builder(&panel).with_label(&t("Log")).build();
    log_caption.set_accessibility_label(&t("Log heading"));
    let log_box = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .with_size(Size::new(-1, 130))
        .build();
    log_box.set_accessibility_label(&t("Log"));
    root.add(&log_caption, 0, SizerFlag::All, GAP);
    root.add(&log_box, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, GAP);

    let file_menu = {
        let builder = Menu::builder()
            .append_item(
                MENU_TRANSCRIBE,
                "Transcribe an audio file…",
                "Turn a recording into text and write it beside the file",
            )
            .append_separator()
            .append_item(MENU_HIDE, "Hide to the tray icon", "Keep waiting for the hotkey with no window")
            .append_separator();
        // On macOS typing into other apps and the hotkey both need Accessibility, and the
        // switch lives in System Settings, so the app offers the way there rather than
        // describing where to look.
        #[cfg(target_os = "macos")]
        let builder = builder
            .append_item(
                MENU_PERMISSION,
                "Allow typing into other apps…",
                "Open the macOS Accessibility settings where this app is allowed",
            )
            .append_separator();
        builder
            .append_item(MENU_QUIT, "Quit tinyasr-dictate", "Stop the app completely")
            .build()
    };
    let server_menu = Menu::builder()
        .append_item(MENU_SERVER_START, "Start the server", "Serve the OpenAI-compatible endpoint on this machine")
        .append_item(MENU_SERVER_STOP, "Stop the server", "Stop serving")
        .append_separator()
        .append_item(MENU_SERVER_PORT, "Change the port", "Choose the port the server listens on")
        .append_item(MENU_SERVER_ADDRESS, "Copy the endpoint address", "Put the endpoint on the clipboard")
        .build();
    let help_menu = Menu::builder()
        .append_item(
            MENU_CHECK_UPDATES,
            "Check for updates",
            "Ask the releases page whether a newer version exists, and say so either way",
        )
        .append_separator()
        .append_item(MENU_ABOUT, "About tinyasr-dictate", "Version and licence")
        .build();
    // The interface language, which is a different thing from the language being dictated: a
    // person can read the window in Arabic and dictate in English. Each language is listed in its
    // own words, so it can be found whatever the window is currently showing.
    let mut language_menu_builder = Menu::builder().append_item(
        MENU_LANGUAGE_BASE,
        &t("Follow the computer"),
        &t("Use the language the computer is set to"),
    );
    let interface_languages = patois::LanguageManager::new(env!("CARGO_PKG_NAME")).available();
    for (index, language) in interface_languages.iter().enumerate() {
        language_menu_builder = language_menu_builder.append_item(
            MENU_LANGUAGE_BASE + 1 + index as i32,
            &language.name,
            &language.code,
        );
    }
    let language_menu = language_menu_builder.build();
    let menu_bar = MenuBar::builder()
        .append(file_menu, &t("&File"))
        .append(server_menu, &t("&Server"))
        .append(language_menu, &t("&Interface language"))
        .append(help_menu, &t("&Help"))
        .build();
    frame.set_menu_bar(menu_bar);

    panel.set_sizer(root, true);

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
                    say(
                        &status,
                        &t("Hotkey %s.").replace("%s", &hk.describe()),
                        Priority::Medium,
                    );
                }
                Err(e) => say(
                    &status,
                    &t("%s could not be registered: %s")
                        .replacen("%s", &chord.to_display_string(), 1)
                        .replacen("%s", &e.to_string(), 1),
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
            let follow_value = follow.get_value();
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
                c.auto_language = follow_value;
                c.paragraphs = paragraphs_value;
            });

            let mut notes: Vec<String> = Vec::new();
            match app.apply_hotkey(&saved.hotkey, saved.hotkey_hold) {
                Ok(hk) => {
                    notes.push(if saved.hotkey_hold {
                        t("Hold %s down to talk.").replace("%s", &hk.describe())
                    } else {
                        t("Press %s to start and stop.").replace("%s", &hk.describe())
                    });
                }
                Err(e) => notes.push(t("Hotkey not changed: %s").replace("%s", &e.to_string())),
            }
            let message = notes.join(" ");
            say(&status, &message, Priority::Medium);
            log_box.append_text(&format!("{message}\n"));
        });
    }

    {
        let models_for_toggle = models;
        models.on_toggled(move |event: CheckListBoxEventData| {
            let Some(index) = event.get_selection() else {
                return;
            };
            let checked = event.is_checked().unwrap_or(false);
            let name = models_for_toggle
                .get_string(index as usize)
                .and_then(|row| row.split(' ').next().map(|word| word.to_string()))
                .unwrap_or_else(|| format!("model {}", index + 1));
            let count = (0..models_for_toggle.get_count())
                .filter(|index| models_for_toggle.is_checked(*index))
                .count();
            let note = if checked {
                t("%s checked. %s checked in all.")
                    .replacen("%s", &name, 1)
                    .replacen("%s", &count.to_string(), 1)
            } else {
                t("%s unchecked. %s checked in all.")
                    .replacen("%s", &name, 1)
                    .replacen("%s", &count.to_string(), 1)
            };
            say(&status, &note, Priority::Medium);
            log_box.append_text(&format!("{note}\n"));
        });
    }

    {
        let app = app.clone();
        let download_ui = download_ui.clone();
        install_button.on_click(move |_| {
            let chosen: Vec<String> = (0..models.get_count())
                .filter(|index| models.is_checked(*index))
                .filter_map(|index| models.get_string(index as usize))
                .map(|row| model_id_of(&row))
                .filter(|id| !id.is_empty())
                .collect();
            if chosen.is_empty() {
                say(
                    &status,
                    "Check one or more models in the list first, with the space bar.",
                    Priority::Medium,
                );
                return;
            }
            download_ui.restart();
            say(
                &status,
                &format!(
                    "Getting {}. The download window shows what is happening.",
                    chosen.join(", ")
                ),
                Priority::Medium,
            );
            app.download_models(chosen);
        });
    }

    {
        let app = app.clone();
        let ui = download_ui.clone();
        ui.button.on_click(move |_| {
            if ui.done.get() {
                ui.window.show(false);
                app.clear_download();
                return;
            }
            app.cancel_download();
            say(
                &status,
                "Stopping after the model being downloaded now.",
                Priority::Medium,
            );
        });
    }

    {
        let app = app.clone();
        let ui = transcribe_ui.clone();
        transcribe_button.on_click(move |_| {
            if let Some(path) = ask_for_audio(&frame) {
                ui.restart();
                say(&status, &format!("Transcribing {path}"), Priority::Medium);
                log_box.append_text(&format!("transcribing {path}\n"));
                app.transcribe_file(path);
            }
        });
    }

    {
        let app = app.clone();
        let ui = transcribe_ui.clone();
        ui.button.on_click(move |_| {
            if ui.done.get() {
                ui.window.show(false);
                app.clear_transcribe();
                return;
            }
            app.cancel_transcribe();
            say(&status, "Stopping the file transcription.", Priority::Medium);
        });
    }

    let mut tray_menu = Menu::builder()
        .append_item(TRAY_SHOW, "Show the window", "Bring the window back")
        .append_item(TRAY_TOGGLE, "Start or stop listening", "Same as the hotkey")
        .append_separator()
        .append_item(TRAY_QUIT, "Quit tinyasr-dictate", "Stop the app completely")
        .build();
    let tray = TaskBarIcon::builder()
        .with_icon_type(TaskBarIconType::CustomStatusItem)
        .with_icon(tray_bitmap())
        .with_tooltip(&format!("tinyasr-dictate: {} to dictate", settings.hotkey))
        .build();
    // The tray icon only keeps a bare pointer to this menu: wxWidgets copies items out of it
    // when the menu opens and never takes ownership of it. Dropping the Rust wrapper at the
    // end of this function therefore deleted the wxMenu while the icon still pointed at it,
    // and opening the menu then read freed memory: that was the access violation. The menu is
    // kept for the life of the process, which is exactly how long the icon can ask for it.
    tray.set_popup_menu(&mut tray_menu);
    let _tray_menu_kept_alive = Box::leak(Box::new(tray_menu));
    {
        let app = app.clone();
        tray.on_menu(move |event| match event.get_id() {
            TRAY_SHOW => frame.show(true),
            TRAY_TOGGLE => app.engine.send(Cmd::Toggle),
            TRAY_QUIT => {
                // The tray menu can be opened with the keyboard, and an accidental selection
                // there must not end the app without a word.
                let ask = MessageDialog::builder(
                    &frame,
                    "Quit tinyasr-dictate? It stops listening until you start it again.",
                    "Quit",
                )
                .with_style(MessageDialogStyle::YesNo)
                .build();
                if ask.show_modal() == ID_YES {
                    app.shutdown();
                    std::process::exit(0);
                }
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
                t("Ready. Hold %s down and speak.").replace("%s", &hk.describe())
            } else {
                t("Ready. Press %s and speak.").replace("%s", &hk.describe())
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

    crate::diag::windows_of_this_process(frame.get_handle() as isize);

    {
        let app = app.clone();
        let transcribe_ui = transcribe_ui.clone();
        frame.on_menu(move |event| match event.get_id() {
            // The interface languages take a range of ids, so they are matched before the single
            // ones below.
            id if id >= MENU_LANGUAGE_BASE => {
                let choice = id - MENU_LANGUAGE_BASE;
                if choice == 0 {
                    app.update(|c| c.language_ui = String::new());
                    say(
                        &status,
                        &t("The window will follow the computer's language after a restart."),
                        Priority::Medium,
                    );
                } else {
                    let languages =
                        patois::LanguageManager::new(env!("CARGO_PKG_NAME")).available();
                    match languages.get((choice - 1) as usize) {
                        Some(language) => {
                            app.update(|c| c.language_ui = language.code.clone());
                            say(
                                &status,
                                &t("The window will be in %s after a restart.")
                                    .replace("%s", &language.name),
                                Priority::Medium,
                            );
                        }
                        None => say(
                            &status,
                            &t("That language is not in this build."),
                            Priority::Medium,
                        ),
                    }
                }
            }
            MENU_TRANSCRIBE => {
                if let Some(path) = ask_for_audio(&frame) {
                    transcribe_ui.restart();
                    say(&status, &format!("Transcribing {path}"), Priority::Medium);
                    log_box.append_text(&format!("transcribing {path}\n"));
                    app.transcribe_file(path);
                }
            }
            #[cfg(target_os = "macos")]
            MENU_PERMISSION => {
                crate::macos::open_permission_settings();
                say(
                    &status,
                    "System Settings is open at Privacy and Security, Accessibility. Turn this app on there, then restart it.",
                    Priority::High,
                );
            }
            MENU_HIDE => {
                frame.show(false);
                status.set_label(&format!(
                    "Hidden in the tray icon. {} still starts and stops listening.",
                    app.settings().hotkey
                ));
            }
            MENU_CHECK_UPDATES => {
                say(&status, "Checking for updates", Priority::Medium);
                crate::updater::check(&frame, ship_shape::ui::CheckTrigger::Manual);
            }
            MENU_QUIT => {
                app.shutdown();
                std::process::exit(0);
            }
            MENU_SERVER_START => {
                app.update(|c| c.server_enabled = true);
                match app.apply_server() {
                    Ok(Some(url)) => {
                        status.set_label(&t("Server running at %s").replace("%s", &url))
                    }
                    Ok(None) => status.set_label(&t("The server did not start.")),
                    Err(e) => status.set_label(
                        &t("The server could not start: %s").replace("%s", &e.to_string()),
                    ),
                }
            }
            MENU_SERVER_STOP => {
                app.update(|c| c.server_enabled = false);
                let _ = app.apply_server();
                status.set_label(&t("Server stopped."));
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
                                status.set_label(
                                    &t("Server port set to %s.").replace("%s", &port.to_string()),
                                );
                            }
                            _ => status.set_label(&t("That is not a port number between 1024 and 65535.")),
                        }
                    }
                }
            }
            MENU_SERVER_ADDRESS => match app.server_url() {
                Some(url) => {
                    let copied = crate::inject::copy_to_clipboard(&url);
                    status.set_label(&if copied {
                        t("Copied %s").replace("%s", &url)
                    } else {
                        t("The endpoint is %s").replace("%s", &url)
                    });
                }
                None => status.set_label(&t("The server is not running. Start it from the Server menu.")),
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
            if let Some(state) = app.download_state() {
                if download_ui.pump(&state) {
                    fill_models(&app, &models);
                    let languages = language_entries(&app);
                    language.clear();
                    for entry in &languages {
                        language.append(entry);
                    }
                    if !languages.is_empty() {
                        language.set_selection(0);
                    }
                    let failed = state
                        .lines
                        .iter()
                        .filter(|line| line.starts_with("Failed"))
                        .count();
                    let note = if failed == 0 {
                        "The downloads finished.".to_string()
                    } else {
                        t("%s could not be downloaded. The download window lists them.")
                            .replace("%s", &failed.to_string())
                    };
                    let urgency = if failed == 0 {
                        Priority::Medium
                    } else {
                        Priority::High
                    };
                    say(&status, &note, urgency);
                    log_box.append_text(&format!("{note}\n"));
                }
            }

            if let Some(state) = app.transcribe_state() {
                if transcribe_ui.pump(&state) {
                    let failure = state
                        .lines
                        .iter()
                        .find(|line| line.starts_with("Failed"))
                        .cloned();
                    let note = match (&state.outcome, failure) {
                        (Some(path), _) => {
                            t("The text is in %s").replace("%s", &path.to_string())
                        }
                        (None, Some(error)) => t("The file was not transcribed. %s")
                            .replace("%s", &error.to_string()),
                        (None, None) => "The transcription stopped with no text.".to_string(),
                    };
                    say(&status, &note, Priority::High);
                    log_box.append_text(&format!("{note}\n"));
                }
            }

            let mut spoken = String::new();
            for event in app.engine.poll() {
                match event {
                    Ev::Status(text) => say(&status, &text, Priority::Medium),
                    Ev::Live(text) => {
                        let mut shown = live_shown.borrow_mut();
                        if text.starts_with(shown.as_str()) {
                            let fresh = text[shown.len()..].to_string();
                            if !fresh.is_empty() {
                                live_box.append_text(&fresh);
                                // Only whole new words are spoken, so the screen reader does
                                // not read a half-written word and then read it again.
                                if let Some(cut) = fresh.rfind(' ') {
                                    let words = fresh[..cut].trim();
                                    if !words.is_empty() {
                                        spoken.push_str(words);
                                        spoken.push(' ');
                                    }
                                }
                            }
                        } else {
                            // The recognizer re-decided earlier words; show the new text
                            // without reading it out again.
                            live_box.set_value(&text);
                        }
                        *shown = text;
                    }
                    Ev::Language(name) => {
                        // A marker line, so he can tell where the language changed without it
                        // ever reaching the transcript.
                        live_box.append_text(&format!("\n[{}]\n", catalog::isolate(&name)));
                        log_box.append_text(&format!("language: {name}\n"));
                    }
                    Ev::Listening(now) => {
                        let hotkey_text = app.settings().hotkey;
                        if now {
                            live_box.set_value("");
                            live_shown.borrow_mut().clear();
                            say(&status, "Listening.", Priority::Medium);
                        } else {
                            say(
                                &status,
                                &t("Stopped. %s starts it again.")
                                    .replace("%s", &hotkey_text),
                                Priority::Medium,
                            );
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
            if !spoken.trim().is_empty() {
                announce_with_priority(status, spoken.trim(), Priority::Low);
            }

        });
    }
    timer.start(250, false);
    std::mem::forget(timer);

    frame.show(true);
    frame.centre();

    // The server setting used to be applied only when the window's own control was touched, so an
    // app started with the server switched on had no server until somebody opened the menu: the
    // setting said one thing and the process did another. It is applied here, once, before the
    // window is used, and the outcome is in the log either way.
    // It goes to the log rather than the log box, because a new sentence in the window would be a
    // new string in 73 catalogs and this is not worth one.
    match app.apply_server() {
        Ok(Some(url)) => config::log(&format!("api listening on {url}, from the saved settings")),
        Ok(None) => config::log("api: off in the settings"),
        Err(e) => config::log(&format!("server: {e}")),
    }
    // Quiet check on startup, and the window comes forward if an update just relaunched us.
    crate::updater::after_start(&frame);
}
