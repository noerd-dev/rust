//! The interface translations (`resources/lang/{locale}.json` of every package),
//! shared with the client as `noerdTranslations`.

use std::sync::{LazyLock, RwLock};

use serde_json::{Map, Value};

use crate::screens::Cx;

pub const LOCALE: &str = "noerd.locale";

static CATALOGUES: LazyLock<RwLock<Vec<(&'static str, &'static str)>>> = LazyLock::new(Default::default);

/// Add a package's translations: `add("de", include_str!("../resources/lang/de.json"))`.
pub fn add(locale: &'static str, json: &'static str) {
    CATALOGUES.write().expect("translations").push((locale, json));
}

/// Every translation of $locale (English needs none: keys are English).
pub fn catalogue(locale: &str) -> Map<String, Value> {
    let mut merged = Map::new();

    for (_, json) in CATALOGUES.read().expect("translations").iter().filter(|(code, _)| *code == locale) {
        if let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(json) {
            merged.extend(entries);
        }
    }

    merged
}

pub fn locale(session: &laravel::session::Session) -> String {
    session.get::<String>(LOCALE).unwrap_or_else(|| "en".to_owned())
}

/// $key in the reader's language.
pub fn translate(cx: &Cx, key: &str) -> String {
    translate_in(&locale(&cx.session), key)
}

/// $key in $locale.
pub fn translate_in(locale: &str, key: &str) -> String {
    if locale == "en" {
        return key.to_owned();
    }

    catalogue(locale)
        .get(key)
        .and_then(Value::as_str)
        .map_or_else(|| key.to_owned(), str::to_owned)
}
