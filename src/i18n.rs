//! The interface translations: English keys, `resources/lang/{locale}.json`
//! of every package (PHP `__()`), shared with the client as `translations`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value};

static CATALOGUES: LazyLock<RwLock<Vec<(&'static str, &'static str, &'static str)>>> = LazyLock::new(Default::default);
static MERGED: LazyLock<RwLock<HashMap<String, Arc<Map<String, Value>>>>> = LazyLock::new(Default::default);

/// Add the catalogue of $locale (the JSON text of `{locale}.json`) of the package $package. Packages merge in the
/// order of their names, a later one winning, as noerd-php merges its packages by their Composer names: name the
/// package as its PHP twin is named (`noerd/noerd-php`, `noerd/customers-php`).
pub fn add(package: &'static str, locale: &'static str, json: &'static str) {
    let mut catalogues = CATALOGUES.write().expect("translations");
    catalogues.push((package, locale, json));
    catalogues.sort_by_key(|(package, _, _)| *package);
    MERGED.write().expect("translations").clear();
}

/// Every translation of $locale: the packages' catalogues, then the project's `lang/{locale}.json`, the later
/// winning.
pub fn catalogue(locale: &str) -> Map<String, Value> {
    merged(locale).as_ref().clone()
}

fn merged(locale: &str) -> Arc<Map<String, Value>> {
    if let Some(catalogue) = MERGED.read().expect("translations").get(locale) {
        return catalogue.clone();
    }

    let mut merged = Map::new();
    let project = std::fs::read_to_string(format!("lang/{locale}.json")).ok();
    let catalogues = CATALOGUES.read().expect("translations").clone();
    let texts = catalogues.iter().filter(|(_, code, _)| *code == locale).map(|(_, _, json)| *json).chain(project.as_deref());

    for json in texts {
        if let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(json) {
            merged.extend(entries);
        }
    }

    let merged = Arc::new(merged);
    MERGED.write().expect("translations").insert(locale.to_owned(), merged.clone());
    merged
}

/// The locales the package $package and the project (`lang/*.json`) are translated into.
pub fn locales(package: &str) -> Vec<String> {
    let mut locales: Vec<String> = CATALOGUES.read().expect("translations").iter().filter(|(name, _, _)| *name == package).map(|(_, locale, _)| (*locale).to_owned()).collect();
    for file in std::fs::read_dir("lang").into_iter().flatten().flatten() {
        let path = file.path();
        if path.extension().is_some_and(|extension| extension == "json")
            && let Some(locale) = path.file_stem().and_then(|stem| stem.to_str())
        {
            locales.push(locale.to_owned());
        }
    }
    locales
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
