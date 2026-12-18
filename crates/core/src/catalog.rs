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
    /// The language's English name, for logs and for the settings file.
    pub name: &'static str,
    /// The language's name in its own script, which is what a language list shows: a person
    /// looking for their language recognises "العربية" and not necessarily "Arabic". This is the
    /// one name that is not translated, so the list reads the same in every interface language.
    pub endonym: &'static str,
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
    let names: Vec<&str> = languages_of(model).iter().map(|l| l.endonym).collect();
    if names.is_empty() {
        return model.to_string();
    }
    let mut seen: Vec<&str> = Vec::new();
    for name in names {
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    // Every name is isolated, not just the right-to-left ones: this function does not know which
    // script a name is in, and the isolate costs nothing when the direction already matches.
    seen.iter()
        .map(|name| isolate(name))
        .collect::<Vec<String>>()
        .join(", ")
}

/// The English name of the language a model is named after, which is the one to show when only one
/// language can be shown: "en-es-it-pt" is English first, with three more it can also read.
pub fn primary_name(model: &str) -> String {
    match languages_of(model).first() {
        Some(language) => language.name.to_string(),
        None => model.to_string(),
    }
}

/// The same list of languages as [display_name], but in English.
///
/// A phone whose fonts have no glyphs for a script draws the endonym as empty boxes. That hurts
/// nobody listening, but it looks broken, so the app shows this instead when it cannot draw the
/// name the language calls itself.
pub fn english_name(model: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for language in languages_of(model) {
        if !seen.contains(&language.name) {
            seen.push(language.name);
        }
    }
    if seen.is_empty() {
        return model.to_string();
    }
    seen.iter()
        .map(|name| isolate(name))
        .collect::<Vec<String>>()
        .join(", ")
}

/// The isolate characters that keep a name from reordering the sentence it sits in.
///
/// FIRST STRONG ISOLATE … POP DIRECTIONAL ISOLATE. Without them "العربية, 30 megabytes, not
/// installed" renders with the number in front of the name and the comma on the wrong side,
/// because a right-to-left word flips the direction of everything that follows it. The isolate
/// takes its direction from the name itself, so an Arabic name keeps its own word order and an
/// English name stays left to right. Screen readers ignore both characters.
pub const ISOLATE_START: char = '\u{2068}';
pub const ISOLATE_END: char = '\u{2069}';

/// A name wrapped so it cannot reorder the sentence around it.
pub fn isolate(name: &str) -> String {
    format!("{ISOLATE_START}{name}{ISOLATE_END}")
}

/// The text with every isolate character taken out, for comparing against a plain name.
pub fn without_isolates(text: &str) -> String {
    text.chars()
        .filter(|c| *c != ISOLATE_START && *c != ISOLATE_END && *c != '\u{2066}' && *c != '\u{2067}')
        .collect()
}

