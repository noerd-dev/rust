//! Checks app-configs against `resources/schema/app-configs.json`, the schema every port of noerd shares
//! (PHP `YamlSchemaService`). The messages are the same as in PHP.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use serde_json::{Map, Value};

const SCHEMA: &str = include_str!("../../resources/schema/app-configs.json");

/// The kind of a file by the folder it lies in.
pub const FOLDERS: [(&str, &str); 7] = [
    ("lists", "list"),
    ("details", "detail"),
    ("dialogs", "dialog"),
    ("settings", "settings"),
    ("custom", "custom"),
    ("dashboards", "dashboard"),
    ("collections", "collection"),
];

/// Former names, with the key or value to write instead.
const RENAMED: [(&str, &str); 29] = [
    ("name", "`field`"),
    ("readonly", "`readOnly`"),
    ("routeExists", "`showIfRoute`"),
    ("modalRoute", "`route` (a modal unless `in: page` or `in: tab` says otherwise; `in: modal` in a navigation)"),
    ("newModalRoute", "`newRoute`"),
    ("newTab", "`in: tab`"),
    ("external", "`url` with `in: tab`"),
    ("link", "`url`"),
    ("colspan", "`span`"),
    ("optionsMethod", "`options:` with `picklist:`"),
    ("picklistField", "`options:` with `picklist:`"),
    ("collectionKey", "`options:` with `collection:`"),
    ("displayField", "`options:` with `label:`"),
    ("valueField", "`options:` with `value:`"),
    ("validation", "`min`, `max`, `pattern` or `format`"),
    ("idField", "`arguments:` with `modelId: $field`"),
    ("resourceAction", "`action` or `dialog`"),
    ("runs", "`action` or `dialog`, next to the `route` that runs it"),
    ("showIfConfig", "`showIfFeature`"),
    ("config", "`showIfFeature`"),
    ("superAdmin", "`access: superAdmin`"),
    ("openRecords", "`openRecord.in`"),
    ("openRecordsAs", "`openRecord.as`"),
    ("rowLink", "`openRecord` with `route`"),
    ("navigations", "`entries`"),
    ("dynamic", "`source`"),
    ("style", "`displayMode`"),
    ("titleList", "`listTitle`"),
    ("theme", "`noerd.theme` of config/noerd.php — the installation has one theme"),
];

/// One mistake in a file: where it is (`fields[2].span`) and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Issue {
    pub location: String,
    pub message: String,
}

static EXTENSIONS: LazyLock<RwLock<HashMap<String, Map<String, Value>>>> = LazyLock::new(Default::default);
static DEFINITIONS: LazyLock<RwLock<Option<Map<String, Value>>>> = LazyLock::new(Default::default);

/// Add the keys a module's field types or cells read to a definition (`field`, `column`).
pub fn extend(definition: &str, properties: Map<String, Value>) {
    EXTENSIONS
        .write()
        .expect("schema extensions")
        .entry(definition.to_owned())
        .or_default()
        .extend(properties);
    *DEFINITIONS.write().expect("schema definitions") = None;
}

pub fn kinds() -> Vec<&'static str> {
    FOLDERS
        .iter()
        .map(|(_, kind)| *kind)
        .chain(["navigation", "quick-menu", "dashboard-widgets"])
        .collect()
}

/// The kind of a file below an `app-configs` folder, `None` for a file of another purpose.
pub fn kind_of(relative_path: &str) -> Option<&'static str> {
    let mut segments: Vec<&str> = relative_path.split(['/', '\\']).collect();
    let file = segments.pop().unwrap_or_default();
    let name = file.rsplit_once('.').map_or(file, |(stem, _)| stem);

    if segments.is_empty() {
        return ["quick-menu", "dashboard-widgets"].into_iter().find(|kind| *kind == name);
    }
    if segments.len() == 1 && name == "navigation" {
        return Some("navigation");
    }

    let folder = segments.get(1)?;
    FOLDERS.iter().find(|(name, _)| name == folder).map(|(_, kind)| *kind)
}

/// The schema of one kind of file on its own, the keys of the modules included.
pub fn schema(kind: &str) -> Option<Value> {
    kinds().contains(&kind).then(|| {
        serde_json::json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$ref": format!("#/$defs/{kind}"),
            "$defs": definitions(),
        })
    })
}

/// The issues of a file of the kind $kind.
pub fn validate(kind: &str, config: &Value) -> Vec<Issue> {
    let definitions = definitions();
    let root = if is_empty(config) { &Value::Null } else { config };

    Checker { definitions: &definitions }.check(root, &serde_json::json!({ "$ref": format!("#/$defs/{kind}") }), "")
}

