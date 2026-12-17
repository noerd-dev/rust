//! The contract of a resource: read off its list and form YAMLs, its table
//! and what the resource declares itself (PHP `ScreenContract`,
//! `ResourceDefinitionLoader`, `ResourceDefinition`, `TableFields`,
//! `ScreenFields`).

use serde_json::{Map, Value, json};

use super::field::Field;
use super::layout;
use super::model::{Column, Guarded, ModelSpec};
use crate::app_configs::{channels, loader, naming};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    List,
    Get,
    Create,
    Update,
    Delete,
}

impl Operation {
    pub const ALL: [Operation; 5] = [Operation::List, Operation::Get, Operation::Create, Operation::Update, Operation::Delete];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Get => "get",
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|operation| operation.as_str() == name)
    }

    /// The object gate of the operation (PHP `AccessHelper::can{Read,Create,Write,Delete}Object`).
    pub fn ability(self) -> &'static str {
        match self {
            Self::List | Self::Get => crate::access::OBJECT_READ,
            Self::Create => crate::access::OBJECT_CREATE,
            Self::Update => crate::access::OBJECT_WRITE,
            Self::Delete => crate::access::OBJECT_DELETE,
        }
    }
}

pub const TABLE_FIELD_LISTS: [&str; 5] = ["internal", "readOnly", "createOnly", "writeOnly", "filterable"];
pub const KEYS: [&str; 16] = [
    "plural", "label", "about", "channels", "operations", "tenantColumn", "fields", "internal", "readOnly", "createOnly", "writeOnly", "filterable", "identifier", "filters", "sort", "hints",
];

#[derive(Clone, Debug)]
pub struct Definition {
    pub key: String,
    pub plural: String,
    pub label: String,
    pub about: String,
    pub channels: Vec<String>,
    pub operations: Vec<Operation>,
    pub tenant_column: Option<String>,
    /// The fields the resource declares; `None` reads them off the table and the screens.
    pub declared: Option<Map<String, Value>>,
    pub internal: Vec<String>,
    pub read_only: Vec<String>,
    pub create_only: Vec<String>,
    pub write_only: Vec<String>,
    pub filterable: Vec<String>,
    pub identifier: Option<Map<String, Value>>,
    pub filters: Map<String, Value>,
    pub sort: Option<Vec<String>>,
    pub hints: Map<String, Value>,
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default()
}

fn push_unique(list: &mut Vec<String>, items: impl IntoIterator<Item = String>) {
    for item in items {
        if !list.contains(&item) {
            list.push(item);
        }
    }
}

/// The raw YAML of a component (no channel narrowed), `None` without a file.
fn raw_config(component: Option<&str>, view_type: &str) -> Option<Value> {
    let component = component?;
    let app = naming::owner_app(component)?;
    let path = loader::resolve_path(&app, view_type, component)?;
    loader::parse_file(&path).ok()
}

/// The raw YAMLs of the views of a list (`{list}--{view}.yml`), by file name.
fn raw_views(component: &str) -> Vec<Value> {
    let Some(app) = naming::owner_app(component) else {
        return Vec::new();
    };
    loader::list_files(component, Some(&app), None)
        .into_iter()
        .filter(|(key, _)| key != layout::DEFAULT_VIEW)
        .filter_map(|(_, path)| loader::parse_file(&path).ok())
        .collect()
}

/// The detail and list YAMLs of a resource, as written (PHP `ScreenContract::screensOf()`).
pub fn screens_of(list_yaml: Option<&str>, detail_yaml: Option<&str>) -> (Value, Vec<Value>) {
    let detail = raw_config(detail_yaml, "detail").unwrap_or_else(|| json!({}));
    let mut lists: Vec<Value> = raw_config(list_yaml, "list").into_iter().collect();
    if let Some(component) = list_yaml {
        lists.extend(raw_views(component));
    }
    lists.retain(|list| list.as_object().is_some_and(|map| !map.is_empty()));
    (detail, lists)
}

/// What a resource tells the engine about itself.
pub struct Declared<'a> {
    pub key: &'a str,
    pub model_basename: &'a str,
    pub list_yaml: Option<&'a str>,
    pub detail_yaml: Option<&'a str>,
    pub contract: Value,
}

