//! PHP bracket notation for query strings (`relations[accountId]=9`), the
//! encoding the noerd client speaks.

use serde_json::{Map, Value};

/// Parse a query string into nested values: `a[b]=1&c[]=2` → `{a: {b: "1"}, c: ["2"]}`.
pub fn parse(query: &str) -> Map<String, Value> {
    let mut out = Map::new();

    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        let mut segments = Vec::new();
        let (head, mut rest) = match key.find('[') {
            Some(at) => (key[..at].to_owned(), &key[at..]),
            None => (key.to_string(), ""),
        };
        segments.push(head);
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            segments.push(stripped[..end].to_owned());
            rest = &stripped[end + 1..];
        }

        insert(&mut out, &segments, Value::String(value.into_owned()));
    }

    out
}

fn insert(target: &mut Map<String, Value>, segments: &[String], value: Value) {
    let (first, rest) = segments.split_first().expect("a key has one segment at least");

    if rest.is_empty() {
        target.insert(first.clone(), value);
        return;
    }

    let slot = target.entry(first.clone()).or_insert_with(|| {
        if rest[0].is_empty() { Value::Array(Vec::new()) } else { Value::Object(Map::new()) }
    });

    match slot {
        Value::Array(items) if rest[0].is_empty() => {
            if rest.len() == 1 {
                items.push(value);
            } else {
                let mut nested = Map::new();
                insert(&mut nested, &rest[1..], value);
                items.push(Value::Object(nested));
            }
        }
        Value::Object(map) => insert(map, rest, value),
        other => {
            let mut map = Map::new();
            insert(&mut map, rest, value);
            *other = Value::Object(map);
        }
    }
}

/// Encode values as a query string, the way PHP's `http_build_query` does
/// (booleans as 1/0, nulls left out).
pub fn build(values: &Map<String, Value>) -> String {
    let mut serializer = form_urlencoded::Serializer::new(String::new());

    for (key, value) in values {
        append(&mut serializer, key.clone(), value);
    }

    serializer.finish()
}

fn append(serializer: &mut form_urlencoded::Serializer<'_, String>, key: String, value: &Value) {
    match value {
        Value::Null => {}
        Value::Bool(flag) => {
            serializer.append_pair(&key, if *flag { "1" } else { "0" });
        }
        Value::Number(number) => {
            serializer.append_pair(&key, &number.to_string());
        }
        Value::String(text) => {
            serializer.append_pair(&key, text);
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                append(serializer, format!("{key}[{index}]"), item);
            }
        }
        Value::Object(map) => {
            for (name, item) in map {
                append(serializer, format!("{key}[{name}]"), item);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn it_round_trips_nested_values() {
        let values = json!({"modelId": 4, "relations": {"accountId": 9}, "flag": true});
        let query = build(values.as_object().unwrap());

        assert_eq!(query, "modelId=4&relations%5BaccountId%5D=9&flag=1");
        assert_eq!(
            Value::Object(parse(&query)),
            json!({"modelId": "4", "relations": {"accountId": "9"}, "flag": "1"})
        );
    }

    #[test]
    fn it_parses_lists() {
        assert_eq!(Value::Object(parse("ids[]=1&ids[]=2")), json!({"ids": ["1", "2"]}));
    }
}
