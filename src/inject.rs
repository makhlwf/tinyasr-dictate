//! Getting the text where it is useful: typed into whatever window has focus, or the
//! clipboard.
//!
//! Typing is done with unicode SendInput events, which is what a keyboard would send,
//! so it works in Notepad, browsers, Word and most edit controls. Windows refuses
//! injected input into a window running at a higher integrity level (an elevated
//! program), so every caller gets a plain false back and can fall back to the
//! clipboard instead of pretending it typed something.

/// Short tones, so a blind user hears what happened without a screen reader in the
/// foreground window. The engine names the tones, so this is the engine's enum.
pub use tinyasr_dictate_core::platform::Tone;

#[cfg(windows)]
mod platform {
    use super::Tone;
    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    /// CF_UNICODETEXT. Spelled out to avoid dragging in another feature set for one constant.
    const CF_UNICODETEXT: u32 = 13;

    fn unicode_key(unit: u16, keyup: bool) -> INPUT {
        let mut flags = KEYBD_EVENT_FLAGS(KEYEVENTF_UNICODE.0);
        if keyup {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// Type `text` into the focused control. False means the input did not land.
    pub fn type_text(text: &str) -> bool {
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.is_empty() {
            return true;
        }
        let mut inputs: Vec<INPUT> = Vec::with_capacity(units.len() * 2);
        for unit in units {
            inputs.push(unicode_key(unit, false));
            inputs.push(unicode_key(unit, true));
        }
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        sent as usize == inputs.len()
    }

    pub fn copy_to_clipboard(text: &str) -> bool {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(None).is_err() {
                return false;
            }
            let _ = EmptyClipboard();
            let bytes = wide.len() * std::mem::size_of::<u16>();
            let Ok(block) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
                let _ = CloseClipboard();
                return false;
            };
            let target = GlobalLock(block) as *mut u16;
            if target.is_null() {
                let _ = CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
            let _ = GlobalUnlock(block);
            let stored = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(block.0))).is_ok();
            let _ = CloseClipboard();
            stored
        }
    }

    /// True when this app's own window is what has focus, so there is no other field to type into.
    pub fn foreground_is_ours() -> bool {
        unsafe {
            let window = GetForegroundWindow();
            if window.is_invalid() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, Some(&mut pid));
            pid == GetCurrentProcessId()
        }
    }

    pub fn tone(which: Tone) {
        use windows::Win32::System::Diagnostics::Debug::Beep;
        let (frequency, milliseconds) = match which {
            Tone::Start => (880u32, 90u32),
            Tone::Stop => (520, 110),
            Tone::Error => (300, 320),
        };
        unsafe {
            let _ = Beep(frequency, milliseconds);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Tone;

    /// On Linux the keystrokes go through X11's test extension; macOS has no implementation
    /// yet, so it answers false and the transcript goes to the clipboard.
    #[cfg(target_os = "linux")]
    pub fn type_text(text: &str) -> bool {
        crate::x11::type_text(text)
    }

    #[cfg(target_os = "macos")]
    pub fn type_text(text: &str) -> bool {
        crate::macos::type_text(text)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn type_text(_text: &str) -> bool {
        false
    }

    /// On Linux the focused window's owner is read from the X server, so the transcript is
    /// not typed into our own window.
    #[cfg(target_os = "linux")]
    pub fn foreground_is_ours() -> bool {
        crate::x11::foreground_is_ours()
    }

    /// wxWidgets owns the clipboard on macOS and Linux, so the same text lands where the
    /// user expects it without a second copy of the platform's clipboard rules.
    #[cfg(feature = "gui")]
    pub fn copy_to_clipboard(text: &str) -> bool {
        wxdragon::clipboard::Clipboard::get().set_text(text)
    }

    #[cfg(not(feature = "gui"))]
    pub fn copy_to_clipboard(_text: &str) -> bool {
        false
    }

    #[cfg(target_os = "macos")]
    pub fn foreground_is_ours() -> bool {
        crate::macos::foreground_is_ours()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn foreground_is_ours() -> bool {
        false
    }

    pub fn tone(_which: Tone) {}
}

pub use platform::{copy_to_clipboard, foreground_is_ours, tone, type_text};
