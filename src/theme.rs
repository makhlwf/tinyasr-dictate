//! The colours of every control, in whichever theme the system is in.
//!
//! Setting an appearance is not the same as colouring a window. The app used to force dark, and what
//! that produced was a dark frame with white buttons in it: wxWidgets gives a child control the
//! system default unless it is told otherwise, and every push button in this window was told
//! nothing. So each control is painted here, and the frame follows the system rather than
//! overruling it.
//!
//! On Windows a native control also has to be told which theme to draw itself with. SetBackgroundColour
//! on a themed button does nothing; SetWindowTheme with the Explorer dark theme is what turns the
//! face of a button, a field and a list dark, so the whole window is walked and each child set.

#[cfg(target_os = "windows")]
use tinyasr_dictate_core::config;
use wxdragon::color::Colour;
use wxdragon::ffi;
use wxdragon::prelude::WxWidget;

/// The colours a window is painted with.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    /// Behind the window and behind every control that is not a field.
    pub background: Colour,
    /// Text, on both.
    pub foreground: Colour,
    /// The inside of a text field, a list or a choice: a shade apart from the background, so a field
    /// reads as something you can type in rather than as part of the page.
    pub field: Colour,
}

impl Palette {
    /// The palette for the theme the system is in right now.
    pub fn current() -> Palette {
        let dark = wxdragon::appearance::get_system_appearance()
            .map(|appearance| appearance.is_dark())
            .unwrap_or(false);
        if dark {
            Palette {
                dark,
                background: Colour::new(32, 32, 32, 255),
                foreground: Colour::new(240, 240, 240, 255),
                field: Colour::new(48, 48, 48, 255),
            }
        } else {
            Palette {
                dark,
                background: Colour::new(243, 243, 243, 255),
                foreground: Colour::new(16, 16, 16, 255),
                field: Colour::new(255, 255, 255, 255),
            }
        }
    }
}

impl Palette {
    /// The colour of the one action that matters. Windows blue in the light theme, the lighter
    /// accent the dark theme uses, so the fill carries the same weight in both.
    pub fn accent(&self) -> (u8, u8, u8) {
        if self.dark { (76, 194, 255) } else { (0, 103, 192) }
    }

    /// The text that sits on the accent.
    pub fn on_accent(&self) -> Colour {
        if self.dark {
            Colour::new(0, 0, 0, 255)
        } else {
            Colour::new(255, 255, 255, 255)
        }
    }
}

/// Paint one control: its background and its text. `field` is for the controls whose inside is a
/// different shade from the page.
pub fn paint<T: WxWidget>(control: &T, palette: &Palette, field: bool) {
    let pointer = control.handle_ptr();
    if pointer.is_null() {
        return;
    }
    let background = if field { palette.field } else { palette.background };
    unsafe {
        ffi::wxd_Window_SetBackgroundColor(pointer, background.to_raw());
        ffi::wxd_Window_SetForegroundColor(pointer, palette.foreground.to_raw());
    }
}

/// On Windows, tell every native control in the window which theme to draw with.
///
/// The window is found by its title and then walked, rather than kept as a handle: a wxWidgets window
/// does not hand out its HWND, and a walk costs nothing at startup. What comes back is in the log, so
/// a window that stayed white says why.
#[cfg(target_os = "windows")]
pub fn theme_native_controls(title: &str, dark: bool) {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn EnumChildWindows(
            parent: *mut c_void,
            callback: Option<unsafe extern "system" fn(*mut c_void, isize) -> i32>,
            data: isize,
        ) -> i32;
    }
    #[link(name = "uxtheme")]
    extern "system" {
        fn SetWindowTheme(window: *mut c_void, app: *const u16, id: *const u16) -> i32;
    }

    unsafe extern "system" fn apply(child: *mut c_void, theme: isize) -> i32 {
        SetWindowTheme(child, theme as *const u16, std::ptr::null());
        1
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let wanted = wide(title);
    let theme = wide(if dark { "DarkMode_Explorer" } else { "Explorer" });
    unsafe {
        let root = FindWindowW(std::ptr::null(), wanted.as_ptr());
        if root.is_null() {
            config::log("theme: the window was not found, so its controls keep the system colours");
            return;
        }
        SetWindowTheme(root, theme.as_ptr(), std::ptr::null());
        let count = EnumChildWindows(root, Some(apply), theme.as_ptr() as isize);
        config::log(&format!(
            "theme: {} child control(s) set to {}",
            count,
            if dark { "the dark theme" } else { "the light theme" }
        ));
    }
}

/// Nothing to do on the other platforms: GTK and macOS colour their controls from the appearance.
#[cfg(not(target_os = "windows"))]
pub fn theme_native_controls(_title: &str, _dark: bool) {}
