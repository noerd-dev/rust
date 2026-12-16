//! YAML read the way the PHP port reads it (Symfony YAML), as JSON values.

use serde_json::{Map, Number, Value};

/// Parse YAML text; an empty document or a scalar at the top is an empty map, like `parseYamlFile()` in PHP.
pub fn parse(text: &str) -> Result<Value, serde_yaml::Error> {
    let parsed: serde_yaml::Value = serde_yaml::from_str(text)?;

    Ok(match to_json(parsed) {
        value @ (Value::Array(_) | Value::Object(_)) => value,
        _ => Value::Object(Map::new()),
    })
}

fn to_json(value: serde_yaml::Value) -> Value {
    match value {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(flag) => Value::Bool(flag),
        serde_yaml::Value::Number(number) => number_of(&number),
        serde_yaml::Value::String(text) => Value::String(text),
        serde_yaml::Value::Sequence(items) => Value::Array(items.into_iter().map(to_json).collect()),
        serde_yaml::Value::Mapping(entries) => Value::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key_of(key), to_json(value)))
                .collect(),
        ),
        serde_yaml::Value::Tagged(tagged) => to_json(tagged.value),
    }
}

fn number_of(number: &serde_yaml::Number) -> Value {
    if let Some(int) = number.as_i64() {
        return Value::Number(int.into());
    }
    if let Some(int) = number.as_u64() {
        return Value::Number(int.into());
    }

    number.as_f64().and_then(Number::from_f64).map_or(Value::Null, Value::Number)
}

fn key_of(key: serde_yaml::Value) -> String {
    match to_json(key) {
        Value::String(text) => text,
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        other => other.to_string(),
    }
}
