//! The `noerd` options of the installation, from the environment
//! (PHP `config/noerd.php`).

use serde_json::{Value, json};

fn flag(key: &str, default: bool) -> bool {
    std::env::var(key).map_or(default, |value| matches!(value.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

fn text(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|value| !value.trim().is_empty()).unwrap_or_else(|| default.to_owned())
}

/// Whether the installation runs several tenants (`noerd.tenants.multiple`).
pub fn tenants_multiple() -> bool {
    flag("NOERD_MULTIPLE_TENANTS", true)
}

/// Whether administrators may create tenants (`noerd.features.new_tenant`).
pub fn new_tenant() -> bool {
    flag("NOERD_FEATURE_NEW_TENANT", true)
}

/// Whether people sign in with a password (`noerd.features.password_login`).
pub fn password_login() -> bool {
    flag("NOERD_FEATURE_PASSWORD_LOGIN", true)
}

/// Whether people sign in with a username instead of an e-mail address.
pub fn username_login() -> bool {
    flag("NOERD_FEATURE_USERNAME_LOGIN", false)
}

pub fn hide_app_bar() -> bool {
    flag("NOERD_HIDE_APP_BAR", false)
}

pub fn navigation_width() -> String {
    text("NOERD_SIDEBAR_NAVIGATION_WIDTH", "17.5rem")
}

pub fn apps_width() -> String {
    text("NOERD_SIDEBAR_APPS_WIDTH", "5rem")
}

pub fn app_version() -> String {
    std::env::var("NOERD_APP_VERSION").unwrap_or_default()
}

/// How a list opens its records: `modal` or `page`.
pub fn open_records() -> String {
    text("NOERD_LIST_OPEN_RECORDS", "modal")
}

/// Which page a list opens a record on: `edit` or `show`.
pub fn open_records_as() -> String {
    text("NOERD_LIST_OPEN_RECORDS_AS", "edit")
}

/// The keyboard shortcut $key (`search_focus`, `new_entry`, `save`, `delete`).
pub fn shortcut(key: &str) -> &'static str {
    match key {
        "search_focus" => "s",
        "new_entry" => "n",
        "save" => "ctrl+enter",
        "delete" => "ctrl+backspace",
        _ => "",
    }
}

/// A shortcut with the badge that shows it (PHP `KeyboardShortcutHelper::parse`).
pub fn shortcut_badge(shortcut: &str, mac: bool) -> Value {
    let lowered = shortcut.to_lowercase();
    let mut parts: Vec<&str> = lowered.split('+').map(str::trim).collect();
    let key = parts.pop().unwrap_or_default();

    let mut badge: Vec<String> = Vec::new();
    if parts.contains(&"ctrl") {
        badge.push(if mac { "⌘" } else { "Ctrl" }.to_owned());
    }
    if parts.contains(&"meta") {
        badge.push(if mac { "⌘" } else { "Win" }.to_owned());
    }
    if parts.contains(&"alt") {
        badge.push(if mac { "⌥" } else { "Alt" }.to_owned());
    }
    if parts.contains(&"shift") {
        badge.push("⇧".to_owned());
    }
    badge.push(
        match key {
            "enter" => "↵",
            "backspace" => "⌫",
            "delete" => "⌦",
            "escape" => "⎋",
            "tab" => "⇥",
            other => other,
        }
        .to_owned(),
    );

    json!({ "shortcut": shortcut, "badge": badge.join("+") })
}

/// A boolean option by its config key, as navigation YAML names it (`config: noerd.tenants.multiple`).
pub fn enabled(key: &str) -> bool {
    match key {
        "noerd.tenants.multiple" => tenants_multiple(),
        "noerd.features.new_tenant" => new_tenant(),
        "noerd.features.password_login" => password_login(),
        "noerd.features.username_login" => username_login(),
        other => flag(&format!("NOERD_{}", other.trim_start_matches("noerd.").replace('.', "_").to_uppercase()), false),
    }
}
