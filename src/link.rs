//! Where a YAML entry leads (PHP `LinkResolver`): `route:` opens a route — in a modal, on the page or in a new tab
//! as `in:` says —, `url:` leaves for a plain URL.

use serde_json::{Map, Value, json};

pub const IN: [&str; 3] = ["modal", "page", "tab"];

/// The link of the YAML entry $config: `{url, modal, newTab}`, `None` when it leads nowhere. `$path` arguments are
/// read from $values; $default_in is how a route opens without an `in:`.
pub fn from_yaml(config: &Value, values: &Value, default_in: &str) -> Option<Value> {
    let named = config.get("in").and_then(Value::as_str);

    if let Some(name) = config.get("route").and_then(Value::as_str).filter(|name| !name.is_empty()) {
        let url = url(name, &arguments(config.get("arguments").unwrap_or(&Value::Null), values))?;
        return Some(json!({ "url": url, "modal": named.unwrap_or(default_in) == "modal", "newTab": named == Some("tab") }));
    }

    let url = match config.get("url") {
        Some(Value::String(text)) if text.starts_with('$') => data_get(values, &text[1..]).cloned(),
        other => other.cloned(),
    };

    match url {
        Some(Value::String(url)) if !url.is_empty() => Some(json!({ "url": url, "modal": named == Some("modal"), "newTab": named == Some("tab") })),
        _ => None,
    }
}

/// The link of a lookup entry of a list or form (PHP `LinkResolver::ofLookup`).
pub fn of_lookup(entry: &Value, offered: &[String], base: Option<&str>, id: Option<&str>, values: &Value, scope: &Map<String, Value>) -> Option<Value> {
    let lookup = entry.get("lookup").and_then(Value::as_str)?;
    let base = base?;
    if !offered.iter().any(|name| name == lookup) {
        return None;
    }

    let mut resolved = arguments(entry.get("arguments").unwrap_or(&Value::Null), values);
    resolved.insert("lookup".into(), json!(lookup));
    resolved.extend(scope.clone());

    let (route, arguments) = match id {
        None => (format!("{base}.type-lookup"), resolved),
        Some(id) => {
            let mut with_id = Map::new();
            with_id.insert("modelId".into(), json!(id));
            with_id.extend(resolved);
            (format!("{base}.lookup"), with_id)
        }
    };

    from_yaml(&json!({ "route": route, "arguments": arguments, "in": "tab" }), &Value::Null, "modal")
}

/// The path of the route $name with $arguments, `None` when it does not exist or its screen does not open. A route
/// that misses a required parameter falls back to its `.create` sibling.
pub fn url(name: &str, arguments: &Map<String, Value>) -> Option<String> {
    let route = crate::routes::find(name)?;
    let arguments: Map<String, Value> =
        arguments.iter().filter(|(_, value)| !value.is_null() && value.as_str() != Some("")).map(|(key, value)| (key.clone(), value.clone())).collect();

    let missing = route
        .uri
        .split('/')
        .filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
        .any(|parameter| !parameter.ends_with('?') && !arguments.contains_key(parameter));

    if missing {
        let create = match name.rsplit_once('.') {
            Some((base, _)) => format!("{base}.create"),
            None => format!("{name}.create"),
        };
        return if create != name && crate::routes::has(&create) { url(&create, &arguments) } else { None };
    }

    if !crate::screen_access::opens(name) {
        return None;
    }

    crate::routes::url(name, &arguments)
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
