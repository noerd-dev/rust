//! On which channels a screen and its entries exist (PHP `ScreenChannels`).

use serde_json::Value;

pub const SCREEN: &str = "screen";
pub const API: &str = "api";
pub const MCP: &str = "mcp";
pub const AGENT: &str = "agent";

pub const NAMES: [&str; 4] = [SCREEN, API, MCP, AGENT];

const ENTRY_KEYS: [&str; 4] = ["actions", "bulkActions", "relations", "lookups"];

/// The channels a file names; an unknown name is an error.
pub fn of(config: &Value, file: &str) -> Result<Vec<&'static str>, String> {
    let unknown = unknown(config);
    if !unknown.is_empty() {
        return Err(format!(
            "{file}: `channels` are {}, not {}.",
            NAMES.join(", "),
            unknown.join(", ")
        ));
    }

    Ok(known(config))
}

pub fn known(config: &Value) -> Vec<&'static str> {
    let named = named(config);
    NAMES.into_iter().filter(|name| named.iter().any(|entry| entry.as_str() == Some(name))).collect()
}

/// A file without its entries (actions, relations, …) that leave the channel out.
pub fn narrow(mut config: Value, channel: &str) -> Value {
    let Some(object) = config.as_object_mut() else {
        return config;
    };

    for key in ENTRY_KEYS {
        if let Some(Value::Array(entries)) = object.get_mut(key) {
            entries.retain(|entry| entry_opens(entry, channel));
        }
    }

    if let Some(Value::Array(lookups)) = object.get_mut("lookups") {
        for entry in lookups.iter_mut() {
            if entry.is_object() {
                *entry = entry.get("lookup").cloned().unwrap_or(Value::Null);
            }
        }
    }

    if let Some(Value::Array(columns)) = object.get_mut("columns") {
        for column in columns.iter_mut() {
            if let Some(Value::Array(actions)) = column.get_mut("actions") {
                actions.retain(|entry| entry_opens(entry, channel));
            }
        }
    }

    config
}

pub fn entry_opens(entry: &Value, channel: &str) -> bool {
    match entry.as_object() {
        Some(object) if object.contains_key("channels") => known(entry).contains(&channel),
        _ => true,
    }
}

fn unknown(config: &Value) -> Vec<String> {
    named(config)
        .into_iter()
        .filter(|name| !name.as_str().is_some_and(|name| NAMES.contains(&name)))
        .map(|name| match name {
            Value::String(text) => format!("['{text}']"),
            Value::Bool(flag) => format!("[{flag}]"),
            Value::Number(number) => format!("[{number}]"),
            Value::Null => "[null]".into(),
            _ => "[array]".into(),
        })
        .collect()
}

fn named(config: &Value) -> Vec<Value> {
    match config.get("channels") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(names)) => names.clone(),
        Some(Value::Object(names)) => names.values().cloned().collect(),
        Some(other) => vec![other.clone()],
    }
}
