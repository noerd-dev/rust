//! Reading list and form YAMLs: the field names, defaults, visibility rules,
//! scopes and steps a YAML names (PHP `FieldNames`, `LayoutFields`,
//! `LayoutDefaults`, `FieldVisibility`, `StepName`, `OptionSource`,
//! `ResourceLayoutResolver`, `ResourceLayout`, `ResourceList`, `ListGroup`).

use serde_json::{Map, Value, json};

use crate::link::data_get;

fn array(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn string(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// The bound name of a field entry (PHP `FieldNames::of()`).
pub fn field_name(field: &Value) -> Option<&str> {
    let name = string(field.get("field"))?;
    match field.get("type").and_then(Value::as_str) {
        Some("button" | "spacer" | "block") => None,
        _ => Some(name),
    }
}

/// A field a computed-column provider fills (none in the core).
pub fn is_computed(_field: &Value) -> bool {
    false
}

/// Every leaf of $fields, blocks entered (PHP `LayoutFields::walk()`).
pub fn walk<'a>(fields: &'a [Value], visit: &mut dyn FnMut(&'a Value)) {
    for field in fields {
        if !field.is_object() {
            continue;
        }
        if field.get("type").and_then(Value::as_str) == Some("block") {
            walk(array(field.get("fields")), visit);
            continue;
        }
        visit(field);
    }
}

/// $fields with every leaf mapped, blocks entered (PHP `LayoutFields::map()`).
pub fn map_fields(fields: &[Value], mapper: &mut dyn FnMut(Value) -> Value) -> Vec<Value> {
    fields
        .iter()
        .map(|field| {
            if !field.is_object() {
                return field.clone();
            }
            if field.get("type").and_then(Value::as_str) == Some("block") {
                let mut block = field.clone();
                let children = map_fields(array(field.get("fields")), mapper);
                block["fields"] = Value::Array(children);
                return block;
            }
            mapper(field.clone())
        })
        .collect()
}

/// $fields without the leaves $keeps refuses; a block that loses its last field goes with them (PHP `LayoutFields::filter()`).
pub fn filter_fields(fields: &[Value], keeps: &dyn Fn(&Value) -> bool) -> Vec<Value> {
    let mut kept = Vec::new();
    for field in fields {
        if field.get("type").and_then(Value::as_str) == Some("block") {
            let children = array(field.get("fields"));
            let remaining = filter_fields(children, keeps);
            if remaining.is_empty() && !children.is_empty() {
                continue;
            }
            let mut block = field.clone();
            block["fields"] = Value::Array(remaining);
            kept.push(block);
        } else if !field.is_object() || keeps(field) {
            kept.push(field.clone());
        }
    }
    kept
}

/// PHP `LayoutFields::isSafeName()`.
pub fn is_safe_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|character| character.is_alphanumeric() || matches!(character, '_' | '.' | ' ' | '/' | '-'))
}

/// PHP `LayoutFields::withoutUnsafeNames()`.
pub fn without_unsafe_names(fields: &[Value]) -> Vec<Value> {
    let mut kept = Vec::new();
    for field in fields {
        let Some(entry) = field.as_object() else {
            kept.push(field.clone());
            continue;
        };
        if entry.get("type").and_then(Value::as_str) == Some("block") {
            let mut block = field.clone();
            block["fields"] = Value::Array(without_unsafe_names(array(entry.get("fields"))));
            kept.push(block);
            continue;
        }
        if let Some(name) = entry.get("field")
            && !name.as_str().is_some_and(is_safe_name)
        {
            continue;
        }
        kept.push(field.clone());
    }
    kept
}

/// The step an entry names: its dialog, else its action (PHP `StepName::of()`).
pub fn step_name(entry: &Value) -> Option<&str> {
    string(entry.get("dialog")).or_else(|| string(entry.get("action")))
}

fn is_option_source(options: &Map<String, Value>) -> bool {
    options.contains_key("picklist") || options.contains_key("collection")
}

/// The option rows written into the YAML, as written: a list or a map (PHP `OptionSource::rows()`).
pub fn option_rows(entry: &Value) -> Option<Value> {
    match entry.get("options") {
        Some(rows @ Value::Array(_)) => Some(rows.clone()),
        Some(rows @ Value::Object(map)) if !is_option_source(map) => Some(rows.clone()),
        _ => None,
    }
}

