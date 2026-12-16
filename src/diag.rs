//! Diagnostics for the tray icon bug.
//!
//! The app was closing when the Applications key was pressed on the tray icon, with no
//! message and no confirmation. Guessing at the cause twice was enough, so this build
//! writes down what actually happens: every message that reaches the windows, and a file
//! if the process dies of an exception.
//!
//! Everything lands in `%LOCALAPPDATA%\tinyasr-dictate\`:
//! - `messages.log`: window messages, one line each, flushed as they arrive.
//! - `crash.txt`: written by the panic hook or by the unhandled exception filter, with the
//!   exception code and the address it happened at.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

thread_local! {
    /// What to do with a tray menu choice made through our own menu.
    static TRAY_ACTION: RefCell<Option<Rc<dyn Fn(i32)>>> = const { RefCell::new(None) };
    /// The frame's handle, so its messages can be told apart from the icon's.
    static FRAME_HANDLE: RefCell<isize> = const { RefCell::new(0) };
}

/// Where the diagnostics go.
pub fn directory() -> std::path::PathBuf {
    crate::config::data_dir()
}

/// The log stops growing at this size so a diagnostic build cannot fill the disk.
const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;

fn append(file: &str, line: &str) {
    let dir = directory();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(file);
    if file == "messages.log" {
        let too_big = std::fs::metadata(&path)
            .map(|meta| meta.len() > MAX_LOG_BYTES)
            .unwrap_or(false);
        if too_big {
            return;
        }
    }
    if let Ok(mut handle) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(file))
    {
        let _ = writeln!(handle, "{line}");
        let _ = handle.flush();
    }
}

/// Say what happened, in the message log and in the ordinary app log.
pub fn note(text: &str) {
    append("messages.log", &format!("note: {text}"));
    crate::config::log(text);
}

/// A crash file, so a process that dies leaves something behind.
fn write_crash(what: &str, detail: &str) {
    append(
        "crash.txt",
        &format!(
            "{} {what}\n{detail}\n",
            crate::config::stamp()
        ),
    );
}

/// Catch panics and unhandled exceptions. Call once, before any window exists.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let where_at = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown place".to_string());
        write_crash(
            "panic",
            &format!("{where_at}\n{}", info.payload_as_str().unwrap_or("(no text)")),
        );
        previous(info);
    }));

    #[cfg(windows)]
    unsafe {
        windows::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(
            unhandled_exception,
        ));
    }
}

#[cfg(windows)]
unsafe extern "system" fn unhandled_exception(
    info: *const windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    let mut detail = String::from("no details");
    if !info.is_null() {
        let pointers = &*info;
        if !pointers.ExceptionRecord.is_null() {
            let record = &*pointers.ExceptionRecord;
            detail = format!(
                "code {:#010x} at address {:#018x}",
                record.ExceptionCode.0 as u32, record.ExceptionAddress as usize
            );
        }
    }
    write_crash("unhandled exception", &detail);
    // Let Windows do whatever it would have done: this only records.
    0 // EXCEPTION_CONTINUE_SEARCH
}

