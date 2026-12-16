//! Model files: what is on disk, downloading what is missing, and loading one into
//! memory.
//!
//! tinyasr takes model files as bytes, so the app keeps them uncompressed in its own
//! folder: the recognizer (`.tzf`), the Silero voice activity model (`silero_vad.onnx`),
//! and optionally the paragraph model (`tinypar.tpar`). The upstream repository ships
//! all three gzipped, so a download is followed by a gunzip into place.

use crate::catalog;
use crate::config;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tinyasr::{Files, Models};

/// The tinyasr commit the crate is pinned to, so models match the code that reads them.
pub const UPSTREAM: &str = "8b01c3b21473ace649920802c28b4af8032a249e";

pub const VAD_FILE: &str = "silero_vad.onnx";
pub const PARA_FILE: &str = "tinypar.tpar";
/// The language identifier, which is only downloaded when he turns language following on.
pub const LID_FILE: &str = "tinylid.bin";

fn url_for(name: &str) -> String {
    format!("https://raw.githubusercontent.com/dkaraush/tinyasr/{UPSTREAM}/models/{name}.gz")
}

pub struct Store {
    dir: PathBuf,
    /// The models in memory, most recently used last. Two is what following the spoken
    /// language needs; more would only cost memory.
    cache: Mutex<Vec<(String, Arc<Models>)>>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store {
            dir,
            cache: Mutex::new(Vec::new()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn model_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.tzf"))
    }

    pub fn installed(&self, id: &str) -> bool {
        self.model_path(id).is_file() && self.dir.join(VAD_FILE).is_file()
    }

    pub fn installed_languages(&self) -> Vec<&'static catalog::Language> {
        catalog::LANGUAGES
            .iter()
            .filter(|l| self.installed(l.model))
            .collect()
    }

    /// Load a model, reusing it when it is already in memory.
    pub fn get(&self, id: &str, paragraphs: bool) -> Result<Arc<Models>, String> {
        let mut slot = self
            .cache
            .lock()
            .map_err(|_| "the model cache is poisoned".to_string())?;
        if let Some(index) = slot.iter().position(|(cached_id, _)| cached_id == id) {
            // Move it to the end, so the least recently used one is the one let go.
            let entry = slot.remove(index);
            let models = entry.1.clone();
            slot.push(entry);
            return Ok(models);
        }
        let asr = fs::read(self.model_path(id)).map_err(|e| {
            format!(
                "the {id} model is not downloaded yet ({}): {e}",
                self.model_path(id).display()
            )
        })?;
        let vad_path = self.dir.join(VAD_FILE);
        let vad = fs::read(&vad_path).map_err(|e| {
            format!(
                "the voice activity model is missing ({}): {e}",
                vad_path.display()
            )
        })?;
        let mut models = Models::load(Files {
            asr: &asr,
            vad: &vad,
        })
        .map_err(|e| format!("tinyasr could not read the {id} model: {e}"))?;
        if paragraphs {
            if let Ok(para) = fs::read(self.dir.join(PARA_FILE)) {
                if let Err(e) = models.set_para(Some(&para)) {
                    config::log(&format!("paragraph model ignored: {e}"));
                }
            }
        }
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 4);
        models.set_threads(threads);
        let models = Arc::new(models);
        slot.push((id.to_string(), models.clone()));
        while slot.len() > 2 {
            slot.remove(0);
        }
        Ok(models)
    }

    /// Download and install one recognizer, plus the shared models it needs.
    pub fn install(&self, id: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("could not create {}: {e}", self.dir.display()))?;
        if !self.dir.join(VAD_FILE).is_file() {
            self.download_to("silero_vad.onnx", &self.dir.join(VAD_FILE), &mut |_, _| {})?;
        }
        if !self.dir.join(PARA_FILE).is_file() {
            // Optional: a missing paragraph model only costs line breaks.
            if let Err(e) = self.download_to("tinypar.tpar", &self.dir.join(PARA_FILE), &mut |_, _| {}) {
                config::log(&format!("paragraph model not installed: {e}"));
            }
        }
        let target = self.model_path(id);
        self.download_to(&format!("{id}.tzf"), &target, progress)
    }

    /// The language identifier's file, downloaded the first time it is needed.
    pub fn lid_path(&self) -> Result<PathBuf, String> {
        let path = self.dir.join(LID_FILE);
        if !path.is_file() {
            fs::create_dir_all(&self.dir)
                .map_err(|e| format!("could not create {}: {e}", self.dir.display()))?;
            self.download_to("tinylid.bin", &path, &mut |_, _| {})?;
        }
        Ok(path)
    }

    fn download_to(
        &self,
        gz_name: &str,
        target: &Path,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String> {
        let url = url_for(gz_name);
        config::log(&format!("fetching {url}"));
        let expected = expected_bytes(gz_name);
        let gzipped = crate::http::get_bytes(&url, expected, progress)?;
        let mut decoder = flate2::read::GzDecoder::new(std::io::Cursor::new(gzipped));
        let temp = target.with_extension("part");
        {
            let mut file = fs::File::create(&temp)
                .map_err(|e| format!("could not write {}: {e}", temp.display()))?;
            std::io::copy(&mut decoder, &mut file)
                .map_err(|e| format!("the download of {gz_name} broke off: {e}"))?;
            file.flush().ok();
        }
        fs::rename(&temp, target).map_err(|e| format!("could not put {gz_name} in place: {e}"))?;
        Ok(())
    }
}

/// The size the catalog knows, so a progress bar has something to show.
fn expected_bytes(gz_name: &str) -> u64 {
    if let Some(id) = gz_name.strip_suffix(".tzf") {
        return u64::from(catalog::model_size_mib(id)) * 1_048_576;
    }
    0
}

/// Download every model in the catalog. Used by the "download everything" button.
pub fn all_model_ids() -> Vec<&'static str> {
    catalog::MODELS.iter().map(|m| m.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_point_at_the_pinned_commit() {
        let url = url_for("ar.tzf");
        assert!(url.contains(UPSTREAM));
        assert!(url.ends_with("/models/ar.tzf.gz"));
    }

    #[test]
    fn an_empty_folder_reports_nothing_installed() {
        let dir = std::env::temp_dir().join("tinyasr-dictate-test-empty");
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(dir);
        assert!(!store.installed("ar"));
        assert!(store.installed_languages().is_empty());
        assert!(store.get("ar", false).is_err());
    }
}
