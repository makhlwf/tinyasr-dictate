//! The tinyasr model files this app can download, and the languages in each.
//!
//! Model files come from the tinyasr repository at the commit the crate is pinned to,
//! gzipped. Names and sizes are the upstream files; the language codes are the ones
//! each model file names (tinyasr matches them case-insensitively and falls back to all
//! of a model's languages when a code is not in it).

pub struct ModelInfo {
    pub id: &'static str,
    pub size_mib: u32,
}

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    pub model: &'static str,
}

pub const MODELS: &[ModelInfo] = &[
    ModelInfo { id: "am", size_mib: 35 },
    ModelInfo { id: "ar", size_mib: 30 },
    ModelInfo { id: "be", size_mib: 35 },
    ModelInfo { id: "bg-sr-hr-bs-sl-mk", size_mib: 35 },
    ModelInfo { id: "bn", size_mib: 34 },
    ModelInfo { id: "el", size_mib: 34 },
    ModelInfo { id: "en-es-it-pt", size_mib: 31 },
    ModelInfo { id: "en-fa", size_mib: 29 },
    ModelInfo { id: "en-km", size_mib: 29 },
    ModelInfo { id: "en-ru-uk", size_mib: 32 },
    ModelInfo { id: "fa", size_mib: 34 },
    ModelInfo { id: "fr-de", size_mib: 31 },
    ModelInfo { id: "gu-bn-pa-si-or-as", size_mib: 37 },
    ModelInfo { id: "he", size_mib: 36 },
    ModelInfo { id: "hi-mr-ur", size_mib: 30 },
    ModelInfo { id: "hu-fi-et", size_mib: 36 },
    ModelInfo { id: "id-ms", size_mib: 30 },
    ModelInfo { id: "ja", size_mib: 37 },
    ModelInfo { id: "ka-hy", size_mib: 35 },
    ModelInfo { id: "kk-ky", size_mib: 36 },
    ModelInfo { id: "ko", size_mib: 36 },
    ModelInfo { id: "ku", size_mib: 35 },
    ModelInfo { id: "lt-lv", size_mib: 35 },
    ModelInfo { id: "mn", size_mib: 35 },
    ModelInfo { id: "my", size_mib: 34 },
    ModelInfo { id: "nl-sv-no-da-is-af", size_mib: 37 },
    ModelInfo { id: "pl-cs-sk", size_mib: 30 },
    ModelInfo { id: "ro-sq", size_mib: 35 },
    ModelInfo { id: "ta-te-kn-ml", size_mib: 37 },
    ModelInfo { id: "tg", size_mib: 35 },
    ModelInfo { id: "th-lo", size_mib: 35 },
    ModelInfo { id: "tk", size_mib: 35 },
    ModelInfo { id: "tr-az", size_mib: 30 },
    ModelInfo { id: "tt-ba", size_mib: 36 },
    ModelInfo { id: "uz", size_mib: 33 },
    ModelInfo { id: "vi", size_mib: 35 },
    ModelInfo { id: "yue", size_mib: 38 },
    ModelInfo { id: "zh", size_mib: 36 },
];

