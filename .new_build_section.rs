fn build(app: App) {
    let settings = app.settings();
    let palette = theme::Palette::current();
    config::log(&format!(
        "window colours: the {} theme",
        if palette.dark { "dark" } else { "light" }
    ));

    let frame = Frame::builder()
        .with_title("tinyasr-dictate")
        .with_size(Size::new(720, 700))
        .build();
    let panel = Panel::builder(&frame).build();
    theme::paint(&panel, &palette, false);

    // The window is two parts. What the app is doing right now stays where it is, at the top, and
    // everything that is a setting scrolls under it. It used to be one column in a window of a
    // fixed size, with more rows than there were pixels, so wxWidgets squeezed the controls to fit:
    // that is why the labels were cut in half and why four bordered rectangles held nothing.
    let outer = BoxSizer::builder(Orientation::Vertical).build();

    let top = Panel::builder(&panel).build();
    theme::paint(&top, &palette, false);
    let top_sizer = BoxSizer::builder(Orientation::Vertical).build();

    // The platform decides what is possible, so it is said up front rather than discovered
    // when a keystroke goes nowhere.
    #[cfg(target_os = "linux")]
    let ready = t("Ready. %s").replace("%s", crate::x11::session_note());
    #[cfg(target_os = "macos")]
    let ready = t("Ready. %s").replace("%s", crate::macos::permission_note());
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let ready = "Ready. Press the hotkey and speak.".to_string();

    let status = StaticText::builder(&top).with_label(&ready).build();
    theme::paint(&status, &palette, false);
    status.set_accessibility_label(&t("Status"));
    set_live_region(&status);
    top_sizer.add(&status, 0, SizerFlag::Expand | SizerFlag::All, GAP);

    // The one control with weight. Starting and stopping is what this window is for; the hotkey is
    // the other way in, and it is a line of text rather than the only way in.
    let start_button = Button::builder(&top)
        .with_label(&t("Start listening"))
        .with_size(Size::new(-1, 44))
        .build();
    theme::paint(&start_button, &palette, false);
    start_button.set_accessibility_label(&t("Start listening"));
    top_sizer.add(
        &start_button,
        0,
        SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
        GAP,
    );

    let hotkey_line = StaticText::builder(&top)
        .with_label(&t("Hotkey %s.").replace("%s", &settings.hotkey))
        .build();
    theme::paint(&hotkey_line, &palette, false);
    hotkey_line.set_accessibility_label(&t("Hotkey heading"));
    top_sizer.add(
        &hotkey_line,
        0,
        SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
        GAP,
    );

    top.set_sizer(top_sizer, true);
    outer.add(&top, 0, SizerFlag::Expand);

    let scrolled = ScrolledWindow::builder(&panel).build();
    theme::paint(&scrolled, &palette, false);
    let content = BoxSizer::builder(Orientation::Vertical).build();

    heading(&scrolled, &content, &t("What it hears, as you speak"), &palette);
    let live_box = TextCtrl::builder(&scrolled)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .with_size(Size::new(-1, 150))
        .build();
    theme::paint(&live_box, &palette, true);
    live_box.set_accessibility_label(&t(
        "What it hears, as you speak. Arrow through it while you dictate.",
    ));
    content.add(
        &live_box,
        1,
        SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
        GAP,
    );
    let live_shown: std::rc::Rc<std::cell::RefCell<String>> =
        std::rc::Rc::new(std::cell::RefCell::new(String::new()));

    heading(&scrolled, &content, &t("Language"), &palette);
    let languages = language_entries(&app);
    let language = Choice::builder(&scrolled)
        .with_choices(languages.clone())
        .with_selection(if languages.is_empty() { None } else { Some(0) })
        .with_size(Size::new(320, -1))
        .build();
    theme::paint(&language, &palette, true);
    language.set_accessibility_label(&t("Language to listen in"));
    content.add(&language, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let models = CheckListBox::builder(&scrolled)
        .with_choices(model_entries(&app))
        .with_size(Size::new(-1, 150))
        .build();
    theme::paint(&models, &palette, true);
    models.set_accessibility_label(&t("Models. Press Space to check the ones to download"));
    content.add(
        &models,
        0,
        SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
        GAP,
    );

    // Two buttons on one row rather than two full-width rows: they are actions on the list above
    // them, and a button does not have to be as wide as the window to be pressable.
    let model_buttons = BoxSizer::builder(Orientation::Horizontal).build();
    let install_button = Button::builder(&scrolled).with_label(&t("Download")).build();
    theme::paint(&install_button, &palette, false);
    // The screen shows one word; the screen reader gets the sentence, because "Download" on its own
    // does not say what will be downloaded.
    install_button.set_accessibility_label(&t("Install the checked models"));
    let transcribe_button = Button::builder(&scrolled)
        .with_label(&t("Transcribe an audio file…"))
        .build();
    theme::paint(&transcribe_button, &palette, false);
    transcribe_button.set_accessibility_label(&t("Transcribe an audio file"));
    model_buttons.add(&install_button, 0, SizerFlag::Right, GAP);
    model_buttons.add(&transcribe_button, 0, SizerFlag::Right, GAP);
    content.add_sizer(&model_buttons, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let download_ui = job_window(&frame, "Downloading models");
    let transcribe_ui = job_window(&frame, "Transcribing an audio file");

    heading(&scrolled, &content, &t("How the hotkey works"), &palette);
    let hotkey = TextCtrl::builder(&scrolled)
        .with_value(&settings.hotkey)
        .with_size(Size::new(220, -1))
        .build();
    theme::paint(&hotkey, &palette, true);
    hotkey.set_accessibility_label(&t("Hotkey, for example control alt space"));
    let shortcut_button = Button::builder(&scrolled)
        .with_label(&t("Change hotkey"))
        .build();
    theme::paint(&shortcut_button, &palette, false);
    shortcut_button.set_accessibility_label(&t("Change hotkey"));
    let hotkey_row = BoxSizer::builder(Orientation::Horizontal).build();
    hotkey_row.add(&hotkey, 0, SizerFlag::Right, GAP);
    hotkey_row.add(&shortcut_button, 0, SizerFlag::Right, GAP);
    content.add_sizer(&hotkey_row, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let mode = Choice::builder(&scrolled)
        // Through t(): these two are the only words on the panel that reached the screen in
        // English whatever the interface language was, which the accessibility tree caught.
        .with_choices(vec![
            t("Press it once to start and once to stop"),
            t("Hold it down to talk and let go to stop"),
        ])
        .with_selection(Some(if settings.hotkey_hold { 1 } else { 0 }))
        .with_size(Size::new(320, -1))
        .build();
    theme::paint(&mode, &palette, true);
    mode.set_accessibility_label(&t("How the hotkey works"));
    content.add(&mode, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let insert = CheckBox::builder(&scrolled)
        .with_label(&t("Type the text into the focused window"))
        .with_value(settings.insert_into_focused)
        .build();
    theme::paint(&insert, &palette, false);
    insert.set_accessibility_label(&t("Type the text into the focused window"));
    content.add(&insert, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let copy = CheckBox::builder(&scrolled)
        .with_label(&t("Also copy it to the clipboard"))
        .with_value(settings.copy_also)
        .build();
    theme::paint(&copy, &palette, false);
    copy.set_accessibility_label(&t("Also copy it to the clipboard"));
    content.add(&copy, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let paragraphs = CheckBox::builder(&scrolled)
        .with_label(&t("Add paragraphs and line breaks"))
        .with_value(settings.paragraphs)
        .build();
    theme::paint(&paragraphs, &palette, false);
    paragraphs.set_accessibility_label(&t("Add paragraphs and line breaks"));
    content.add(&paragraphs, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let follow = CheckBox::builder(&scrolled)
        .with_label(&t("Follow the language being spoken, and switch models when it changes"))
        .with_value(settings.auto_language)
        .build();
    theme::paint(&follow, &palette, false);
    follow.set_accessibility_label(&t("Follow the language being spoken"));
    content.add(&follow, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let sounds = CheckBox::builder(&scrolled)
        .with_label(&t("Play a tone when listening starts and stops"))
        .with_value(settings.sounds)
        .build();
    theme::paint(&sounds, &palette, false);
    sounds.set_accessibility_label(&t("Play a tone when listening starts and stops"));
    content.add(&sounds, 0, SizerFlag::Left | SizerFlag::Right, GAP);

    let apply_button = Button::builder(&scrolled)
        .with_label(&t("Apply settings"))
        .build();
    theme::paint(&apply_button, &palette, false);
    apply_button.set_accessibility_label(&t("Apply settings"));
    content.add(
        &apply_button,
        0,
        SizerFlag::Left | SizerFlag::Right | SizerFlag::Top,
        GAP,
    );

    heading(&scrolled, &content, &t("Log"), &palette);
    let log_box = TextCtrl::builder(&scrolled)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .with_size(Size::new(-1, 110))
        .build();
    theme::paint(&log_box, &palette, true);
    log_box.set_accessibility_label(&t("Log"));
    content.add(
        &log_box,
        0,
        SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
        GAP,
    );

    scrolled.set_sizer(content, true);
    outer.add(&scrolled, 1, SizerFlag::Expand);
    panel.set_sizer(outer, true);
