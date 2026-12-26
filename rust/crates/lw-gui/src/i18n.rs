//! Interface language. The English text is the key, so a missing translation
//! still shows readable English; a test opens every page in Slovak and fails
//! when a text is missing from the table.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static SLOVAK: AtomicBool = AtomicBool::new(false);

/// `en`, `sk` or `system` (Slovak when the system speaks Slovak).
pub fn select(choice: &str) {
    let slovak = match choice {
        "sk" => true,
        "en" => false,
        _ => system_is_slovak(),
    };
    SLOVAK.store(slovak, Ordering::Relaxed);
}

#[cfg(windows)]
fn system_is_slovak() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: no arguments, only returns a number. The low ten bits are the
    // primary language; 0x1b is LANG_SLOVAK.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x1b }
}

#[cfg(target_os = "macos")]
fn system_is_slovak() -> bool {
    // Apps opened from Finder have no LANG variable.
    lw_engine::quiet("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .is_ok_and(|out| out.stdout.starts_with(b"sk"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_is_slovak() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .is_some_and(|value| value.starts_with("sk"))
}

/// Texts asked for but not found, collected only in tests.
#[cfg(test)]
pub static MISSING: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Translate `text`, or return it unchanged.
pub fn tr(text: &str) -> &str {
    if !SLOVAK.load(Ordering::Relaxed) {
        return text;
    }
    static TABLE: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let found = TABLE
        .get_or_init(|| crate::slovak::TEXTS.iter().copied().collect())
        .get(text)
        .copied();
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

#[cfg(test)]
mod tests {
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
}
