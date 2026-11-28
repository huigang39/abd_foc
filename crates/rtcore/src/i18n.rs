use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

pub const DEFAULT_LOCALE: &str = "zh-CN";
static ACTIVE: AtomicUsize = AtomicUsize::new(usize::MAX);
static CATALOGS: OnceLock<Vec<Catalog>> = OnceLock::new();

#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    code: String,
    name: String,
    messages: BTreeMap<String, String>,
}

fn catalogs() -> &'static [Catalog] {
    CATALOGS.get_or_init(|| {
        BUNDLED_LOCALES
            .iter()
            .map(|(code, json)| {
                let mut catalog: Catalog =
                    serde_json::from_str(json).expect("Invalid bundled language resource");
                catalog.code = (*code).into();
                catalog
            })
            .collect()
    })
}

pub fn languages() -> Vec<(&'static str, &'static str)> {
    catalogs()
        .iter()
        .map(|catalog| (catalog.code.as_str(), catalog.name.as_str()))
        .collect()
}

pub fn locale() -> &'static str {
    catalogs()
        .get(ACTIVE.load(Ordering::Relaxed))
        .map(|catalog| catalog.code.as_str())
        .unwrap_or(DEFAULT_LOCALE)
}

pub fn set_locale(code: &str) -> bool {
    if let Some(index) = catalogs().iter().position(|catalog| catalog.code == code) {
        ACTIVE.store(index, Ordering::Relaxed);
        true
    } else {
        false
    }
}

pub fn text(key: &'static str) -> &'static str {
    text_for(locale(), key)
}

pub fn text_for(code: &str, key: &'static str) -> &'static str {
    let lookup = |locale: &str| {
        catalogs()
            .iter()
            .find(|catalog| catalog.code == locale)
            .and_then(|catalog| catalog.messages.get(key))
            .map(String::as_str)
    };
    lookup(code)
        .or_else(|| lookup(DEFAULT_LOCALE))
        .unwrap_or(key)
}

pub fn lookup(key: &str) -> Option<&'static str> {
    let find = |code: &str| {
        catalogs()
            .iter()
            .find(|catalog| catalog.code == code)
            .and_then(|catalog| catalog.messages.get(key))
            .map(String::as_str)
    };
    find(locale()).or_else(|| find(DEFAULT_LOCALE))
}

pub fn render(key: &'static str, values: &[(&str, String)]) -> String {
    let template = text(key);
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        let Some(close) = rest[open + 1..].find('}').map(|offset| open + 1 + offset) else {
            output.push_str(&rest[open..]);
            return output;
        };
        let name = &rest[open + 1..close];
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            output.push_str(value);
        } else {
            output.push_str(&rest[open..=close]);
        }
        rest = &rest[close + 1..];
    }
    output.push_str(rest);
    output
}

#[macro_export]
macro_rules! tr {
    ($key:literal) => { $crate::i18n::text($key) };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::render($key, &[$((stringify!($name), $value.to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_locale_uses_default_and_unknown_key_stays_visible() {
        assert_eq!(
            text_for("missing", "nav.project"),
            text_for(DEFAULT_LOCALE, "nav.project")
        );
        assert_eq!(text_for("missing", "missing.key"), "missing.key");
    }

    #[test]
    fn interpolation_does_not_reprocess_user_content() {
        let value = "{unused}".to_owned();
        let output = render(
            "project.saved",
            &[("path", value.clone()), ("unused", "replaced".into())],
        );
        assert!(output.ends_with(&value));
    }
}
