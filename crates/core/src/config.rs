//! Settings, paths and a plain text log.
//!
//! Everything the app remembers lives in one JSON file under the user's local app
//! data, and the log is a plain text file next to it, because a windowed build has
//! no console to print to.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "tinyasr-dictate";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Global hotkey, written as modifiers and a key joined by '+', e.g. "ctrl+alt+space".
    pub hotkey: String,
    /// Hold the hotkey down to talk instead of pressing it once to start and once to stop.
    pub hotkey_hold: bool,
    /// Language code the app listens in, e.g. "ar" or "en".
    pub language: String,
    /// Language of the app's own interface, e.g. "ar" or "de". Empty means follow the system.
    /// This is not the dictation language: a person can read the window in Arabic and dictate
    /// in English, and the two settings stay separate.
    pub language_ui: String,
    /// Type the transcript into the focused window when it is not ours.
    pub insert_into_focused: bool,
    /// Also put the transcript on the clipboard.
    pub copy_also: bool,
    /// Beam width of tinyasr's full-context pass (1 is greedy and fastest).
    pub beam: u32,
    /// Run the OpenAI-compatible server.
    pub server_enabled: bool,
    pub server_port: u16,
    /// Use the tinypar paragraph model when it is downloaded.
    pub paragraphs: bool,
    /// Follow the language being spoken, switching models at sentence ends. Experimental.
    pub auto_language: bool,
    /// Play a short tone when listening starts and stops.
    pub sounds: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: "ctrl+alt+space".to_string(),
            hotkey_hold: false,
            language: "ar".to_string(),
            language_ui: String::new(),
            insert_into_focused: true,
            copy_also: true,
            beam: 4,
            server_enabled: false,
            server_port: 8765,
            paragraphs: true,
            auto_language: false,
            sounds: true,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        data_dir().join("config.json")
    }

    pub fn load() -> Config {
        match fs::read_to_string(Self::path()) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    /// Change only the fields the given JSON mentions, so a phone or a window can send one
    /// switch without having to send the whole settings object back.
    pub fn apply_json(&mut self, patch: &serde_json::Value) -> Result<(), String> {
        let mut merged = serde_json::to_value(&*self)
            .map_err(|e| format!("the settings could not be read: {e}"))?;
        merge_json(&mut merged, patch);
        *self = serde_json::from_value(merged)
            .map_err(|e| format!("that change does not fit the settings: {e}"))?;
        Ok(())
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(text) => {
                if let Err(e) = fs::write(&path, text) {
                    log(&format!("could not save settings: {e}"));
                }
            }
            Err(e) => log(&format!("could not encode settings: {e}")),
        }
    }
}