fn definitions() -> Map<String, Value> {
    if let Some(definitions) = DEFINITIONS.read().expect("schema definitions").as_ref() {
        return definitions.clone();
    }

    let schema: Value = serde_json::from_str(SCHEMA).expect("app-configs.json is valid JSON");
    let mut definitions = schema["$defs"].as_object().cloned().unwrap_or_default();

    for (definition, properties) in EXTENSIONS.read().expect("schema extensions").iter() {
        let entry = definitions.entry(definition.clone()).or_insert_with(|| Value::Object(Map::new()));
        if let Some(object) = entry.as_object_mut() {
            let known = object.entry("properties").or_insert_with(|| Value::Object(Map::new()));
            if let Some(known) = known.as_object_mut() {
                known.extend(properties.clone());
            }
        }
    }

    *DEFINITIONS.write().expect("schema definitions") = Some(definitions.clone());

    definitions
}

struct Checker<'a> {
    definitions: &'a Map<String, Value>,
}

impl Checker<'_> {
    fn check(&self, value: &Value, schema: &Value, at: &str) -> Vec<Issue> {
        let schema = match schema.get("$ref").and_then(Value::as_str) {
            Some(reference) => self
                .definitions
                .get(reference.trim_start_matches("#/$defs/"))
                .unwrap_or(&Value::Null),
            None => schema,
        };

        if value.is_null() && at.is_empty() {
            return Vec::new();
        }

        if let Some(alternatives) = schema.get("anyOf").and_then(Value::as_array) {
            return self.check_any(value, alternatives, at);
        }

        if let Some(allowed) = schema.get("enum").and_then(Value::as_array) {
            return if allowed.iter().any(|candidate| strictly_equal(candidate, value)) {
                Vec::new()
            } else {
                let names: Vec<String> = allowed.iter().map(plain).collect();
                vec![issue(at, format!("{} is none of `{}`.", shown(value), names.join("`, `")))]
            };
        }

        if let Some(types) = schema.get("type") {
            let types = types_of(types);
            if !has_type(value, &types) {
                return vec![issue(at, type_message(value, &types))];
            }
        }

        if let Some(items) = schema.get("items") {
            match value {
                Value::Array(entries) => {
                    return entries
                        .iter()
                        .enumerate()
                        .flat_map(|(index, entry)| self.check(entry, items, &format!("{at}[{index}]")))
                        .collect();
                }
                Value::Object(entries) => {
                    return entries
                        .iter()
                        .flat_map(|(key, entry)| self.check(entry, items, &format!("{at}[{key}]")))
                        .collect();
                }
                _ => {}
            }
        }

        if schema.get("properties").is_some() {
            match value {
                Value::Object(entries) => return self.check_properties(entries.iter(), schema, at),
                Value::Array(entries) => {
                    let keys: Vec<String> = (0..entries.len()).map(|index| index.to_string()).collect();
                    return self.check_properties(keys.iter().zip(entries.iter()), schema, at);
                }
                _ => {}
            }
        }

        if let Value::Number(number) = value {
            let number = number.as_f64().unwrap_or_default();
            let minimum = schema.get("minimum").and_then(Value::as_f64);
            let maximum = schema.get("maximum").and_then(Value::as_f64);

            if minimum.is_some_and(|minimum| number < minimum) || maximum.is_some_and(|maximum| number > maximum) {
                return vec![issue(
                    at,
                    format!(
                        "{} is not between {} and {}.",
                        shown(value),
                        schema.get("minimum").map_or("-∞".to_owned(), plain),
                        schema.get("maximum").map_or("∞".to_owned(), plain),
                    ),
                )];
            }
        }

        Vec::new()
    }

    /// The issues of the alternative the value comes closest to.
    fn check_any(&self, value: &Value, alternatives: &[Value], at: &str) -> Vec<Issue> {
        let meant: Vec<&Value> = alternatives
            .iter()
            .filter(|alternative| has_type(value, &alternative.get("type").map(types_of).unwrap_or_default()))
            .collect();

        if meant.is_empty() {
            let mut types = Vec::new();
            for alternative in alternatives {
                types.extend(alternative.get("type").map(types_of).unwrap_or_default());
            }
            return vec![issue(at, type_message(value, &types))];
        }

        let mut closest: Option<Vec<Issue>> = None;
        for alternative in meant {
            let issues = self.check(value, alternative, at);
            if closest.as_ref().is_none_or(|best| issues.len() < best.len()) {
                closest = Some(issues);
            }
        }

        closest.unwrap_or_default()
    }

    fn check_properties<'v>(
        &self,
        entries: impl Iterator<Item = (&'v String, &'v Value)> + Clone,
        schema: &Value,
        at: &str,
    ) -> Vec<Issue> {
        let mut issues = Vec::new();
        let properties = schema["properties"].as_object().cloned().unwrap_or_default();

        for key in schema.get("required").and_then(Value::as_array).into_iter().flatten() {
            let key = plain(key);
            if !entries.clone().any(|(name, _)| *name == key) {
                issues.push(issue(at, format!("The key `{key}` is missing.")));
            }
        }

        let closed = schema.get("additionalProperties") == Some(&Value::Bool(false));

        for (key, entry) in entries {
            let location = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };

            if let Some(property) = properties.get(key) {
                issues.extend(self.check(entry, property, &location));
            } else if closed {
                let known: Vec<&String> = properties.keys().collect();
                issues.push(issue(&location, format!("`{key}` is no key here{}", hint(key, &known))));
            }
        }

        issues
    }
}