#[cfg(windows)]
mod watch {
    use super::{append, note, FRAME_HANDLE, TRAY_ACTION};
    use std::ffi::c_void;
    use std::rc::Rc;
    use std::sync::Mutex;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CallWindowProcW, CreatePopupMenu, DefWindowProcW, DestroyMenu, EnumWindows,
        GetClassNameW, GetCursorPos, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
        SetForegroundWindow, SetWindowLongPtrW, TrackPopupMenu, GWLP_WNDPROC, MF_SEPARATOR,
        MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU,
        WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONUP, WM_MENUCOMMAND,
        WM_MENUSELECT, WM_NCDESTROY, WM_QUIT, WM_RBUTTONUP, WM_SYSCOMMAND, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    };

    /// Menu items of our own, so a keyboard-invoked tray menu is ours end to end.
    pub const SHOW: i32 = 9100;
    pub const TOGGLE: i32 = 9101;
    pub const QUIT: i32 = 9102;
    /// Posted to the icon window when our menu has been used.
    const DISPATCH: u32 = WM_APP + 1;
    const WM_NULL_MESSAGE: u32 = 0;

    static ORIGINALS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

    fn class_of(hwnd: HWND) -> String {
        let mut buffer = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buffer) };
        String::from_utf16_lossy(&buffer[..len.max(0) as usize])
    }

    fn title_of(hwnd: HWND) -> String {
        let mut buffer = [0u16; 256];
        let len = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer)
        };
        String::from_utf16_lossy(&buffer[..len.max(0) as usize])
    }

    fn name_of(message: u32) -> &'static str {
        match message {
            WM_CLOSE => "WM_CLOSE",
            WM_DESTROY => "WM_DESTROY",
            WM_NCDESTROY => "WM_NCDESTROY",
            WM_QUIT => "WM_QUIT",
            WM_COMMAND => "WM_COMMAND",
            WM_SYSCOMMAND => "WM_SYSCOMMAND",
            WM_CONTEXTMENU => "WM_CONTEXTMENU",
            WM_RBUTTONUP => "WM_RBUTTONUP",
            WM_LBUTTONUP => "WM_LBUTTONUP",
            WM_KEYDOWN => "WM_KEYDOWN",
            WM_KEYUP => "WM_KEYUP",
            WM_SYSKEYDOWN => "WM_SYSKEYDOWN",
            WM_SYSKEYUP => "WM_SYSKEYUP",
            WM_HOTKEY => "WM_HOTKEY",
            WM_MENUSELECT => "WM_MENUSELECT",
            WM_MENUCOMMAND => "WM_MENUCOMMAND",
            WM_ENDSESSION => "WM_ENDSESSION",
            _ => "",
        }
    }

    /// The frame gets a short list, because it sees thousands of messages a second. The
    /// icon's window gets everything: it is idle until the keyboard touches it.
    /// Messages Windows sends in endless streams: paint, cursor and mouse movement. Logging
    /// them would turn the log into gigabytes of noise and bury the ones that matter.
    fn noise(message: u32) -> bool {
        matches!(
            message,
            0x000F // WM_PAINT
            | 0x0014 // WM_ERASEBKGND
            | 0x0020 // WM_SETCURSOR
            | 0x0024 // WM_GETMINMAXINFO
            | 0x0084 // WM_NCHITTEST
            | 0x0113 // WM_TIMER
            | 0x0121 // WM_ENTERIDLE
            | 0x0200 // WM_MOUSEMOVE
            | 0x00A0 // WM_NCMOUSEMOVE
            | 0x02A2 // WM_NCMOUSELEAVE
            | 0x02A3 // WM_MOUSELEAVE
            | 0x0318 // WM_SYSTIMER
        )
    }

    fn worth_logging(is_frame: bool, message: u32) -> bool {
        if noise(message) {
            return false;
        }
        if !is_frame {
            return true;
        }
        !name_of(message).is_empty()
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let frame = FRAME_HANDLE.with(|handle| *handle.borrow());
        let is_frame = frame == hwnd.0 as isize;
        if worth_logging(is_frame, message) {
            let name = name_of(message);
            append(
                "messages.log",
                &format!(
                    "{} hwnd={:#x} class={} title=\"{}\" msg={} ({}) wparam={:#x} lparam={:#x}",
                    crate::config::stamp(),
                    hwnd.0 as isize,
                    class_of(hwnd),
                    title_of(hwnd),
                    message,
                    if name.is_empty() { "other" } else { name },
                    wparam.0,
                    lparam.0
                ),
            );
        }

        // The keyboard path: the notification area sends this when the menu key is pressed
        // on the icon. Only the icon's own window is ours to answer; every other window keeps
        // its normal behaviour, including the download and transcription windows.
        let is_icon = !is_frame && class_of(hwnd).to_lowercase().contains("taskbar");
        if is_icon && (message == WM_CONTEXTMENU || message == WM_RBUTTONUP) {
            note(&format!(
                "{} on the tray icon window {:#x}; showing our own menu",
                if message == WM_CONTEXTMENU { "WM_CONTEXTMENU" } else { "WM_RBUTTONUP" },
                hwnd.0 as isize
            ));
            show_menu(hwnd);
            return LRESULT(0);
        }
        if message == DISPATCH {
            let id = wparam.0 as i32;
            TRAY_ACTION.with(|action| {
                if let Some(action) = action.borrow().as_ref() {
                    action(id);
                }
            });
            return LRESULT(0);
        }

        let original = ORIGINALS
            .lock()
            .ok()
            .and_then(|pairs| {
                pairs
                    .iter()
                    .find(|(window, _)| *window == hwnd.0 as isize)
                    .map(|(_, proc)| *proc)
            });
        match original {
            Some(original) if original != 0 => {
                let proc: WNDPROC = std::mem::transmute(original);
                CallWindowProcW(Some(proc), hwnd, message, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }

    type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

    /// Our own popup menu, shown where the keyboard asks for it.
    unsafe fn show_menu(hwnd: HWND) {
        note("showing the tray menu ourselves");
        let Ok(menu) = CreatePopupMenu() else {
            note("the tray menu could not be made");
            return;
        };
        let _ = AppendMenuW(menu, MF_STRING, SHOW as usize, windows::core::w!("Show the window"));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            TOGGLE as usize,
            windows::core::w!("Start or stop listening"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, windows::core::PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, QUIT as usize, windows::core::w!("Quit tinyasr-dictate"));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        // Windows wants a message posted after the menu closes, or the next one misbehaves.
        let _ = PostMessageW(hwnd, WM_NULL_MESSAGE, WPARAM(0), LPARAM(0));
        if chosen.0 != 0 {
            note(&format!("tray menu chose {}", chosen.0));
            // Back through the window proc, so the action runs on this thread in order.
            let _ = PostMessageW(hwnd, DISPATCH, WPARAM(chosen.0 as usize), LPARAM(0));
        }
    }

    unsafe extern "system" fn collect(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner != GetCurrentProcessId() {
            return true.into();
        }
        let class = class_of(hwnd);
        let visible = IsWindowVisible(hwnd).as_bool();
        append(
            "messages.log",
            &format!(
                "{} found window {:#x} class={} title=\"{}\" visible={}",
                crate::config::stamp(),
                hwnd.0 as isize,
                class,
                title_of(hwnd),
                visible
            ),
        );
        let previous = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, window_proc as usize as isize);
        if previous != 0 {
            if let Ok(mut pairs) = ORIGINALS.lock() {
                pairs.push((hwnd.0 as isize, previous));
            }
        }
        true.into()
    }

    /// Watch every window this process owns. Call once the frame and the icon exist.
    pub fn windows_of_this_process(frame: isize) {
        FRAME_HANDLE.with(|handle| *handle.borrow_mut() = frame);
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(0));
        }
        note("watching the windows for messages");
    }

    /// What a tray menu choice should do.
    pub fn on_tray_action(action: impl Fn(i32) + 'static) {
        TRAY_ACTION.with(|slot| *slot.borrow_mut() = Some(Rc::new(action)));
    }

    #[allow(dead_code)]
    fn unused(_: *mut c_void) {}
}

#[cfg(windows)]
pub use watch::{on_tray_action, windows_of_this_process, QUIT as TRAY_QUIT_ITEM, SHOW as TRAY_SHOW_ITEM, TOGGLE as TRAY_TOGGLE_ITEM};

#[cfg(not(windows))]
pub fn on_tray_action(_action: impl Fn(i32) + 'static) {}

#[cfg(not(windows))]
pub fn windows_of_this_process(_frame: isize) {}
