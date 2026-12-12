//! The interface translations: English keys, `resources/lang/{locale}.json`
//! of every package (PHP `__()`), shared with the client as `translations`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value};

static CATALOGUES: LazyLock<RwLock<Vec<(&'static str, &'static str)>>> = LazyLock::new(Default::default);
static MERGED: LazyLock<RwLock<HashMap<String, Arc<Map<String, Value>>>>> = LazyLock::new(Default::default);

/// Add a package's catalogue of $locale (the JSON text of `{locale}.json`).
pub fn add(locale: &'static str, json: &'static str) {
    CATALOGUES.write().expect("translations").push((locale, json));
    MERGED.write().expect("translations").clear();
}

/// Every translation of $locale, the earlier catalogues winning: the core's
/// wording stays when a module brings its own (as in noerd-php).
pub fn catalogue(locale: &str) -> Map<String, Value> {
    merged(locale).as_ref().clone()
}

fn merged(locale: &str) -> Arc<Map<String, Value>> {
    if let Some(catalogue) = MERGED.read().expect("translations").get(locale) {
        return catalogue.clone();
    }

    let mut merged = Map::new();
    for (_, json) in CATALOGUES.read().expect("translations").iter().filter(|(code, _)| *code == locale) {
        if let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(json) {
            for (key, value) in entries {
                merged.entry(key).or_insert(value);
            }
        }
    }

    let merged = Arc::new(merged);
    MERGED.write().expect("translations").insert(locale.to_owned(), merged.clone());
    merged
}

/// $key in $locale, the key itself without a translation.
pub fn translate(locale: &str, key: &str) -> String {
    if locale == "en" || key.is_empty() {
        return key.to_owned();
    }

    merged(locale).get(key).and_then(Value::as_str).map_or_else(|| key.to_owned(), str::to_owned)
}

/// $key in $locale with its `:name` placeholders replaced (`:Name` capitalizes, `:NAME` shouts).
pub fn translate_with(locale: &str, key: &str, replacements: &[(&str, String)]) -> String {
    replace(&translate(locale, key), replacements)
}

/// Replace the `:name` placeholders of $text, the longest names first.
pub fn replace(text: &str, replacements: &[(&str, String)]) -> String {
    let mut sorted: Vec<&(&str, String)> = replacements.iter().collect();
    sorted.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));

    let mut text = text.to_owned();
    for (name, value) in sorted {
        let mut capitalized = name.chars();
        let capitalized_name = capitalized.next().map(|first| first.to_uppercase().collect::<String>() + capitalized.as_str()).unwrap_or_default();
        let mut capitalized_value = value.chars();
        let capitalized_value = capitalized_value.next().map(|first| first.to_uppercase().collect::<String>() + capitalized_value.as_str()).unwrap_or_default();

        text = text
            .replace(&format!(":{}", name.to_uppercase()), &value.to_uppercase())
            .replace(&format!(":{capitalized_name}"), &capitalized_value)
            .replace(&format!(":{name}"), value);
    }

    text
}