/// PHP `ScreenContract::of()` + `ResourceDefinitionLoader::fromArray()`.
pub fn build(declared: &Declared) -> Result<Definition, String> {
    let list = raw_config(declared.list_yaml, "list");
    let detail = raw_config(declared.detail_yaml, "detail");
    let mut screens: Vec<Value> = list.iter().cloned().collect();
    if let Some(component) = declared.list_yaml {
        screens.extend(raw_views(component));
    }
    if let Some(detail) = &detail {
        screens.push(detail.clone());
    }
    let list = list.unwrap_or_else(|| json!({}));
    let detail = detail.unwrap_or_else(|| json!({}));

    let about = list.get("about").or_else(|| detail.get("about")).and_then(Value::as_str).map(str::to_owned);
    let mut channel_names: Vec<String> = Vec::new();
    for screen in &screens {
        for channel in channels::known(screen) {
            if channel != "screen" && !channel_names.iter().any(|known| known == channel) {
                channel_names.push(channel.to_owned());
            }
        }
    }
    let channel_names: Vec<String> = ["api", "mcp", "agent"].into_iter().filter(|channel| channel_names.iter().any(|known| known == channel)).map(str::to_owned).collect();

    let mut derived = Map::new();
    derived.insert("plural".into(), json!(naming::plural(declared.key)));
    derived.insert("label".into(), json!(naming::snake(declared.model_basename).replace('_', " ")));
    if let Some(about) = about {
        derived.insert("about".into(), json!(about));
    }
    if !channel_names.is_empty() {
        derived.insert("channels".into(), json!(channel_names));
    }
    let create_only = layout::scopes(&detail);
    if !create_only.is_empty() {
        derived.insert("createOnly".into(), json!(create_only));
    }
    let mut filterable = layout::scopes(&list);
    push_unique(&mut filterable, layout::filters_of(&list));
    if !filterable.is_empty() {
        derived.insert("filterable".into(), json!(filterable));
    }

    // PHP `ScreenContract::withClassContract()`.
    let mut contract = declared.contract.as_object().cloned().unwrap_or_default();
    contract.remove("channels");
    if let Some(Value::Array(filterable)) = derived.get_mut("filterable") {
        let filters: Vec<String> = contract.get("filters").and_then(Value::as_object).map(|filters| filters.keys().cloned().collect()).unwrap_or_default();
        filterable.retain(|name| !name.as_str().is_some_and(|name| filters.iter().any(|filter| filter == name)));
    }
    for list_key in TABLE_FIELD_LISTS {
        if contract.contains_key("fields") {
            derived.remove(list_key);
        } else if let Some(own) = contract.get(list_key) {
            let mut merged = string_list(derived.get(list_key));
            push_unique(&mut merged, string_list(Some(own)));
            contract.insert(list_key.into(), json!(merged));
        }
    }
    let mut data = derived;
    for (key, value) in contract {
        data.insert(key, value);
    }

    load(declared.key, &data)
}

fn load(key: &str, data: &Map<String, Value>) -> Result<Definition, String> {
    for name in data.keys() {
        if !KEYS.contains(&name.as_str()) {
            return Err(format!("[{key}] {name} is no key of a resource."));
        }
    }
    let text = |name: &str| data.get(name).and_then(Value::as_str).map(str::to_owned);
    let operations = match data.get("operations") {
        Some(names) => string_list(Some(names))
            .iter()
            .map(|name| Operation::parse(name).ok_or_else(|| format!("[{key}] operations: [{name}] is no operation.")))
            .collect::<Result<Vec<_>, _>>()?,
        None => Operation::ALL.to_vec(),
    };
    let tenant_column = match data.get("tenantColumn") {
        Some(Value::Null) => None,
        Some(Value::String(column)) if column == "tenant_id" => Some(column.clone()),
        Some(_) => return Err(format!("[{key}] tenantColumn is tenant_id (leave it out) or null for shared records.")),
        None => Some("tenant_id".to_owned()),
    };
    let declared = match data.get("fields") {
        Some(Value::Bool(false)) => Some(Map::new()),
        Some(Value::Object(fields)) => Some(fields.clone()),
        Some(Value::Array(items)) if items.is_empty() => Some(Map::new()),
        Some(_) => return Err(format!("[{key}] fields is a map of the fields by name.")),
        None => None,
    };
    let fields_map = |name: &str| data.get(name).and_then(Value::as_object).cloned();

    let definition = Definition {
        key: key.to_owned(),
        plural: text("plural").ok_or_else(|| format!("[{key}] plural is required."))?,
        label: text("label").ok_or_else(|| format!("[{key}] label is required."))?,
        about: text("about").unwrap_or_default(),
        channels: string_list(data.get("channels")),
        operations,
        tenant_column,
        declared,
        internal: string_list(data.get("internal")),
        read_only: string_list(data.get("readOnly")),
        create_only: string_list(data.get("createOnly")),
        write_only: string_list(data.get("writeOnly")),
        filterable: string_list(data.get("filterable")),
        identifier: data.contains_key("identifier").then(|| fields_map("identifier").unwrap_or_default()),
        filters: fields_map("filters").unwrap_or_default(),
        sort: data.contains_key("sort").then(|| string_list(data.get("sort"))),
        hints: fields_map("hints").unwrap_or_default(),
    };

    if let Some(fields) = &definition.declared {
        Field::all_from(fields).map_err(|message| format!("[{key}] fields: {message}"))?;
    }
    Field::all_from(&definition.filters).map_err(|message| format!("[{key}] fields: {message}"))?;

    Ok(definition)
}

