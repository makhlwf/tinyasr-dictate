//! The global hotkey.
//!
//! A hotkey has to be registered on a thread that pumps Win32 messages, and it has to
//! keep firing while another program has focus, so it gets a thread of its own with a
//! plain GetMessage loop. The rest of the app never sees the key, only a callback.

use std::fmt;

/// How the hotkey drives listening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Press once to start, press again to stop.
    Toggle,
    /// Hold it down to talk, let go to stop.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

impl Hotkey {
    pub fn describe(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(vk_name(self.vk));
        parts.join("+")
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.describe())
    }
}

fn vk_name(vk: u32) -> &'static str {
    match vk {
        0x20 => "Space",
        0x09 => "Tab",
        0x0D => "Enter",
        0x08 => "Backspace",
        0x2D => "Insert",
        0x2E => "Delete",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x13 => "Pause",
        0x2C => "PrintScreen",
        0x5B => "LeftWin",
        0x5C => "RightWin",
        0x6A => "NumMultiply",
        0x6B => "NumAdd",
        0x6D => "NumMinus",
        0x6F => "NumDivide",
        0xBA => "Semicolon",
        0xBB => "Equals",
        0xBC => "Comma",
        0xBD => "Minus",
        0xBE => "Period",
        0xBF => "Slash",
        0xC0 => "Backtick",
        0xDB => "LeftBracket",
        0xDC => "Backslash",
        0xDD => "RightBracket",
        0xDE => "Quote",
        0x70..=0x87 => "F1",
        _ => "Key",
    }
}

/// Parse "ctrl+alt+space" (any order, any case, spaces allowed) into a hotkey.
///
/// A hotkey needs at least one modifier: a bare key registered globally would take
/// that key away from every other program.
pub fn parse(text: &str) -> Result<Hotkey, String> {
    let mut hk = Hotkey {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
        vk: 0,
    };
    let mut seen_key = false;
    for raw in text.split('+') {
        let part = raw.trim().to_ascii_lowercase();
        if part.is_empty() {
            continue;
        }
        match part.as_str() {
            "ctrl" | "control" => hk.ctrl = true,
            "alt" => hk.alt = true,
            "shift" => hk.shift = true,
            "win" | "super" | "meta" => hk.win = true,
            _ => {
                if seen_key {
                    return Err(format!("only one key can end a hotkey, and both '{part}' and another one are here"));
                }
                hk.vk = vk_for(&part)?;
                seen_key = true;
            }
        }
    }
    if !seen_key {
        return Err("a hotkey needs a key, e.g. ctrl+alt+space".to_string());
    }
    if !(hk.ctrl || hk.alt || hk.shift || hk.win) {
        return Err("a hotkey needs at least one modifier, e.g. ctrl+alt+space".to_string());
    }
    Ok(hk)
}

pub(crate) fn vk_for(part: &str) -> Result<u32, String> {
    let named = match part {
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "enter" | "return" => Some(0x0D),
        "backspace" => Some(0x08),
        "insert" | "ins" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "pause" => Some(0x13),
        "printscreen" | "prtsc" => Some(0x2C),
        "semicolon" => Some(0xBA),
        "equals" | "plus" => Some(0xBB),
        "comma" => Some(0xBC),
        "minus" => Some(0xBD),
        "period" | "dot" => Some(0xBE),
        "slash" => Some(0xBF),
        "backtick" | "grave" => Some(0xC0),
        "leftbracket" => Some(0xDB),
        "backslash" => Some(0xDC),
        "rightbracket" => Some(0xDD),
        "quote" => Some(0xDE),
        _ => None,
    };
    if let Some(vk) = named {
        return Ok(vk);
    }
    if let Some(rest) = part.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Ok(0x70 + n - 1);
            }
        }
    }
    let bytes = part.as_bytes();
    if bytes.len() == 1 {
        let c = bytes[0];
        if c.is_ascii_lowercase() {
            return Ok(c.to_ascii_uppercase() as u32);
        }
        if c.is_ascii_digit() {
            return Ok(c as u32);
        }
        // The shortcut dialog hands back a chord whose key is the character it types.
        let punctuation = match c {
            b';' => Some(0xBA),
            b'=' => Some(0xBB),
            b',' => Some(0xBC),
            b'-' => Some(0xBD),
            b'.' => Some(0xBE),
            b'/' => Some(0xBF),
            b'`' => Some(0xC0),
            b'[' => Some(0xDB),
            b'\\' => Some(0xDC),
            b']' => Some(0xDD),
            b'\'' => Some(0xDE),
            _ => None,
        };
        if let Some(vk) = punctuation {
            return Ok(vk);
        }
    }
    Err(format!("'{part}' is not a key I know; try letters, digits, F1-F24, or names like space or pageup"))
}

