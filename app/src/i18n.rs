//! Minimal offline i18n for the GTK UI.
//!
//! Turkish is the source language: catalog keys are the Turkish UI
//! strings themselves (gettext-style msgids), so a missing translation
//! simply falls back to Turkish. Catalogs live in `app/i18n/*.toml` and
//! are embedded at compile time — no runtime files, no network.
//!
//! Placeholders use `{name}` and are substituted by [`trf`]; every
//! translation must keep the same placeholder set as its source string
//! (enforced by a unit test).

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// One selectable UI language.
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
}

/// Supported languages (Turkish first: the source language).
pub const LANGUAGES: &[Language] = &[
    Language { code: "tr", name: "Türkçe" },
    Language { code: "en", name: "English" },
    Language { code: "es", name: "Español" },
    Language { code: "de", name: "Deutsch" },
    Language { code: "fr", name: "Français" },
    Language { code: "ru", name: "Русский" },
];

/// Embedded catalogs: `(locale code, TOML source)`.
const CATALOGS: &[(&str, &str)] = &[
    ("tr", include_str!("../i18n/tr.toml")),
    ("en", include_str!("../i18n/en.toml")),
    ("es", include_str!("../i18n/es.toml")),
    ("de", include_str!("../i18n/de.toml")),
    ("fr", include_str!("../i18n/fr.toml")),
    ("ru", include_str!("../i18n/ru.toml")),
];

/// Language used when the active locale has no entry.
const FALLBACK: &str = "en";

static LOCALE: RwLock<&'static str> = RwLock::new("tr");

fn catalogs() -> &'static HashMap<&'static str, HashMap<String, String>> {
    static PARSED: OnceLock<HashMap<&'static str, HashMap<String, String>>> = OnceLock::new();
    PARSED.get_or_init(|| {
        CATALOGS
            .iter()
            .map(|(code, source)| {
                let catalog: HashMap<String, String> = toml::from_str(source).unwrap_or_default();
                (*code, catalog)
            })
            .collect()
    })
}

/// Activate a language by code; unknown codes are ignored.
pub fn set_locale(code: &str) {
    if let Some(lang) = LANGUAGES.iter().find(|l| l.code == code) {
        *LOCALE.write().expect("locale lock") = lang.code;
    }
}

/// Active language code.
pub fn locale() -> &'static str {
    *LOCALE.read().expect("locale lock")
}

/// Best matching supported language for the system environment.
pub fn system_locale() -> &'static str {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            let code = value.split(['_', '.', '-']).next().unwrap_or("");
            if let Some(lang) = LANGUAGES.iter().find(|l| l.code == code) {
                return lang.code;
            }
        }
    }
    "tr"
}

/// Translate a Turkish source string (msgid) to the active language.
pub fn tr(key: &str) -> String {
    let locale = locale();
    if locale == "tr" {
        // The msgid is already Turkish.
        return key.to_string();
    }
    lookup(locale, key)
        .or_else(|| lookup(FALLBACK, key))
        .unwrap_or_else(|| key.to_string())
}

/// Translate and substitute `{name}` placeholders.
pub fn trf(key: &str, args: &[(&str, &str)]) -> String {
    let mut text = tr(key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

fn lookup(locale: &str, key: &str) -> Option<String> {
    catalogs().get(locale).and_then(|c| c.get(key)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// `{name}` placeholders inside a message.
    fn placeholders(text: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else { break };
            out.insert(after[..end].to_string());
            rest = &after[end + 1..];
        }
        out
    }

    #[test]
    fn catalogs_parse_and_share_keys() {
        let cats = catalogs();
        let reference = cats.get("en").expect("en catalog");
        assert!(!reference.is_empty(), "en kataloğu boş");

        for code in ["es", "de", "fr", "ru"] {
            let cat = cats.get(code).unwrap_or_else(|| panic!("{code} kataloğu"));
            for key in reference.keys() {
                assert!(cat.contains_key(key), "{code}: eksik anahtar {key:?}");
            }
            for key in cat.keys() {
                assert!(reference.contains_key(key), "{code}: fazla anahtar {key:?}");
            }
        }
    }

    #[test]
    fn placeholders_match_the_source() {
        let cats = catalogs();
        let en = cats.get("en").unwrap();
        for code in ["en", "es", "de", "fr", "ru"] {
            let cat = cats.get(code).unwrap();
            for (key, translated) in cat {
                assert_eq!(
                    placeholders(translated),
                    placeholders(key),
                    "{code}: {key:?} yer tutucuları uyuşmuyor"
                );
            }
            if code == "en" {
                assert!(!en.is_empty());
            }
        }
    }

    #[test]
    fn turkish_is_the_identity() {
        assert_eq!(locale(), "tr");
        assert_eq!(tr("Özet"), "Özet");
        assert_eq!(trf("Toplam: {n}", &[("n", "5")]), "Toplam: 5");
    }
}