impl Definition {
    pub fn writes(&self) -> bool {
        self.operations.contains(&Operation::Create) || self.operations.contains(&Operation::Update)
    }

    pub fn filter_fields(&self) -> Vec<Field> {
        Field::all_from(&self.filters).unwrap_or_default()
    }

    pub fn identifier_fields(&self) -> Option<Vec<Field>> {
        self.identifier.as_ref().map(|identifier| Field::all_from(identifier).unwrap_or_default())
    }
}

/// The base column type of a schema type (PHP `ListColumnIntrospection::columnType()`).
pub fn column_type(db_type: &str) -> Option<&'static str> {
    let db_type = db_type.trim().to_lowercase();
    let compact: String = db_type.chars().filter(|character| !character.is_whitespace()).collect();
    if compact.starts_with("tinyint(1)") {
        return Some("bool");
    }
    let base = db_type.split([' ', '(']).next().unwrap_or_default();
    Some(match base {
        "boolean" | "bool" => "bool",
        "tinyint" | "int" | "integer" | "bigint" | "mediumint" | "smallint" | "int2" | "int4" | "int8" | "decimal" | "numeric" | "float" | "float4" | "float8" | "double" | "real" => "number",
        "date" => "date",
        "datetime" | "timestamp" | "timestamptz" => "datetime",
        "time" | "timetz" => "time",
        _ => return None,
    })
}

/// PHP `TableFields::columnSpec()`.
pub fn column_spec(model: &ModelSpec, column: &Column, reference: Option<&str>) -> Map<String, Value> {
    let mut spec = Map::new();
    if let Some(reference) = reference {
        spec.insert("type".into(), json!("reference"));
        spec.insert("resource".into(), json!(reference));
        return spec;
    }
    if let Some(values) = column.column_type.strip_prefix("enum(").and_then(|rest| rest.strip_suffix(')')) {
        let values: Vec<String> = values.split(',').map(|value| value.trim().trim_matches(|c| c == '\'' || c == '"' || c == ' ').to_owned()).collect();
        spec.insert("type".into(), json!("enum"));
        spec.insert("values".into(), json!(values));
        return spec;
    }
    let base = column.column_type.split('(').next().unwrap_or_default();
    let kind = match model.cast_of(&column.name) {
        Some(super::model::Cast::Json) => "map",
        _ if matches!(base, "json" | "jsonb") || matches!(&*column.type_name, "json" | "jsonb") => "map",
        Some(super::model::Cast::Bool) => "boolean",
        Some(super::model::Cast::Date) => "date",
        Some(super::model::Cast::DateTime) => "datetime",
        Some(super::model::Cast::Int) => "integer",
        Some(super::model::Cast::Float | super::model::Cast::Decimal(_)) => "number",
        _ => match column_type(&column.column_type) {
            Some("bool") => "boolean",
            Some("date") => "date",
            Some("datetime") => "datetime",
            Some("number") if matches!(base, "decimal" | "numeric" | "float" | "float4" | "float8" | "double" | "real") => "number",
            Some("number") => "integer",
            _ => "string",
        },
    };
    spec.insert("type".into(), json!(kind));
    if kind == "string"
        && let Some(length) = column.column_type.strip_prefix("varchar(").and_then(|rest| rest.split(')').next()).and_then(|length| length.parse::<i64>().ok())
    {
        spec.insert("max".into(), json!(length));
    }
    spec
}

/// Whether a column holds long text (no sorting).
fn is_long_text(column: &Column) -> bool {
    matches!(&*column.type_name, "text" | "tinytext" | "mediumtext" | "longtext")
}