/// The entries of option rows with their PHP array keys (index or map key).
pub fn option_entries(rows: &Value) -> Vec<(String, Value)> {
    match rows {
        Value::Array(items) => items.iter().enumerate().map(|(index, item)| (index.to_string(), item.clone())).collect(),
        Value::Object(map) => map.iter().map(|(key, item)| (key.clone(), item.clone())).collect(),
        _ => Vec::new(),
    }
}

fn option_source<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    let options = entry.get("options")?.as_object()?;
    if !is_option_source(options) {
        return None;
    }
    string(options.get(key))
}

/// PHP `OptionSource::picklist()`.
pub fn picklist(entry: &Value) -> Option<&str> {
    option_source(entry, "picklist")
}

/// PHP `OptionSource::collection()`: key, label column, value column.
pub fn collection(entry: &Value) -> Option<(String, String, Option<String>)> {
    let key = option_source(entry, "collection")?;
    Some((key.to_owned(), option_source(entry, "label").unwrap_or("name").to_owned(), option_source(entry, "value").map(str::to_owned)))
}

/// PHP `LayoutDefaults::resolveToken()`.
pub fn resolve_token(default: &Value) -> Value {
    let Some(text) = default.as_str() else {
        return default.clone();
    };
    let token = text.trim();
    let today = laravel::time::today();
    if token == "today" {
        return json!(today.strftime("%Y-%m-%d").to_string());
    }
    if token == "now" {
        return json!(laravel::now().strftime("%Y-%m-%d %H:%M:%S").to_string());
    }
    let compact: String = token.chars().filter(|character| !character.is_whitespace()).collect();
    let (sign, rest) = match compact.chars().next() {
        Some('+') => (1, &compact[1..]),
        Some('-') => (-1, &compact[1..]),
        _ => return default.clone(),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let unit = rest[digits.len()..].to_lowercase();
    let Ok(amount) = digits.parse::<i64>() else {
        return default.clone();
    };
    let amount = amount * sign;
    let span = match unit.trim_end_matches('s') {
        "day" => laravel::time::Span::new().days(amount),
        "week" => laravel::time::Span::new().weeks(amount),
        "month" => laravel::time::Span::new().months(amount),
        "year" => laravel::time::Span::new().years(amount),
        _ => return default.clone(),
    };
    match today.checked_add(span) {
        Ok(date) => json!(date.strftime("%Y-%m-%d").to_string()),
        Err(_) => default.clone(),
    }
}

fn first_select_option(field: &Value) -> Option<Value> {
    if field.get("type").and_then(Value::as_str) != Some("select") {
        return None;
    }
    if field.get("placeholder").is_some_and(|placeholder| crate::link::truthy(Some(placeholder))) {
        return None;
    }
    let first = option_entries(&option_rows(field)?).into_iter().next()?.1;
    let value = if first.is_object() { first.get("value").cloned().unwrap_or(Value::Null) } else { first };
    matches!(value, Value::String(_) | Value::Number(_)).then_some(value)
}

/// The defaults of a form's fields by name (PHP `LayoutDefaults::resolve()`).
pub fn defaults(fields: &[Value]) -> Map<String, Value> {
    let mut defaults = Map::new();
    walk(fields, &mut |field| {
        let Some(name) = field_name(field) else {
            return;
        };
        if let Some(default) = field.get("default") {
            defaults.insert(name.to_owned(), resolve_token(default));
        } else if let Some(implicit) = first_select_option(field) {
            defaults.insert(name.to_owned(), implicit);
        }
    });
    defaults
}

fn condition_path(path: &str) -> String {
    path.chars().filter(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '.')).collect()
}

/// The visibility conditions of an entry for the browser (PHP `FieldVisibility::conditions()`).
pub fn conditions(entry: &Value) -> Value {
    let mut conditions = Vec::new();
    for (key, negate) in [("showIf", false), ("showIfNot", true)] {
        match entry.get(key) {
            Some(Value::String(path)) if !path.is_empty() => conditions.push(json!({"path": condition_path(path), "value": null, "negate": negate})),
            Some(Value::Object(condition)) if condition.contains_key("field") => conditions.push(json!({
                "path": condition_path(&crate::routes::scalar(&condition["field"])),
                "value": condition.get("value").map(crate::routes::scalar).unwrap_or_default(),
                "negate": negate,
            })),
            _ => {}
        }
    }
    if conditions.is_empty() { Value::Null } else { Value::Array(conditions) }
}

