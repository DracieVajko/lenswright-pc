//! Interface language. The English text is the key, so a missing translation
//! still shows readable English. A test opens every page in Slovak and fails
//! when a text is missing; another keeps the other languages complete.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Code, name in its own language, and the primary language number of Windows.
/// English is first: it is the default and needs no table.
pub const LANGUAGES: &[(&str, &str, u16)] = &[
    ("en", "English", 0x09),
    ("cs", "Čeština", 0x05),
    ("de", "Deutsch", 0x07),
    ("es", "Español", 0x0a),
    ("fr", "Français", 0x0c),
    ("it", "Italiano", 0x10),
    ("hu", "Magyar", 0x0e),
    ("pl", "Polski", 0x15),
    ("sk", "Slovenčina", 0x1b),
    ("uk", "Українська", 0x22),
];

/// Position of the current language in [`LANGUAGES`].
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// A code from [`LANGUAGES`], or `system`. Anything unknown is English.
pub fn select(choice: &str) {
    let found = if choice == "system" {
        system_language()
    } else {
        position(choice)
    };
    CURRENT.store(found.unwrap_or(0), Ordering::Relaxed);
}

/// `sk`, `sk-SK` and `sk_SK.UTF-8` all mean Slovak.
fn position(code: &str) -> Option<usize> {
    let code = code.split(['-', '_', '.']).next()?;
    LANGUAGES.iter().position(|(known, ..)| *known == code)
}

#[cfg(windows)]
fn system_language() -> Option<usize> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: no arguments, only returns a number. The low ten bits are the
    // primary language.
    let number = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
    LANGUAGES.iter().position(|(.., known)| *known == number)
}

#[cfg(target_os = "macos")]
fn system_language() -> Option<usize> {
    // Apps opened from Finder have no LANG variable.
    let out = lw_engine::quiet("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    position(String::from_utf8_lossy(&out.stdout).trim())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_language() -> Option<usize> {
    let value = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))?;
    position(&value)
}

/// English text to translation. Slovak lives in the code, the rest in `lang/`.
fn table(language: usize) -> &'static HashMap<String, String> {
    static TABLES: [OnceLock<HashMap<String, String>>; LANGUAGES.len()] =
        [const { OnceLock::new() }; LANGUAGES.len()];
    TABLES[language].get_or_init(|| {
        let file = match LANGUAGES[language].0 {
            "cs" => include_str!("lang/cs.json"),
            "de" => include_str!("lang/de.json"),
            "es" => include_str!("lang/es.json"),
            "fr" => include_str!("lang/fr.json"),
            "it" => include_str!("lang/it.json"),
            "hu" => include_str!("lang/hu.json"),
            "pl" => include_str!("lang/pl.json"),
            "uk" => include_str!("lang/uk.json"),
            "sk" => {
                return crate::slovak::TEXTS
                    .iter()
                    .map(|(en, sk)| ((*en).to_string(), (*sk).to_string()))
                    .collect()
            }
            _ => "{}",
        };
        // A test reads every file, so a broken one never leaves the workshop.
        serde_json::from_str(file).unwrap_or_default()
    })
}

/// Texts asked for but not found, collected only in tests.
#[cfg(test)]
pub static MISSING: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Translate `text`, or return it unchanged.
pub fn tr(text: &str) -> &str {
    let language = CURRENT.load(Ordering::Relaxed);
    if language == 0 {
        return text;
    }
    let found = table(language).get(text).map(String::as_str);
    #[cfg(test)]
    if found.is_none() {
        MISSING.lock().unwrap().insert(text.to_string());
    }
    found.unwrap_or(text)
}

/// Translate a template and fill its `{}` places in order.
pub fn trf(template: &str, values: &[&str]) -> String {
    let mut parts = tr(template).split("{}");
    let mut out = parts.next().unwrap_or("").to_string();
    for (part, value) in parts.zip(values) {
        out.push_str(value);
        out.push_str(part);
    }
    out
}

/// Translate a message of the server. When it has a value inside, such as a
/// reason, the text around it is translated.
pub fn tr_filled(text: &str) -> String {
    let language = CURRENT.load(Ordering::Relaxed);
    if language != 0 && !table(language).contains_key(text) {
        for (template, translated) in table(language) {
            let Some((start, end)) = template.split_once("{}") else {
                continue;
            };
            if start.len() < 20 || end.contains("{}") || text.len() < start.len() + end.len() {
                continue;
            }
            if let Some(value) = text.strip_prefix(start).and_then(|t| t.strip_suffix(end)) {
                return translated.replacen("{}", value, 1);
            }
        }
    }
    tr(text).to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_message_with_a_value_is_translated() {
        let _guard = crate::ui_tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        super::select("sk");
        let text = super::tr_filled("The text model refused the request: no such model");
        super::select("en");
        assert_eq!(text, "Textový model požiadavku odmietol: no such model");
    }

    #[test]
    fn the_table_has_no_duplicates_and_keeps_the_places() {
        let mut seen = std::collections::HashSet::new();
        for (en, sk) in crate::slovak::TEXTS {
            assert!(seen.insert(en), "twice in the table: {en}");
            assert_eq!(
                en.matches("{}").count(),
                sk.matches("{}").count(),
                "places differ: {en}"
            );
        }
    }

    #[test]
    fn every_language_has_every_text() {
        for (index, (code, ..)) in super::LANGUAGES.iter().enumerate().skip(1) {
            let table = super::table(index);
            assert_eq!(table.len(), crate::slovak::TEXTS.len(), "{code}");
            for (en, _) in crate::slovak::TEXTS {
                let text = table.get(*en).unwrap_or_else(|| panic!("{code}: {en}"));
                assert!(!text.trim().is_empty(), "{code}: {en}");
                assert_eq!(
                    en.matches("{}").count(),
                    text.matches("{}").count(),
                    "{code}: places differ: {en}"
                );
            }
        }
    }

    #[test]
    fn codes_are_understood() {
        assert_eq!(super::position("sk_SK.UTF-8"), super::position("sk"));
        assert_eq!(super::position("de-AT"), super::position("de"));
        assert_eq!(super::position("xx"), None);
        assert_eq!(super::LANGUAGES[0].0, "en");
    }
}