pub const LANGUAGES: &[Language] = &[
    Language { code: "am", name: "Amharic", endonym: "አማርኛ", model: "am" },
    Language { code: "ar", name: "Arabic", endonym: "العربية", model: "ar" },
    Language { code: "be", name: "Belarusian", endonym: "Беларуская", model: "be" },
    Language { code: "bg", name: "Bulgarian", endonym: "Български", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "sr", name: "Serbian", endonym: "Српски", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "hr", name: "Croatian", endonym: "Hrvatski", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "bs", name: "Bosnian", endonym: "Bosanski", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "sl", name: "Slovenian", endonym: "Slovenščina", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "mk", name: "Macedonian", endonym: "Македонски", model: "bg-sr-hr-bs-sl-mk" },
    Language { code: "bn", name: "Bengali", endonym: "বাংলা", model: "bn" },
    Language { code: "el", name: "Greek", endonym: "Ελληνικά", model: "el" },
    Language { code: "en", name: "English", endonym: "English", model: "en-es-it-pt" },
    Language { code: "es", name: "Spanish", endonym: "Español", model: "en-es-it-pt" },
    Language { code: "it", name: "Italian", endonym: "Italiano", model: "en-es-it-pt" },
    Language { code: "pt", name: "Portuguese", endonym: "Português", model: "en-es-it-pt" },
    Language { code: "en", name: "English", endonym: "English", model: "en-fa" },
    Language { code: "fa", name: "Persian", endonym: "فارسی", model: "en-fa" },
    Language { code: "en", name: "English", endonym: "English", model: "en-km" },
    Language { code: "km", name: "Khmer", endonym: "ខ្មែរ", model: "en-km" },
    Language { code: "en", name: "English", endonym: "English", model: "en-ru-uk" },
    Language { code: "ru", name: "Russian", endonym: "Русский", model: "en-ru-uk" },
    Language { code: "uk", name: "Ukrainian", endonym: "Українська", model: "en-ru-uk" },
    Language { code: "fa", name: "Persian", endonym: "فارسی", model: "fa" },
    Language { code: "fr", name: "French", endonym: "Français", model: "fr-de" },
    Language { code: "de", name: "German", endonym: "Deutsch", model: "fr-de" },
    Language { code: "gu", name: "Gujarati", endonym: "ગુજરાતી", model: "gu-bn-pa-si-or-as" },
    Language { code: "bn", name: "Bengali", endonym: "বাংলা", model: "gu-bn-pa-si-or-as" },
    Language { code: "pa", name: "Punjabi", endonym: "ਪੰਜਾਬੀ", model: "gu-bn-pa-si-or-as" },
    Language { code: "si", name: "Sinhala", endonym: "සිංහල", model: "gu-bn-pa-si-or-as" },
    Language { code: "or", name: "Odia", endonym: "ଓଡ଼ିଆ", model: "gu-bn-pa-si-or-as" },
    Language { code: "as", name: "Assamese", endonym: "অসমীয়া", model: "gu-bn-pa-si-or-as" },
    Language { code: "he", name: "Hebrew", endonym: "עברית", model: "he" },
    Language { code: "hi", name: "Hindi", endonym: "हिन्दी", model: "hi-mr-ur" },
    Language { code: "mr", name: "Marathi", endonym: "मराठी", model: "hi-mr-ur" },
    Language { code: "ur", name: "Urdu", endonym: "اردو", model: "hi-mr-ur" },
    Language { code: "hu", name: "Hungarian", endonym: "Magyar", model: "hu-fi-et" },
    Language { code: "fi", name: "Finnish", endonym: "Suomi", model: "hu-fi-et" },
    Language { code: "et", name: "Estonian", endonym: "Eesti", model: "hu-fi-et" },
    Language { code: "id", name: "Indonesian", endonym: "Bahasa Indonesia", model: "id-ms" },
    Language { code: "ms", name: "Malay", endonym: "Bahasa Melayu", model: "id-ms" },
    Language { code: "ja", name: "Japanese", endonym: "日本語", model: "ja" },
    Language { code: "ka", name: "Georgian", endonym: "ქართული", model: "ka-hy" },
    Language { code: "hy", name: "Armenian", endonym: "Հայերեն", model: "ka-hy" },
    Language { code: "kk", name: "Kazakh", endonym: "Қазақша", model: "kk-ky" },
    Language { code: "ky", name: "Kyrgyz", endonym: "Кыргызча", model: "kk-ky" },
    Language { code: "ko", name: "Korean", endonym: "한국어", model: "ko" },
    Language { code: "ku", name: "Kurmanji", endonym: "Kurdî", model: "ku" },
    Language { code: "ckb", name: "Sorani", endonym: "کوردی", model: "ku" },
    Language { code: "lt", name: "Lithuanian", endonym: "Lietuvių", model: "lt-lv" },
    Language { code: "lv", name: "Latvian", endonym: "Latviešu", model: "lt-lv" },
    Language { code: "mn", name: "Mongolian", endonym: "Монгол", model: "mn" },
    Language { code: "my", name: "Burmese", endonym: "မြန်မာ", model: "my" },
    Language { code: "nl", name: "Dutch", endonym: "Nederlands", model: "nl-sv-no-da-is-af" },
    Language { code: "sv", name: "Swedish", endonym: "Svenska", model: "nl-sv-no-da-is-af" },
    Language { code: "no", name: "Norwegian", endonym: "Norsk", model: "nl-sv-no-da-is-af" },
    Language { code: "da", name: "Danish", endonym: "Dansk", model: "nl-sv-no-da-is-af" },
    Language { code: "is", name: "Icelandic", endonym: "Íslenska", model: "nl-sv-no-da-is-af" },
    Language { code: "af", name: "Afrikaans", endonym: "Afrikaans", model: "nl-sv-no-da-is-af" },
    Language { code: "pl", name: "Polish", endonym: "Polski", model: "pl-cs-sk" },
    Language { code: "cs", name: "Czech", endonym: "Čeština", model: "pl-cs-sk" },
    Language { code: "sk", name: "Slovak", endonym: "Slovenčina", model: "pl-cs-sk" },
    Language { code: "ro", name: "Romanian", endonym: "Română", model: "ro-sq" },
    Language { code: "sq", name: "Albanian", endonym: "Shqip", model: "ro-sq" },
    Language { code: "ta", name: "Tamil", endonym: "தமிழ்", model: "ta-te-kn-ml" },
    Language { code: "te", name: "Telugu", endonym: "తెలుగు", model: "ta-te-kn-ml" },
    Language { code: "kn", name: "Kannada", endonym: "ಕನ್ನಡ", model: "ta-te-kn-ml" },
    Language { code: "ml", name: "Malayalam", endonym: "മലയാളം", model: "ta-te-kn-ml" },
    Language { code: "tg", name: "Tajik", endonym: "Тоҷикӣ", model: "tg" },
    Language { code: "th", name: "Thai", endonym: "ไทย", model: "th-lo" },
    Language { code: "lo", name: "Lao", endonym: "ລາວ", model: "th-lo" },
    Language { code: "tk", name: "Turkmen", endonym: "Türkmençe", model: "tk" },
    Language { code: "tr", name: "Turkish", endonym: "Türkçe", model: "tr-az" },
    Language { code: "az", name: "Azerbaijani", endonym: "Azərbaycan dili", model: "tr-az" },
    Language { code: "tt", name: "Tatar", endonym: "Татарча", model: "tt-ba" },
    Language { code: "ba", name: "Bashkir", endonym: "Башҡортса", model: "tt-ba" },
    Language { code: "uz", name: "Uzbek (Latin)", endonym: "Oʻzbekcha", model: "uz" },
    Language { code: "uz_cyrillic", name: "Uzbek (Cyrillic)", endonym: "Ўзбекча", model: "uz" },
    Language { code: "vi", name: "Vietnamese", endonym: "Tiếng Việt", model: "vi" },
    Language { code: "yue", name: "Cantonese", endonym: "粵語", model: "yue" },
    Language { code: "zh", name: "Chinese", endonym: "中文", model: "zh" },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every language has to say its own name, because the language list shows that and nothing
    /// else. A missing endonym would show an empty row to a screen reader.
    #[test]
    fn every_language_names_itself() {
        for language in LANGUAGES {
            assert!(
                !language.endonym.trim().is_empty(),
                "{} has no endonym",
                language.code
            );
            // English, Afrikaans and a few others are spelled the same in both, so the check is
            // that the endonym exists, not that it differs.
            assert!(language.endonym.len() < 60, "{} has a suspicious endonym", language.code);
        }
    }

    /// The row for a model names its languages the way those languages are written.
    #[test]
    fn a_model_row_uses_endonyms() {
        assert!(without_isolates(&display_name("ar")).starts_with("العربية"));
        assert!(without_isolates(&display_name("fr-de")).contains("Deutsch"));
        assert!(without_isolates(&display_name("ja")).contains("日本語"));
    }

    /// A name that reads right to left must not drag the size and the commas of the row with it.
    /// This is a rendering property, so the test asserts the characters that carry it: every name
    /// in a row is wrapped, and the isolate is popped again afterwards.
    #[test]
    fn a_name_cannot_reorder_its_sentence() {
        for model in ["ar", "he", "hi-mr-ur", "fr-de", "ja"] {
            let row = display_name(model);
            assert!(
                row.starts_with(ISOLATE_START),
                "{model} does not start with an isolate: {row:?}"
            );
            assert!(row.ends_with(ISOLATE_END), "{model} does not close its isolate: {row:?}");
            let opened = row.matches(ISOLATE_START).count();
            let closed = row.matches(ISOLATE_END).count();
            assert_eq!(opened, closed, "{model} has unbalanced isolates: {row:?}");
            assert_eq!(
                opened,
                without_isolates(&row).split(", ").count(),
                "{model} has a name outside an isolate: {row:?}"
            );
        }
    }
}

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
