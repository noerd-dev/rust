//! Where a YAML entry leads (PHP `LinkResolver`): `route:` navigates,
//! `modalRoute:` opens above the page, `link:` / `url:` leaves for a plain URL.

use serde_json::{Map, Value, json};

/// The link of the YAML entry $config: `{url, modal, newTab}`, `None` when it
/// leads nowhere. `$name` arguments are read from $values; $prefix picks the
/// `newRoute` / `newModalRoute` keys.
pub fn from_yaml(config: &Value, values: &Value, prefix: &str) -> Option<Value> {
    let (modal_key, route_key) = if prefix.is_empty() {
        ("modalRoute".to_owned(), "route".to_owned())
    } else {
        (format!("{prefix}ModalRoute"), format!("{prefix}Route"))
    };
    let arguments = arguments(config.get("arguments").unwrap_or(&Value::Null), values);

    if let Some(name) = config.get(&modal_key).and_then(Value::as_str).filter(|name| !name.is_empty()) {
        let url = crate::routes::url(name, &arguments)?;
        return Some(json!({ "url": url, "modal": true, "newTab": false }));
    }

    if let Some(name) = config.get(&route_key).and_then(Value::as_str).filter(|name| !name.is_empty()) {
        let url = crate::routes::url(name, &arguments)?;
        return Some(json!({ "url": url, "modal": truthy(config.get("modal")), "newTab": truthy(config.get("newTab")) }));
    }

    if prefix.is_empty()
        && let Some(url) = config.get("link").or_else(|| config.get("url")).and_then(Value::as_str)
    {
        let new_tab = match config.get("newTab") {
            Some(value) => truthy(Some(value)),
            None => config.get("external").is_some(),
        };
        return Some(json!({ "url": url, "modal": false, "newTab": new_tab }));
    }

    None
}

/// The YAML `arguments:` with every `$path` value read from $values.
pub fn arguments(arguments: &Value, values: &Value) -> Map<String, Value> {
    let Some(arguments) = arguments.as_object() else {
        return Map::new();
    };

    arguments
        .iter()
        .map(|(key, value)| {
            let resolved = match value.as_str().and_then(|text| text.strip_prefix('$')) {
                Some(path) => data_get(values, path).cloned().unwrap_or(Value::Null),
                None => value.clone(),
            };
            (key.clone(), resolved)
        })
        .collect()
}

/// The value at the dot path $path of $value (PHP `data_get`).
pub fn data_get<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(value, |current, key| match current {
        Value::Object(map) => map.get(key),
        Value::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    })
}

/// Set the dot path $path of $target (PHP `data_set`).
pub fn data_set(target: &mut Map<String, Value>, path: &str, value: Value) {
    match path.split_once('.') {
        None => {
            target.insert(path.to_owned(), value);
        }
        Some((head, rest)) => {
            let entry = target.entry(head.to_owned()).or_insert_with(|| Value::Object(Map::new()));
            if !entry.is_object() {
                *entry = Value::Object(Map::new());
            }
            if let Value::Object(child) = entry {
                data_set(child, rest, value);
            }
        }
    }
}

/// PHP's truthiness of a YAML value.
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0),
        Some(Value::String(text)) => !text.is_empty() && text != "0",
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}
