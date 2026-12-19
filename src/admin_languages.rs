//! The languages the admin panel can run in (PHP `AdminLanguages`): English, the translations of the core and those
//! of the project.

use laravel::db::{self, col};
use serde_json::{Value, json};

use crate::setup::languages::CODE_PATTERN;

pub const PICKLIST: &str = "adminLanguages";

/// How a language calls itself, as the ICU data of PHP's `intl` has it.
const NATIVE_NAMES: [(&str, &str); 49] = [
    ("ar", "العربية"),
    ("bg", "Български"),
    ("bs", "Bosanski"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("es", "Español"),
    ("et", "Eesti"),
    ("eu", "Euskara"),
    ("fa", "فارسی"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("ga", "Gaeilge"),
    ("gl", "Galego"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("id", "Indonesia"),
    ("is", "Íslenska"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("lb", "Lëtzebuergesch"),
    ("lt", "Lietuvių"),
    ("lv", "Latviešu"),
    ("mk", "Македонски"),
    ("mt", "Malti"),
    ("nb", "Norsk bokmål"),
    ("nl", "Nederlands"),
    ("nn", "Norsk nynorsk"),
    ("no", "Norsk"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("sq", "Shqip"),
    ("sr", "Српски"),
    ("sv", "Svenska"),
    ("th", "ไทย"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh", "中文"),
];

/// `(code, name)`, sorted by name.
pub fn available() -> Vec<(String, String)> {
    let mut codes = vec!["en".to_owned()];
    for code in crate::i18n::locales("noerd/noerd-php") {
        if CODE_PATTERN.is_match(&code) && !codes.contains(&code) {
            codes.push(code);
        }
    }
    let mut languages: Vec<(String, String)> = codes.into_iter().map(|code| (code.clone(), native_name(&code))).collect();
    languages.sort_by(|(_, a), (_, b)| a.cmp(b));
    languages
}

/// A language without a native name here is called by its code, a regional one by its language and region.
pub fn native_name(code: &str) -> String {
    let (language, region) = code.split_once(['-', '_']).map_or((code, None), |(language, region)| (language, Some(region)));
    let known = NATIVE_NAMES.iter().find(|(known, _)| known.eq_ignore_ascii_case(language)).map(|(_, name)| *name);
    match (known, region) {
        (Some(name), Some(region)) => format!("{name} ({})", region.to_uppercase()),
        (Some(name), None) => name.to_owned(),
        (None, _) => code.to_owned(),
    }
}

/// The available languages plus the codes the tenant holds already.
pub async fn options(tenant_id: i64) -> laravel::Result<Vec<Value>> {
    let mut languages = available();
    for row in crate::table::rows(&db::table("noerd_languages").select(["code", "name"]).filter(col("tenant_id").eq(tenant_id)).order_by("id")).await? {
        let text = |key: &str| row.get(key).map(crate::routes::scalar).unwrap_or_default();
        if !languages.iter().any(|(code, _)| *code == text("code")) {
            languages.push((text("code"), text("name")));
        }
    }
    Ok(rows(&languages))
}

pub fn rows(languages: &[(String, String)]) -> Vec<Value> {
    languages.iter().map(|(code, name)| json!({ "value": code, "label": name })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_called_by_its_own_name() {
        assert_eq!(native_name("fr"), "Français");
        assert_eq!(native_name("de-AT"), "Deutsch (AT)");
        assert_eq!(native_name("xx"), "xx");
    }
}