#[cfg(windows)]
mod platform {
    use super::Hotkey;
    use std::sync::mpsc::{channel, Sender};
    use std::thread::JoinHandle;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use super::Mode;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
        MOD_SHIFT, MOD_WIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_REMOVE, WM_HOTKEY, WM_QUIT,
    };

    /// True while every key of the hotkey is physically down.
    fn held(hk: &Hotkey) -> bool {
        let down = |vk: i32| unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 };
        let mut keys: Vec<i32> = Vec::new();
        if hk.ctrl {
            keys.push(0x11); // VK_CONTROL
        }
        if hk.alt {
            keys.push(0x12); // VK_MENU
        }
        if hk.shift {
            keys.push(0x10); // VK_SHIFT
        }
        let others_held = keys.iter().all(|vk| down(*vk));
        let win_held = !hk.win || down(0x5B) || down(0x5C);
        others_held && win_held && down(hk.vk as i32)
    }
    use windows::Win32::System::Threading::GetCurrentThreadId;

    const HOTKEY_ID: i32 = 0x4D41;

    /// A registered global hotkey, alive until dropped or stopped.
    pub struct Thread {
        thread_id: u32,
        handle: Option<JoinHandle<()>>,
        stop: Option<Sender<()>>,
    }

    impl Thread {
        pub fn start(
            hk: Hotkey,
            mode: Mode,
            on_press: impl Fn() + Send + 'static,
            on_release: impl Fn() + Send + 'static,
        ) -> Result<Thread, String> {
            let (ready_tx, ready_rx) = channel::<Result<u32, String>>();
            let (stop_tx, stop_rx) = channel::<()>();
            let handle = std::thread::Builder::new()
                .name("hotkey".to_string())
                .spawn(move || {
                    let mut mods = 0u32;
                    if hk.ctrl {
                        mods |= MOD_CONTROL.0;
                    }
                    if hk.alt {
                        mods |= MOD_ALT.0;
                    }
                    if hk.shift {
                        mods |= MOD_SHIFT.0;
                    }
                    if hk.win {
                        mods |= MOD_WIN.0;
                    }
                    let registered = unsafe {
                        RegisterHotKey(HWND::default(), HOTKEY_ID, HOT_KEY_MODIFIERS(mods), hk.vk)
                    };
                    if registered.is_err() {
                        let _ = ready_tx.send(Err(format!(
                            "{} is already taken by another program",
                            hk.describe()
                        )));
                        return;
                    }
                    let thread_id = unsafe { GetCurrentThreadId() };
                    let _ = ready_tx.send(Ok(thread_id));

                    let mut msg = MSG::default();
                    loop {
                        if stop_rx.try_recv().is_ok() {
                            break;
                        }
                        let got = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
                        if got.0 <= 0 {
                            break;
                        }
                        if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                            tinyasr_dictate_core::config::log("hotkey pressed");
                            on_press();
                            if mode == Mode::Hold {
                                while held(&hk) {
                                    std::thread::sleep(std::time::Duration::from_millis(15));
                                }
                                on_release();
                                // The key auto-repeats while it is held; those presses are
                                // already served by the hold that just ended.
                                while unsafe { PeekMessageW(&mut msg, HWND::default(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool() {
                                }
                            }
                        }
                    }
                    unsafe {
                        let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID);
                    }
                })
                .map_err(|e| format!("could not start the hotkey thread: {e}"))?;

            match ready_rx.recv() {
                Ok(Ok(thread_id)) => Ok(Thread {
                    thread_id,
                    handle: Some(handle),
                    stop: Some(stop_tx),
                }),
                Ok(Err(e)) => Err(e),
                Err(_) => Err("the hotkey thread stopped before registering".to_string()),
            }
        }

        pub fn stop(&mut self) {
            if let Some(stop) = self.stop.take() {
                let _ = stop.send(());
            }
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    impl Drop for Thread {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    pub use crate::x11::Thread;
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::Hotkey;

    /// macOS has no implementation yet, and says so rather than failing silently later.
    pub struct Thread;

    impl Thread {
        pub fn start(
            _hk: Hotkey,
            _mode: super::Mode,
            _on_press: impl Fn() + Send + 'static,
            _on_release: impl Fn() + Send + 'static,
        ) -> Result<Thread, String> {
            Err("the global hotkey is not implemented on macOS yet".to_string())
        }

        pub fn stop(&mut self) {}
    }
}

pub use platform::Thread;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_default() {
        let hk = parse("ctrl+alt+space").unwrap();
        assert!(hk.ctrl && hk.alt && !hk.shift && !hk.win);
        assert_eq!(hk.vk, 0x20);
        assert_eq!(hk.describe(), "Ctrl+Alt+Space");
    }

    #[test]
    fn order_and_case_do_not_matter() {
        let a = parse("Alt+CTRL+Space").unwrap();
        let b = parse(" ctrl + alt + space ").unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn letters_digits_and_function_keys() {
        assert_eq!(parse("ctrl+shift+d").unwrap().vk, 'D' as u32);
        assert_eq!(parse("win+7").unwrap().vk, '7' as u32);
        assert_eq!(parse("ctrl+f9").unwrap().vk, 0x78);
        assert_eq!(parse("ctrl+alt+pageup").unwrap().vk, 0x21);
    }

    #[test]
    fn a_hotkey_needs_a_modifier() {
        assert!(parse("space").is_err());
        assert!(parse("ctrl").is_err());
        assert!(parse("ctrl+alt+nonsense").is_err());
        assert!(parse("ctrl+a+b").is_err());
    }
}