/// `%LOCALAPPDATA%\tinyasr-dictate`, or a folder beside the executable if that is unset.
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where this app keeps its files. A front-end that knows better than the environment (a
/// phone, where there is no LOCALAPPDATA) says so once, before anything else asks.
pub fn set_data_dir(dir: PathBuf) {
    if let Ok(mut slot) = DATA_DIR.lock() {
        *slot = Some(dir);
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = DATA_DIR.lock().ok().and_then(|slot| slot.clone()) {
        return dir;
    }
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(base).join(APP_NAME);
    }
    if let Ok(base) = std::env::var("APPDATA") {
        return PathBuf::from(base).join(APP_NAME);
    }
    // Linux and the other unices: the user's own data directory, never the folder the binary
    // sits in. That folder is named after the app, so a settings folder beside the binary would
    // have to be a directory with the binary's own name, and the app could never save anything.
    if let Ok(base) = std::env::var("XDG_DATA_HOME") {
        if !base.is_empty() {
            return PathBuf::from(base).join(APP_NAME);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".local").join("share").join(APP_NAME);
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_NAME)
}

fn merge_json(base: &mut serde_json::Value, patch: &serde_json::Value) {
    match (base, patch) {
        (serde_json::Value::Object(base), serde_json::Value::Object(patch)) => {
            for (key, value) in patch {
                match base.get_mut(key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        base.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base, patch) => *base = patch.clone(),
    }
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Append one line to the log file. Never panics: logging must not take the app down.
/// The time as a fixed-width stamp, for log lines that must line up in a file.
pub fn stamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{seconds}.{:03}", SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0))
}

pub fn log(message: &str) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(_guard) = LOG_LOCK.lock() {
        let dir = data_dir();
        let _ = fs::create_dir_all(&dir);
        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("log.txt"))
        {
            let _ = writeln!(file, "{stamp} {message}");
        }
    }
    #[cfg(debug_assertions)]
    eprintln!("{message}");
    // An Android app has no visible stderr: the lines have to go to logcat, where
    // `adb logcat -s tinyasr` shows them, or a failure in the engine is invisible.
    #[cfg(target_os = "android")]
    logcat(message);
}

/// The last `wanted` lines of the log, oldest first, each with the time of day in front of it.
///
/// The log is a file next to the settings, which is fine on a desktop and useless on a phone:
/// a user who cannot get to a file cannot tell anyone what went wrong. This is what the phone
/// shows, and the time is UTC because the engine has no timezone database to consult.
pub fn log_tail(wanted: usize) -> Vec<String> {
    let path = data_dir().join("log.txt");
    match fs::read_to_string(&path) {
        Ok(text) => format_tail(&text, wanted),
        Err(_) => Vec::new(),
    }
}

/// The last `wanted` lines of a log file's text, each with the time of day in front of it.
///
/// Split out from [log_tail] so the arithmetic can be tested without a real log file: a wrong
/// time on every line would be worse than no time at all, because it looks like evidence.
pub fn format_tail(text: &str, wanted: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(wanted);
    lines[start..]
        .iter()
        .map(|line| match line.split_once(' ') {
            Some((stamp, rest))
                if !stamp.is_empty() && stamp.bytes().all(|b| b.is_ascii_digit()) =>
            {
                let seconds: u64 = stamp.parse().unwrap_or(0) % 86_400;
                format!(
                    "{:02}:{:02}:{:02} {rest}",
                    seconds / 3_600,
                    (seconds % 3_600) / 60,
                    seconds % 60
                )
            }
            _ => (*line).to_string(),
        })
        .collect()
}

#[cfg(target_os = "android")]
fn logcat(message: &str) {
    use std::ffi::CString;
    unsafe extern "C" {
        fn __android_log_write(priority: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32;
    }
    const ANDROID_LOG_INFO: i32 = 4;
    let Ok(text) = CString::new(message.replace('\0', " ")) else {
        return;
    };
    let tag = CString::new("tinyasr").unwrap_or_default();
    unsafe {
        let _ = __android_log_write(ANDROID_LOG_INFO, tag.as_ptr(), text.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let cfg = Config::default();
        let text = serde_json::to_string(&cfg).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.hotkey, "ctrl+alt+space");
        assert_eq!(back.server_port, 8765);
        assert!(back.insert_into_focused);
    }

    #[test]
    fn log_tail_keeps_the_last_lines_and_puts_a_time_on_them() {
        let text = "1700000000 first\n1700003661 second\nnot stamped\n";
        assert_eq!(
            format_tail(text, 10),
            vec![
                "22:13:20 first".to_string(),
                "23:14:21 second".to_string(),
                "not stamped".to_string(),
            ]
        );
        // Only the last line asked for, so a long log cannot flood the screen it is shown on.
        assert_eq!(format_tail(text, 1), vec!["not stamped".to_string()]);
        assert!(format_tail("", 5).is_empty());
    }

    #[test]
    fn missing_fields_fall_back() {
        let back: Config = serde_json::from_str(r#"{"hotkey":"ctrl+shift+d"}"#).unwrap();
        assert_eq!(back.hotkey, "ctrl+shift+d");
        assert_eq!(back.beam, 4);
    }
}