fn js_truthy(value: Option<&Value>) -> bool {
    !matches!(value, None | Some(Value::Null) | Some(Value::Bool(false))) && value != Some(&json!(0)) && value != Some(&json!(0.0)) && value != Some(&json!(""))
}

fn js_string(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null) => Some(String::new()),
        Some(Value::Bool(flag)) => Some(if *flag { "true" } else { "false" }.to_owned()),
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn condition_holds(condition: &Value, values: &Value) -> bool {
    match condition {
        Value::String(path) => js_truthy(data_get(values, &condition_path(path))),
        Value::Object(map) if map.contains_key("field") => {
            let actual = data_get(values, &condition_path(&crate::routes::scalar(&map["field"])));
            js_string(actual) == Some(map.get("value").map(crate::routes::scalar).unwrap_or_default())
        }
        _ => true,
    }
}

/// Whether $field shows for $values (PHP `FieldVisibility::visibleOn()`).
pub fn visible_on(field: &Value, values: &Value) -> bool {
    if field.get("show").is_some_and(|show| !crate::link::truthy(Some(show))) {
        return false;
    }
    if let Some(route) = field.get("showIfRoute")
        && !crate::routes::has(&crate::routes::scalar(route))
    {
        return false;
    }
    if let Some(condition) = field.get("showIf")
        && !condition_holds(condition, values)
    {
        return false;
    }
    !field.get("showIfNot").is_some_and(|condition| condition_holds(condition, values))
}

/// The scopes a YAML names (PHP `ResourceLayoutResolver::scopes()`).
pub fn scopes(config: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for scope in array(config.get("scopes")) {
        let name = if scope.is_object() { scope.get("field").and_then(Value::as_str) } else { scope.as_str() };
        if let Some(name) = name.filter(|name| !name.is_empty())
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    }
    names
}

/// The scopes without which the list shows nothing (PHP `requiredScopes()`).
pub fn required_scopes(config: &Value) -> Vec<String> {
    let optional: Vec<&str> = array(config.get("scopes"))
        .iter()
        .filter(|scope| crate::link::truthy(scope.get("optional")))
        .filter_map(|scope| scope.get("field").and_then(Value::as_str))
        .collect();
    scopes(config).into_iter().filter(|scope| !optional.contains(&scope.as_str())).collect()
}

fn push_unique(names: &mut Vec<String>, name: &str) {
    if !names.iter().any(|known| known == name) {
        names.push(name.to_owned());
    }
}

/// The steps the `actions:` of a form name (PHP `ResourceLayoutResolver::actions()`).
pub fn form_actions(config: &Value) -> Vec<String> {
    let mut names = Vec::new();
    for action in array(config.get("actions")) {
        if let Some(name) = step_name(action) {
            push_unique(&mut names, name);
        }
    }
    names
}

/// The lookups a YAML names anywhere (PHP `ResourceLayoutResolver::lookups()`).
pub fn lookups(config: &Value) -> Vec<String> {
    let mut names = Vec::new();
    for name in array(config.get("lookups")) {
        if let Some(name) = name.as_str().filter(|name| !name.is_empty()) {
            push_unique(&mut names, name);
        }
    }
    fn collect(entry: &Value, names: &mut Vec<String>) {
        match entry {
            Value::Object(map) => {
                if let Some(lookup) = map.get("lookup").and_then(Value::as_str).filter(|lookup| !lookup.is_empty()) {
                    push_unique(names, lookup);
                }
                for value in map.values() {
                    collect(value, names);
                }
            }
            Value::Array(items) => items.iter().for_each(|item| collect(item, names)),
            _ => {}
        }
    }
    if let Some(map) = config.as_object() {
        for (key, value) in map {
            if key != "lookups" {
                collect(value, &mut names);
            }
        }
    }
    names
}

/// The fields `showIf` / `showIfNot` of a form read (PHP `ResourceLayoutResolver::conditioned()`).
pub fn conditioned(layout: &Value) -> Vec<String> {
    fn collect(entry: &Value, names: &mut Vec<String>) {
        if !entry.is_object() {
            return;
        }
        if entry.get("type").and_then(Value::as_str) == Some("block") {
            for child in array(entry.get("fields")) {
                collect(child, names);
            }
        }
        for key in ["showIf", "showIfNot"] {
            let name = match entry.get(key) {
                Some(Value::Object(map)) => map.get("field").and_then(Value::as_str),
                Some(Value::String(name)) => Some(name.as_str()),
                _ => None,
            };
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                names.push(name.to_owned());
            }
        }
    }
    let mut names = Vec::new();
    for key in ["fields", "actions", "tabs", "relations"] {
        for entry in array(layout.get(key)) {
            collect(entry, &mut names);
        }
    }
    names
}