/// PHP `SecretNames::matches()`.
pub fn is_secret_name(name: &str) -> bool {
    const WORDS: [&str; 9] = ["password", "passwd", "passphrase", "secret", "token", "salt", "credential", "credentials", "pin"];
    const PAIRS: [&str; 8] = ["api_key", "private_key", "secret_key", "access_key", "signing_key", "encryption_key", "license_key", "password_hash"];
    let words: Vec<String> = naming::snake(name).split(|character: char| !character.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect();
    words.iter().enumerate().any(|(index, word)| {
        WORDS.contains(&word.as_str()) || words.get(index + 1).is_some_and(|next| PAIRS.contains(&format!("{word}_{next}").as_str()))
    })
}

/// The field specs read off the table (PHP `TableFields::specs()`); $references maps a column to the resource its
/// foreign key names.
pub fn table_specs(definition: &Definition, model: &ModelSpec, columns: &[Column], references: &[(String, String)]) -> Map<String, Value> {
    let timestamps = model.timestamp_columns();
    let mut skipped: Vec<&str> = vec!["id", "deleted_at", "custom_attributes"];
    if let Some(tenant) = &definition.tenant_column {
        skipped.push(tenant);
    }
    skipped.extend(model.hidden.iter().map(String::as_str));
    skipped.extend(definition.internal.iter().map(String::as_str));

    let mut specs = Map::new();
    for column in columns {
        let name = column.name.as_str();
        if skipped.contains(&name) {
            continue;
        }
        if timestamps.contains(&name) {
            specs.insert(name.to_owned(), json!({"type": "datetime", "readOnly": true, "sortable": true}));
            continue;
        }
        let reference = references.iter().find(|(column, _)| column == name).map(|(_, resource)| resource.as_str());
        let mut spec = column_spec(model, column, reference);
        let has = |list: &[String]| list.iter().any(|entry| entry == name);
        if has(&definition.write_only) || (is_secret_name(name) && !has(&definition.read_only)) {
            spec.insert("writeOnly".into(), json!(true));
        }
        let guarded = match &model.guarded {
            Guarded::All => true,
            Guarded::Columns(columns) => columns.iter().any(|guarded| guarded == name || guarded == "*"),
        };
        if has(&definition.create_only) {
            spec.insert("createOnly".into(), json!(true));
        } else if has(&definition.read_only) || guarded {
            spec.insert("readOnly".into(), json!(true));
        }
        if spec.get("readOnly") == Some(&json!(true)) {
            spec.remove("max");
        } else {
            let required = !column.nullable && column.default.is_none() && !column.auto_increment && !model.attribute_defaults.iter().any(|(default, _)| default == name);
            spec.insert(if required { "required" } else { "nullable" }.into(), json!(true));
        }
        if has(&definition.filterable) {
            spec.insert("filterable".into(), json!(true));
        }
        let kind = spec.get("type").and_then(Value::as_str).unwrap_or_default();
        if !matches!(kind, "map" | "mixed") && !is_long_text(column) {
            spec.insert("sortable".into(), json!(true));
        }
        specs.insert(name.to_owned(), Value::Object(spec));
    }

    if let Some(sort) = &definition.sort {
        for (name, spec) in specs.iter_mut() {
            let Some(spec) = spec.as_object_mut() else { continue };
            spec.remove("sortable");
            if sort.contains(name) {
                spec.insert("sortable".into(), json!(true));
            }
        }
    }

    specs
}

fn screen_read_only(kind: &str) -> Value {
    json!({"type": kind, "nullable": true, "readOnly": true})
}

/// The fields only the screens name (PHP `ScreenFields::specs()`).
pub fn screen_specs(detail: &Value, lists: &[Value], columns: &[Column]) -> Map<String, Value> {
    let mut specs = Map::new();
    let takes = |specs: &Map<String, Value>, name: &str| {
        !specs.contains_key(name)
            && !name.is_empty()
            && name != "id"
            && name != "version"
            && !name.contains('.')
            && name != "custom_attributes"
            && !columns.iter().any(|column| column.name == name)
    };

    let fields = detail.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    layout::walk(&fields, &mut |field| {
        let Some(name) = layout::field_name(field) else { return };
        if !takes(&specs, name) || layout::is_computed(field) {
            return;
        }
        let kind = match field.get("type").and_then(Value::as_str).unwrap_or("text") {
            "checkbox" | "toggle" => "boolean",
            "number" | "currency" => "number",
            "date" => "date",
            "datetime" => "datetime",
            _ => "string",
        };
        let mut spec = screen_read_only(kind);
        if let Some(help) = field.get("helpText").and_then(Value::as_str).filter(|help| !help.is_empty()) {
            spec["description"] = json!(help);
        }
        specs.insert(name.to_owned(), spec);
    });

    for list in lists {
        for column in list.get("columns").and_then(Value::as_array).into_iter().flatten() {
            let Some(name) = column.get("field").and_then(Value::as_str) else { continue };
            if name == "action" || !takes(&specs, name) || layout::is_computed(column) {
                continue;
            }
            let kind = match column.get("type").and_then(Value::as_str).unwrap_or_default() {
                "boolean" | "checkbox" => "boolean",
                "number" | "currency" => "number",
                "date" => "date",
                "datetime" => "datetime",
                _ => "string",
            };
            specs.insert(name.to_owned(), screen_read_only(kind));
        }
    }

    for name in layout::conditioned(detail) {
        if takes(&specs, &name) {
            specs.insert(name, screen_read_only("mixed"));
        }
    }

    specs
}
