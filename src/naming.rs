//! How noerd names things: components (`customer::customers-list`), Inertia
//! pages (`customer/CustomersList`), form field names bound to the form state
//! (`detailData.name`), plurals of resource keys, and the walk over the
//! fields of a layout (PHP `ComponentNaming`, `PageNames`, `FieldNames`,
//! `LayoutFields`).

use serde_json::{Map, Value};

/// The form state a detail YAML's field names are bound to.
pub const FIELD_ROOT: &str = "detailData";
const FIELD_PREFIX: &str = "detailData.";
const UNBOUND_TYPES: [&str; 2] = ["button", "spacer"];

/// `customer::customers-list` → `customers-list`; also drops a dotted path.
pub fn bare_name(component: &str) -> &str {
    let after = component.rsplit_once("::").map_or(component, |(_, rest)| rest);
    after.rsplit_once('.').map_or(after, |(_, rest)| rest)
}

/// `customer::customer-detail` → `customer-detail`.
pub fn without_namespace(component: &str) -> &str {
    component.split_once("::").map_or(component, |(_, rest)| rest)
}

/// The app folder a component belongs to: its namespace, `noerd` → `setup`.
pub fn owner_app(component: &str) -> Option<String> {
    let (namespace, _) = component.split_once("::")?;
    let namespace = namespace.to_lowercase();
    Some(if namespace == "noerd" { "setup".to_owned() } else { namespace })
}

/// The path of a detail below `details/` (dots are folders).
pub fn detail_sub_path(component: &str) -> String {
    without_namespace(component).replace('.', "/")
}

/// `customers-list` → `CustomersList` (PHP `Str::studly`).
pub fn studly(text: &str) -> String {
    text.split(|c: char| c == '-' || c == '_' || c == ' ' || c == '.')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect()
}

/// `select_customer` → `selectCustomer`.
pub fn camel(text: &str) -> String {
    let studly = studly(text);
    let mut chars = studly.chars();
    chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

/// The Inertia page of a component (`customer::customers-list` → `customer/CustomersList`).
pub fn page_of(component: &str) -> Option<String> {
    let (namespace, _) = component.split_once("::")?;
    let namespace = namespace.to_lowercase();
    (!namespace.is_empty()).then(|| format!("{namespace}/{}", studly(bare_name(component))))
}

/// The English plural of a snake_case word (PHP `Str::plural` for the keys noerd uses).
pub fn plural(word: &str) -> String {
    let (head, last) = match word.rsplit_once('_') {
        Some((head, last)) => (format!("{head}_"), last),
        None => (String::new(), word),
    };
    let irregular = match last {
        "person" => Some("people"),
        "child" => Some("children"),
        "data" | "information" | "media" | "equipment" | "feedback" => Some(last),
        _ => None,
    };
    if let Some(plural) = irregular {
        return format!("{head}{plural}");
    }
    let vowel_before_y = last.len() >= 2 && matches!(last.as_bytes()[last.len() - 2], b'a' | b'e' | b'i' | b'o' | b'u');
    let plural = if last.ends_with('y') && !vowel_before_y {
        format!("{}ies", &last[..last.len() - 1])
    } else if last.ends_with('s') || last.ends_with('x') || last.ends_with('z') || last.ends_with("ch") || last.ends_with("sh") {
        format!("{last}es")
    } else {
        format!("{last}s")
    };
    format!("{head}{plural}")
}

/// `CustomerAddress` / `customer_address` → `customer address` (PHP `Str::snake($x, ' ')`).
pub fn words(snake: &str) -> String {
    snake.replace('_', " ")
}

/// A field name bound to the form state.
pub fn bind(name: &str) -> String {
    if is_bound(name) { name.to_owned() } else { format!("{FIELD_PREFIX}{name}") }
}

/// A bound field name without the form state.
pub fn unbind(name: &str) -> &str {
    name.strip_prefix(FIELD_PREFIX).unwrap_or(name)
}

pub fn is_bound(name: &str) -> bool {
    name.starts_with(FIELD_PREFIX)
}

/// The config with every field name bound (buttons and spacers stay as they are).
pub fn bound(mut config: Value) -> Value {
    if let Some(fields) = config.get_mut("fields").and_then(Value::as_array_mut) {
        map_fields(fields, &mut |field| {
            let ty = field.get("type").and_then(Value::as_str).unwrap_or_default();
            if UNBOUND_TYPES.contains(&ty) {
                return;
            }
            if let Some(Value::String(name)) = field.get("name")
                && !name.is_empty()
            {
                let bound = bind(name);
                field.insert("name".to_owned(), Value::String(bound));
            }
        });
    }
    config
}

/// Visit every field of a layout, descending into blocks.
pub fn walk_fields<'a>(fields: &'a [Value], visitor: &mut dyn FnMut(&'a Map<String, Value>)) {
    for field in fields {
        let Some(map) = field.as_object() else {
            continue;
        };
        if map.get("type").and_then(Value::as_str) == Some("block") {
            if let Some(children) = map.get("fields").and_then(Value::as_array) {
                walk_fields(children, visitor);
            }
            continue;
        }
        visitor(map);
    }
}

/// Change every field of a layout in place, descending into blocks.
pub fn map_fields(fields: &mut [Value], mapper: &mut dyn FnMut(&mut Map<String, Value>)) {
    for field in fields {
        let Some(map) = field.as_object_mut() else {
            continue;
        };
        if map.get("type").and_then(Value::as_str) == Some("block") {
            if let Some(children) = map.get_mut("fields").and_then(Value::as_array_mut) {
                map_fields(children, mapper);
            }
            continue;
        }
        mapper(map);
    }
}

/// Whether a field name is safe to bind (PHP `LayoutFields::isSafeName`).
pub fn is_safe_name(name: &Value) -> bool {
    name.as_str().is_some_and(|name| {
        !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ' ' | '/' | '-'))
    })
}

/// The fields without those whose name is unsafe (PHP `LayoutFields::withoutUnsafeNames`).
pub fn without_unsafe_names(fields: &[Value]) -> Vec<Value> {
    let mut kept = Vec::new();
    for field in fields {
        let Some(map) = field.as_object() else {
            kept.push(field.clone());
            continue;
        };
        if map.get("type").and_then(Value::as_str) == Some("block") {
            let mut block = map.clone();
            let children = map.get("fields").and_then(Value::as_array).map(|children| without_unsafe_names(children)).unwrap_or_default();
            block.insert("fields".to_owned(), Value::Array(children));
            kept.push(Value::Object(block));
            continue;
        }
        if let Some(name) = map.get("name")
            && !is_safe_name(name)
        {
            tracing::warn!(?name, "Field with an unsafe name dropped from a layout");
            continue;
        }
        kept.push(field.clone());
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_pages_and_plurals() {
        assert_eq!(page_of("customer::customers-list").as_deref(), Some("customer/CustomersList"));
        assert_eq!(page_of("noerd::noerd-users-list").as_deref(), Some("noerd/NoerdUsersList"));
        assert_eq!(owner_app("noerd::tenant-detail").as_deref(), Some("setup"));
        assert_eq!(plural("customer_address"), "customer_addresses");
        assert_eq!(plural("noerd_collection_entry"), "noerd_collection_entries");
        assert_eq!(plural("key"), "keys");
        assert_eq!(camel("select_customer"), "selectCustomer");
        assert_eq!(unbind("detailData.name"), "name");
    }
}