/// The languages a model file covers, as names: "Arabic", or "English, Russian, Ukrainian".
///
/// The id is a set of codes, which is fine for a file name and useless in a menu, so every
/// front-end asks this instead of showing the id. An unknown id comes back as itself rather
/// than as an empty string, so a model added upstream still shows something.
pub fn display_name(model: &str) -> String {
    let names: Vec<&str> = languages_of(model).iter().map(|l| l.name).collect();
    if names.is_empty() {
        return model.to_string();
    }
    let mut seen: Vec<&str> = Vec::new();
    for name in names {
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen.join(", ")
}

pub const LANGUAGES: &[Language] = &[
    Language { code: "am", name: "Amharic", model: "am" },
    Language { code: "ar", name: "Arabic", model: "ar" },
    Language { code: "be", name: "Belarusian", model: "be" },
    Language { code: "bg", name: "Bulgarian", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "sr", name: "Serbian", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "hr", name: "Croatian", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "bs", name: "Bosnian", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "sl", name: "Slovenian", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "mk", name: "Macedonian", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "bn", name: "Bengali", model: "bn" },
    Language { code: "el", name: "Greek", model: "el" },
    Language { code: "en", name: "English", model: "en-es-it-pt" },
    Language { code: "es", name: "Spanish", model: "en-es-it-pt" },
    Language { code: "it", name: "Italian", model: "en-es-it-pt" },
    Language { code: "pt", name: "Portuguese", model: "en-es-it-pt" },
    Language { code: "en", name: "English", model: "en-fa" },
    Language { code: "fa", name: "Persian", model: "en-fa" },
    Language { code: "en", name: "English", model: "en-km" },
    Language { code: "km", name: "Khmer", model: "en-km" },
    Language { code: "en", name: "English", model: "en-ru-uk" },
    Language { code: "ru", name: "Russian", model: "en-ru-uk" },
    Language { code: "uk", name: "Ukrainian", model: "en-ru-uk" },
    Language { code: "fa", name: "Persian", model: "fa" },
    Language { code: "fr", name: "French", model: "fr-de" },
    Language { code: "de", name: "German", model: "fr-de" },
    Language { code: "gu", name: "Gujarati", model: "gu-bn-pa-si-or-as" },
    Language { code: "bn", name: "Bengali", model: "gu-bn-pa-si-or-as" },
    Language { code: "pa", name: "Punjabi", model: "gu-bn-pa-si-or-as" },
    Language { code: "si", name: "Sinhala", model: "gu-bn-pa-si-or-as" },
    Language { code: "or", name: "Odia", model: "gu-bn-pa-si-or-as" },
    Language { code: "as", name: "Assamese", model: "gu-bn-pa-si-or-as" },
    Language { code: "he", name: "Hebrew", model: "he" },
    Language { code: "hi", name: "Hindi", model: "hi-mr-ur" },
    Language { code: "mr", name: "Marathi", model: "hi-mr-ur" },
    Language { code: "ur", name: "Urdu", model: "hi-mr-ur" },
    Language { code: "hu", name: "Hungarian", model: "hu-fi-et" },
    Language { code: "fi", name: "Finnish", model: "hu-fi-et" },
    Language { code: "et", name: "Estonian", model: "hu-fi-et" },
    Language { code: "id", name: "Indonesian", model: "id-ms" },
    Language { code: "ms", name: "Malay", model: "id-ms" },
    Language { code: "ja", name: "Japanese", model: "ja" },
    Language { code: "ka", name: "Georgian", model: "ka-hy" },
    Language { code: "hy", name: "Armenian", model: "ka-hy" },
    Language { code: "kk", name: "Kazakh", model: "kk-ky" },
    Language { code: "ky", name: "Kyrgyz", model: "kk-ky" },
    Language { code: "ko", name: "Korean", model: "ko" },
    Language { code: "ku", name: "Kurmanji", model: "ku" },
    Language { code: "ckb", name: "Sorani", model: "ku" },
    Language { code: "lt", name: "Lithuanian", model: "lt-lv" },
    Language { code: "lv", name: "Latvian", model: "lt-lv" },
    Language { code: "mn", name: "Mongolian", model: "mn" },
    Language { code: "my", name: "Burmese", model: "my" },
    Language { code: "nl", name: "Dutch", model: "nl-sv-no-da-is-af" },
    Language { code: "sv", name: "Swedish", model: "nl-sv-no-da-is-af" },
    Language { code: "no", name: "Norwegian", model: "nl-sv-no-da-is-af" },
    Language { code: "da", name: "Danish", model: "nl-sv-no-da-is-af" },
    Language { code: "is", name: "Icelandic", model: "nl-sv-no-da-is-af" },
    Language { code: "af", name: "Afrikaans", model: "nl-sv-no-da-is-af" },
    Language { code: "pl", name: "Polish", model: "pl-cs-sk" },
    Language { code: "cs", name: "Czech", model: "pl-cs-sk" },
    Language { code: "sk", name: "Slovak", model: "pl-cs-sk" },
    Language { code: "ro", name: "Romanian", model: "ro-sq" },
    Language { code: "sq", name: "Albanian", model: "ro-sq" },
    Language { code: "ta", name: "Tamil", model: "ta-te-kn-ml" },
    Language { code: "te", name: "Telugu", model: "ta-te-kn-ml" },
    Language { code: "kn", name: "Kannada", model: "ta-te-kn-ml" },
    Language { code: "ml", name: "Malayalam", model: "ta-te-kn-ml" },
    Language { code: "tg", name: "Tajik", model: "tg" },
    Language { code: "th", name: "Thai", model: "th-lo" },
    Language { code: "lo", name: "Lao", model: "th-lo" },
    Language { code: "tk", name: "Turkmen", model: "tk" },
    Language { code: "tr", name: "Turkish", model: "tr-az" },
    Language { code: "az", name: "Azerbaijani", model: "tr-az" },
    Language { code: "tt", name: "Tatar", model: "tt-ba" },
    Language { code: "ba", name: "Bashkir", model: "tt-ba" },
    Language { code: "uz", name: "Uzbek (Latin)", model: "uz" },
    Language { code: "uz_cyrillic", name: "Uzbek (Cyrillic)", model: "uz" },
    Language { code: "vi", name: "Vietnamese", model: "vi" },
    Language { code: "yue", name: "Cantonese", model: "yue" },
    Language { code: "zh", name: "Chinese", model: "zh" },
];

/// The languages of one model, in the model's own order.
pub fn languages_of(model: &str) -> Vec<&'static Language> {
    LANGUAGES.iter().filter(|l| l.model == model).collect()
}

/// Models worth choosing when a code appears in more than one, because they are the
/// ones tuned for that language on its own rather than as a companion.
const PREFERRED: &[(&str, &str)] = &[
    ("en", "en-ru-uk"),
    ("fa", "fa"),
    ("bn", "bn"),
    ("sr", "bg-sr-hr-bs-sl-mk"),
];

/// The model a language code belongs to, when it is one we list.
pub fn model_for_code(code: &str) -> Option<&'static str> {
    if let Some((_, model)) = PREFERRED.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)) {
        return Some(model);
    }
    LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(code))
        .map(|l| l.model)
}

pub fn model_size_mib(id: &str) -> u32 {
    MODELS.iter().find(|m| m.id == id).map(|m| m.size_mib).unwrap_or(0)
}