/// What the form of a resource says about its fields (PHP `ResourceLayout`).
#[derive(Clone, Debug, Default)]
pub struct ResourceLayout {
    pub required: Vec<String>,
    pub readonly: Vec<String>,
    pub defaults: Map<String, Value>,
    pub custom_attribute_fields: Map<String, Value>,
    pub labels: Map<String, Value>,
    /// The visible bound fields by name, in order.
    pub fields: indexmap::IndexMap<String, Value>,
    pub shown: Vec<String>,
    pub scopes: Vec<String>,
    pub actions: Vec<String>,
    pub exists: bool,
    pub lookups: Vec<String>,
}

impl ResourceLayout {
    /// PHP `ResourceLayoutResolver::ofForm()`; $translate gives labels in the reader's language.
    pub fn of_form(layout: &Value, state: &Value, translate: &dyn Fn(&str) -> String) -> Self {
        let fields = array(layout.get("fields"));
        let scopes = scopes(layout);
        let actions = form_actions(layout);
        let lookups = lookups(layout);
        let exists = layout.as_object().is_some_and(|map| !map.is_empty());
        if fields.is_empty() {
            return Self { scopes, actions, exists, lookups, ..Self::default() };
        }

        let mut collected = Self::default();
        collect_form(fields, state, &mut collected, translate);

        let mut shown: Vec<String> = Vec::new();
        walk(fields, &mut |field| {
            if let Some(name) = field_name(field)
                && !is_computed(field)
            {
                push_unique(&mut shown, name);
            }
        });
        for name in conditioned(layout) {
            push_unique(&mut shown, &name);
        }

        let mut required = Vec::new();
        collected.required.iter().for_each(|name| push_unique(&mut required, name));
        let mut readonly = Vec::new();
        collected.readonly.iter().for_each(|name| push_unique(&mut readonly, name));

        Self {
            required,
            readonly,
            defaults: defaults(fields),
            custom_attribute_fields: collected.custom_attribute_fields,
            labels: collected.labels,
            fields: collected.fields,
            shown,
            scopes,
            actions,
            exists: true,
            lookups,
        }
    }

    pub fn offers(&self, field: &str, creating: bool) -> bool {
        if self.shown.iter().any(|name| name == field) || (creating && self.scopes.iter().any(|scope| scope == field)) {
            return true;
        }
        let prefix = format!("{field}.");
        self.shown.iter().any(|name| name.starts_with(&prefix))
    }

    pub fn is_readonly(&self, field: &str) -> bool {
        self.readonly.iter().any(|name| name == field)
    }
}

fn collect_form(fields: &[Value], state: &Value, collected: &mut ResourceLayout, translate: &dyn Fn(&str) -> String) {
    for field in fields {
        if !field.is_object() || !visible_on(field, state) {
            continue;
        }
        if field.get("type").and_then(Value::as_str) == Some("block") {
            collect_form(array(field.get("fields")), state, collected, translate);
            continue;
        }
        let Some(key) = field_name(field) else {
            continue;
        };
        if is_computed(field) {
            continue;
        }
        if let Some(label) = string(field.get("label")) {
            collected.labels.insert(key.to_owned(), json!(translate(label)));
        }
        if crate::link::truthy(field.get("readOnly")) {
            collected.readonly.push(key.to_owned());
        } else if crate::link::truthy(field.get("required")) {
            collected.required.push(key.to_owned());
        }
        if key.starts_with("custom_attributes.") {
            collected.custom_attribute_fields.insert(key.to_owned(), field.clone());
        }
        collected.fields.insert(key.to_owned(), field.clone());
    }
}

pub const BULK_DELETE: &str = "enableBulkDelete";
pub const DELETE_SELECTED: &str = "delete_selected";
pub const DEFAULT_VIEW: &str = "default";