fn hint(key: &str, known: &[&String]) -> String {
    if let Some((_, renamed)) = RENAMED.iter().find(|(name, _)| *name == key) {
        return format!(": it is {renamed}.");
    }

    let threshold = (key.chars().count() / 4).max(1);
    let mut closest: Option<(&String, usize)> = None;

    for name in known {
        let distance = levenshtein(&key.to_lowercase(), &name.to_lowercase());
        if distance <= threshold && closest.is_none_or(|(_, best)| distance < best) {
            closest = Some((name, distance));
        }
    }

    closest.map_or_else(|| ".".to_owned(), |(name, _)| format!(": did you mean `{name}`?"))
}

/// Byte-wise like PHP's `levenshtein()`.
fn levenshtein(left: &str, right: &str) -> usize {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let mut previous: Vec<usize> = (0..=right.len()).collect();

    for (i, a) in left.iter().enumerate() {
        let mut current = vec![i + 1; right.len() + 1];
        for (j, b) in right.iter().enumerate() {
            let cost = usize::from(a != b);
            current[j + 1] = (previous[j + 1] + 1).min(current[j] + 1).min(previous[j] + cost);
        }
        previous = current;
    }

    previous[right.len()]
}

/// An empty list and an empty map are one thing in PHP: an empty array.
fn is_empty(value: &Value) -> bool {
    matches!(value, Value::Array(items) if items.is_empty()) || matches!(value, Value::Object(entries) if entries.is_empty())
}

fn types_of(types: &Value) -> Vec<String> {
    match types {
        Value::String(name) => vec![name.clone()],
        Value::Array(names) => names.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

fn has_type(value: &Value, types: &[String]) -> bool {
    types.iter().any(|name| match name.as_str() {
        "string" => value.is_string(),
        "integer" => value.as_number().is_some_and(|number| number.is_i64() || number.is_u64()),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "array" => value.is_array() || is_empty(value),
        "object" => value.is_object() || is_empty(value),
        _ => false,
    })
}

fn type_message(value: &Value, types: &[String]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for name in types {
        let label = match name.as_str() {
            "string" => "a text",
            "integer" => "a whole number",
            "number" => "a number",
            "boolean" => "`true` or `false`",
            "null" => "empty",
            "array" => "a list",
            "object" => "a map",
            _ => continue,
        };
        if !names.contains(&label) {
            names.push(label);
        }
    }

    format!("{} stands where {} is expected.", shown(value), names.join(" or "))
}

fn shown(value: &Value) -> String {
    match value {
        Value::Array(items) if items.is_empty() => "A list".into(),
        Value::Object(entries) if entries.is_empty() => "A list".into(),
        Value::Array(_) => "A list".into(),
        Value::Object(_) => "A map".into(),
        Value::Bool(true) => "`true`".into(),
        Value::Bool(false) => "`false`".into(),
        Value::Null => "An empty value".into(),
        other => format!("`{}`", plain(other)),
    }
}

/// A scalar as PHP casts it to a string.
fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        Value::Number(number) => match number.as_f64() {
            Some(float) if !(number.is_i64() || number.is_u64()) && float.fract() == 0.0 && float.abs() < 1e15 => {
                format!("{float:.0}")
            }
            _ => number.to_string(),
        },
        other => other.to_string(),
    }
}

/// PHP `===` between two decoded JSON values.
fn strictly_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => {
            let a_int = a.is_i64() || a.is_u64();
            let b_int = b.is_i64() || b.is_u64();
            a_int == b_int && a.as_f64() == b.as_f64()
        }
        _ => left == right,
    }
}

fn issue(location: &str, message: String) -> Issue {
    Issue { location: location.to_owned(), message }
}