/// The default sorting of a list: field and direction (PHP `ResourceList::sortingOf()`).
pub fn sorting_of(config: &Value, sortable: Option<&[String]>) -> (Option<String>, &'static str) {
    let (field, direction) = match config.get("defaultSort") {
        Some(Value::Object(default)) => (
            default.get("field").and_then(Value::as_str).map(str::to_owned),
            if default.get("direction").and_then(Value::as_str) == Some("asc") { "asc" } else { "desc" },
        ),
        _ => (config.get("reorder").and_then(Value::as_str).map(str::to_owned), "asc"),
    };
    match field {
        Some(field) if sortable.is_none_or(|sortable| sortable.contains(&field)) => (Some(field), direction),
        _ => (None, "desc"),
    }
}

/// The steps a list names: row menu, bulk actions and header (PHP `ResourceList::actionsOf()`).
pub fn list_actions(config: &Value) -> Vec<String> {
    let mut names = Vec::new();
    for column in array(config.get("columns")) {
        if column.get("field").and_then(Value::as_str) == Some("action") {
            for action in array(column.get("actions")) {
                if let Some(name) = step_name(action) {
                    push_unique(&mut names, name);
                }
            }
        }
    }
    for key in ["bulkActions", "actions"] {
        for action in array(config.get(key)) {
            if let Some(name) = step_name(action) {
                push_unique(&mut names, name);
            }
        }
    }
    names
}

pub fn offers_bulk_delete(config: &Value) -> bool {
    config.get(BULK_DELETE) == Some(&Value::Bool(true))
}

/// The fields of a list's header filters (PHP `ResourceList::filtersOf()`).
pub fn filters_of(config: &Value) -> Vec<String> {
    let mut fields = Vec::new();
    for filter in array(config.get("filters")) {
        if let Some(field) = filter.get("field").and_then(Value::as_str) {
            push_unique(&mut fields, field);
        }
    }
    fields
}

/// What a list view allows (PHP `ResourceList`).
#[derive(Clone, Debug, Default)]
pub struct ResourceList {
    pub search_columns: Vec<String>,
    pub view: String,
    pub shown: Vec<String>,
    pub filters: Vec<String>,
    pub scopes: Vec<String>,
    pub actions: Vec<String>,
    pub default_sort: Option<String>,
    pub default_direction: &'static str,
    pub required_scopes: Vec<String>,
    pub lookups: Vec<String>,
    pub group: Option<ListGroup>,
    pub reorder: Option<String>,
}

impl ResourceList {
    pub fn filters_by(&self, field: &str) -> bool {
        self.filters.iter().any(|name| name == field) || self.scopes.iter().any(|name| name == field)
    }

    pub fn sorts_by(&self, field: &str) -> bool {
        self.shown.iter().any(|name| name == field) || self.default_sort.as_deref() == Some(field) || self.reorder.as_deref() == Some(field)
    }
}

/// The grouping of a list (PHP `ListGroup`).
#[derive(Clone, Debug)]
pub struct ListGroup {
    pub field: String,
    pub direction: &'static str,
    pub heading: Option<String>,
    pub sum: Vec<String>,
}

fn is_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_') && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

impl ListGroup {
    pub fn of(config: &Value) -> Option<Self> {
        let group = match config.get("groupBy")? {
            Value::String(field) => json!({"field": field}),
            other => other.clone(),
        };
        let field = group.get("field")?.as_str().filter(|field| is_identifier(field))?.to_owned();
        Some(Self {
            field,
            direction: if group.get("direction").and_then(Value::as_str) == Some("desc") { "desc" } else { "asc" },
            heading: group.get("heading").and_then(Value::as_str).map(str::to_owned),
            sum: array(group.get("sum")).iter().filter_map(Value::as_str).filter(|field| is_identifier(field)).map(str::to_owned).collect(),
        })
    }

    /// PHP `ListGroup::key()`.
    pub fn key(value: Option<&Value>) -> String {
        match value {
            Some(Value::Bool(flag)) => if *flag { "1" } else { "0" }.to_owned(),
            Some(Value::String(text)) if text.len() >= 16 && text.as_bytes().get(10).is_some_and(|byte| *byte == b'T' || *byte == b' ') && text[..4].chars().all(|c| c.is_ascii_digit()) => {
                crate::table::atom(text).map_or_else(|| text.clone(), |atom| atom[..19].replace('T', " "))
            }
            Some(Value::String(text)) if text.len() == 10 && text.as_bytes()[4] == b'-' && text.as_bytes()[7] == b'-' => format!("{text} 00:00:00"),
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number.to_string(),
            _ => String::new(),
        }
    }
}
