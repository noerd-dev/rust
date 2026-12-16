//! The contract of a resource (PHP `ResourceDefinition`, `ScreenContract`,
//! `TableFields`, `ScreenFields`): read off its table and the YAMLs of its
//! screens, adjusted by what the resource declares.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value, json};

use super::field::{Field, FieldType};
use super::{Operation, Resource, schema};

const TABLE_FIELD_LISTS: [&str; 5] = ["internal", "readOnly", "createOnly", "writeOnly", "filterable"];
const SECRET_WORDS: [&str; 9] = ["password", "passwd", "passphrase", "secret", "token", "salt", "credential", "credentials", "pin"];
const SECRET_PAIRS: [&str; 8] = ["api_key", "private_key", "secret_key", "access_key", "signing_key", "encryption_key", "license_key", "password_hash"];

#[derive(Clone, Debug)]
pub struct Definition {
    pub key: String,
    pub plural: String,
    pub label: String,
    pub about: String,
    /// The headless channels (`api`, `mcp`) the resource exists on.
    pub channels: Vec<String>,
    pub apps: Vec<String>,
    pub operations: Vec<Operation>,
    pub access: Option<String>,
    pub tenant_column: Option<String>,
    pub fields: Vec<Field>,
    pub filters: Vec<Field>,
    pub sort: Option<Vec<String>>,
    pub title: Option<Vec<String>>,
    pub hints: Map<String, Value>,
    pub identifier: Option<Vec<Field>>,
}

impl Definition {
    pub fn writes(&self) -> bool {
        self.operations.contains(&Operation::Create) || self.operations.contains(&Operation::Update)
    }

    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// The fields a list may filter by: the filterable fields (nullable) and the declared filters.
    pub fn list_filters(&self) -> Vec<Field> {
        let mut filters: Vec<Field> = self.fields.iter().filter(|field| field.filterable).cloned().map(Field::nullable).collect();
        filters.extend(self.filters.iter().cloned());
        filters
    }

    /// The paths of the fields flagged by $flagged, children of objects included.
    pub fn flagged_paths(fields: &[Field], flagged: impl Fn(&Field) -> bool) -> Vec<String> {
        let mut paths = Vec::new();
        for field in fields {
            if flagged(field) {
                paths.push(field.name.clone());
            }
            if field.is_object() {
                for child in &field.children {
                    if flagged(child) {
                        paths.push(format!("{}.{}", field.name, child.name));
                    }
                }
            }
        }
        paths
    }

    pub fn sort_columns(&self) -> Vec<String> {
        match &self.sort {
            Some(sort) => sort.clone(),
            None => Self::flagged_paths(&self.fields, |field| field.sortable && !field.write_only),
        }
    }

    pub fn identifier_fields(&self) -> Vec<Field> {
        self.identifier.clone().unwrap_or_else(|| {
            let mut id = Field::integer("id").required();
            id.description = format!("The id of the {}.", self.label);
            vec![id]
        })
    }
}

static CACHE: LazyLock<RwLock<HashMap<String, Arc<Definition>>>> = LazyLock::new(Default::default);
static BY_TABLE: LazyLock<RwLock<HashMap<String, Arc<Definition>>>> = LazyLock::new(Default::default);

/// The definition read last for the resource over $table.
pub fn cached(table: &str) -> Option<Arc<Definition>> {
    BY_TABLE.read().expect("definitions").get(table).cloned()
}

/// Forget the definitions (after a YAML or schema change).
pub fn forget() {
    CACHE.write().expect("definitions").clear();
    BY_TABLE.write().expect("definitions").clear();
}

/// The definition of the resource $key.
pub async fn of(key: &str, resource: &dyn Resource) -> laravel::Result<Arc<Definition>> {
    if let Some(definition) = CACHE.read().expect("definitions").get(key) {
        return Ok(definition.clone());
    }
    let definition = Arc::new(derive(key, resource).await?);
    CACHE.write().expect("definitions").insert(key.to_owned(), definition.clone());
    BY_TABLE.write().expect("definitions").insert(resource.model().table.to_owned(), definition.clone());
    Ok(definition)
}

/// The YAML of a screen of the owner app (host copy before the module's).
fn screen_config(component: Option<&str>, kind: &str) -> Option<Value> {
    let component = component?;
    let app = crate::naming::owner_app(component)?;
    let sub_path = match kind {
        "list" => format!("lists/{}.yml", crate::naming::bare_name(component)),
        _ => format!("details/{}.yml", crate::naming::detail_sub_path(component)),
    };
    let mut roots = vec![crate::app_config::host_folder(&app)];
    roots.extend(crate::app_config::module_folders(&app));
    roots.into_iter().map(|root| root.join(&sub_path)).find(|path| path.is_file()).and_then(|path| crate::app_config::parse(&path))
}

fn list_view_configs(component: &str) -> Vec<Value> {
    let Some(app) = crate::naming::owner_app(component) else {
        return Vec::new();
    };
    let prefix = format!("{}--", crate::naming::bare_name(component));
    let mut files: std::collections::BTreeMap<String, PathBuf> = Default::default();
    let mut roots = vec![crate::app_config::host_folder(&app)];
    roots.extend(crate::app_config::module_folders(&app));
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root.join("lists")) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) && name.ends_with(".yml") {
                files.entry(name).or_insert_with(|| entry.path());
            }
        }
    }
    files.values().filter_map(|path| crate::app_config::parse(path)).collect()
}

/// The detail and list YAMLs of a resource (empty ones left out).
pub fn screens_of(resource: &dyn Resource) -> (Value, Vec<Value>) {
    let detail = screen_config(resource.layout_component(), "detail").unwrap_or_else(|| json!({}));
    let mut lists: Vec<Value> = screen_config(resource.list_component(), "list").into_iter().collect();
    if let Some(component) = resource.list_component() {
        lists.extend(list_view_configs(component));
    }
    lists.retain(|list| list.as_object().is_some_and(|map| !map.is_empty()));
    (detail, lists)
}

/// The scopes a YAML names (`scopes: [customer_id]` or `[{field: customer_id}]`).
pub fn scopes(config: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let entries: Vec<Value> = match config.get("scopes") {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(map)) => map.values().cloned().collect(),
        Some(other @ Value::String(_)) => vec![other.clone()],
        _ => Vec::new(),
    };
    for entry in entries {
        let name = match &entry {
            Value::Object(map) => map.get("field").and_then(Value::as_str).map(str::to_owned),
            Value::String(name) => Some(name.clone()),
            _ => None,
        };
        if let Some(name) = name.filter(|name| !name.is_empty())
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// The scopes a list needs a value of (those not marked `optional`).
pub fn required_scopes(config: &Value) -> Vec<String> {
    let optional: Vec<String> = config
        .get("scopes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|scope| crate::link::truthy(scope.get("optional")))
        .filter_map(|scope| scope.get("field").and_then(Value::as_str).map(str::to_owned))
        .collect();
    scopes(config).into_iter().filter(|scope| !optional.contains(scope)).collect()
}

/// The columns the header filters of a list narrow by.
pub fn filters_of(config: &Value) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    for filter in config.get("filters").and_then(Value::as_array).into_iter().flatten() {
        if let Some(column) = filter.get("column").and_then(Value::as_str)
            && !fields.iter().any(|known| known == column)
        {
            fields.push(column.to_owned());
        }
    }
    for column in config.get("pageFilters").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !fields.iter().any(|known| known == column) {
            fields.push(column.to_owned());
        }
    }
    fields
}

/// The names of the fields a layout's show conditions read.
pub fn conditioned(layout: &Value) -> Vec<String> {
    fn collect(entry: &Value, names: &mut Vec<String>) {
        let Some(map) = entry.as_object() else {
            return;
        };
        if map.get("type").and_then(Value::as_str) == Some("block") {
            for child in map.get("fields").and_then(Value::as_array).into_iter().flatten() {
                collect(child, names);
            }
        }
        for key in ["showIf", "showIfNot"] {
            let name = match map.get(key) {
                Some(Value::Object(condition)) => condition.get("field").and_then(Value::as_str),
                Some(Value::String(name)) => Some(name.as_str()),
                _ => None,
            };
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                names.push(crate::naming::unbind(name).to_owned());
            }
        }
    }
    let mut names = Vec::new();
    for key in ["fields", "actions", "tabs", "relations"] {
        for entry in layout.get(key).and_then(Value::as_array).into_iter().flatten() {
            collect(entry, &mut names);
        }
    }
    names
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn unique(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// The contract of a resource as the screens imply it, merged with the declared one.
fn contract(key: &str, resource: &dyn Resource) -> Map<String, Value> {
    let (detail, lists) = screens_of(resource);
    let list = screen_config(resource.list_component(), "list").unwrap_or_else(|| json!({}));
    let component = resource.list_component().or(resource.layout_component()).unwrap_or_default();
    let app = crate::naming::owner_app(component);
    let about = list.get("about").or_else(|| detail.get("about")).and_then(Value::as_str);

    let mut channels: Vec<&str> = Vec::new();
    let mut screens = lists.clone();
    if detail.as_object().is_some_and(|map| !map.is_empty()) {
        screens.push(detail.clone());
    }
    for screen in &screens {
        if screen.get("channels").is_some() {
            channels.extend(crate::app_config::channels_of(screen));
        }
    }
    let headless: Vec<&str> = [super::API, super::MCP].into_iter().filter(|channel| channels.contains(channel)).collect();

    let mut derived = Map::new();
    derived.insert("plural".to_owned(), json!(crate::naming::plural(key)));
    derived.insert("label".to_owned(), json!(snake_words(resource.model().basename())));
    if let Some(about) = about {
        derived.insert("about".to_owned(), json!(about));
    }
    if let Some(app) = &app
        && app != "setup"
    {
        derived.insert("apps".to_owned(), json!([app.to_uppercase()]));
    }
    if app.as_deref() == Some("setup") {
        derived.insert("access".to_owned(), json!("admin"));
    }
    if !headless.is_empty() {
        derived.insert("channels".to_owned(), json!(headless));
    }
    let create_only = scopes(&detail);
    if !create_only.is_empty() {
        derived.insert("createOnly".to_owned(), json!(create_only));
    }
    let filterable = unique([scopes(&list), filters_of(&list)].concat());
    if !filterable.is_empty() {
        derived.insert("filterable".to_owned(), json!(filterable));
    }

    let mut declared = resource.contract().as_object().cloned().unwrap_or_default();
    declared.remove("channels");
    if let Some(Value::Array(filterable)) = derived.get("filterable").cloned() {
        let declared_filters: Vec<String> = declared.get("filters").and_then(Value::as_object).map(|filters| filters.keys().cloned().collect()).unwrap_or_default();
        let kept: Vec<Value> = filterable.into_iter().filter(|name| !declared_filters.iter().any(|filter| Some(filter.as_str()) == name.as_str())).collect();
        derived.insert("filterable".to_owned(), Value::Array(kept));
    }
    for list_key in TABLE_FIELD_LISTS {
        if declared.contains_key("fields") {
            derived.remove(list_key);
        } else if let Some(values) = declared.get(list_key) {
            let merged = unique([strings(derived.get(list_key)), strings(Some(values))].concat());
            declared.insert(list_key.to_owned(), json!(merged));
        }
    }
    derived.extend(declared);
    derived
}

/// `CustomerAddress` → `customer address`.
pub fn snake_words(studly: &str) -> String {
    let mut out = String::new();
    for (index, c) in studly.chars().enumerate() {
        if c.is_uppercase() {
            if index > 0 {
                out.push(' ');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether a column holds a secret by its name (PHP `SecretNames::matches`).
pub fn is_secret(name: &str) -> bool {
    let mut snake = String::new();
    let mut previous: Option<char> = None;
    for c in name.chars() {
        if c.is_ascii_uppercase() && previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit()) {
            snake.push('_');
        }
        snake.extend(c.to_lowercase());
        previous = Some(c);
    }
    let words: Vec<&str> = snake.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    words.iter().enumerate().any(|(index, word)| {
        SECRET_WORDS.contains(word) || words.get(index + 1).is_some_and(|next| SECRET_PAIRS.contains(&format!("{word}_{next}").as_str()))
    })
}

async fn derive(key: &str, resource: &dyn Resource) -> laravel::Result<Definition> {
    let data = contract(key, resource);
    let model = resource.model();

    let operations: Vec<Operation> = match data.get("operations") {
        Some(value) => strings(Some(value)).iter().filter_map(|name| Operation::parse(name)).collect(),
        None => Operation::ALL.to_vec(),
    };
    let tenant_column = match data.get("tenantColumn") {
        Some(Value::String(column)) => Some(column.clone()),
        Some(_) => None,
        None => Some("tenant_id".to_owned()),
    };
    let tenant_column = if model.tenant_scope { Some("tenant_id".to_owned()) } else { tenant_column };
    let writes = operations.contains(&Operation::Create) || operations.contains(&Operation::Update);

    let mut specs: Vec<(String, Value)> = match data.get("fields") {
        Some(Value::Object(fields)) => fields.iter().map(|(name, spec)| (name.clone(), spec.clone())).collect(),
        Some(_) => Vec::new(),
        None => {
            let mut specs = table_specs(&data, resource, tenant_column.as_deref()).await?;
            let columns: Vec<String> = schema::columns(model.table).await?.keys().cloned().collect();
            for (name, spec) in screen_specs(resource, &columns) {
                if !specs.iter().any(|(known, _)| *known == name) {
                    specs.push((name, spec));
                }
            }
            specs
        }
    };
    if let Some(sort) = data.get("sort").filter(|_| !data.contains_key("fields")) {
        let paths = strings(Some(sort));
        for (name, spec) in &mut specs {
            if let Some(map) = spec.as_object_mut() {
                map.remove("sortable");
                if paths.contains(name) {
                    map.insert("sortable".to_owned(), json!(true));
                }
            }
        }
    }
    let timestamps = if model.timestamps { vec!["created_at", "updated_at"] } else { Vec::new() };
    for (name, spec) in &mut specs {
        if (!writes || timestamps.contains(&name.as_str()))
            && let Some(map) = spec.as_object_mut()
        {
            map.remove("createOnly");
            map.insert("readOnly".to_owned(), json!(true));
        }
    }

    let mut fields = Vec::new();
    for (name, spec) in &specs {
        match Field::from_spec(name, spec) {
            Ok(field) => fields.push(field),
            Err(error) => tracing::warn!(resource = key, "{error}"),
        }
    }
    let filters = data
        .get("filters")
        .and_then(Value::as_object)
        .map(|filters| filters.iter().filter_map(|(name, spec)| Field::from_spec(name, spec).ok()).collect())
        .unwrap_or_default();
    let identifier = data.get("identifier").and_then(Value::as_object).map(|specs| specs.iter().filter_map(|(name, spec)| Field::from_spec(name, spec).ok()).collect());

    Ok(Definition {
        key: key.to_owned(),
        plural: data.get("plural").map(crate::routes::scalar).unwrap_or_else(|| crate::naming::plural(key)),
        label: data.get("label").map(crate::routes::scalar).unwrap_or_default(),
        about: data.get("about").map(crate::routes::scalar).unwrap_or_default(),
        channels: strings(data.get("channels")),
        apps: strings(data.get("apps")),
        operations,
        access: data.get("access").and_then(Value::as_str).map(str::to_owned),
        tenant_column,
        fields,
        filters,
        sort: data.get("sort").map(|sort| strings(Some(sort))),
        title: data.get("title").map(|title| strings(Some(title))),
        hints: data.get("hints").and_then(Value::as_object).cloned().unwrap_or_default(),
        identifier,
    })
}

/// The fields read off the table (PHP `TableFields::columnSpecs`).
async fn table_specs(data: &Map<String, Value>, resource: &dyn Resource, tenant_column: Option<&str>) -> laravel::Result<Vec<(String, Value)>> {
    let model = resource.model();
    let columns = schema::columns(model.table).await?;
    let foreign = schema::foreign_keys(model.table).await?;
    let internal = strings(data.get("internal"));
    let read_only = strings(data.get("readOnly"));
    let create_only = strings(data.get("createOnly"));
    let write_only = strings(data.get("writeOnly"));
    let filterable = strings(data.get("filterable"));
    let timestamps = if model.timestamps { vec!["created_at", "updated_at"] } else { Vec::new() };

    let mut specs = Vec::new();
    for column in columns.values() {
        let name = column.name.as_str();
        if name == "id"
            || Some(name) == tenant_column
            || name == "deleted_at"
            || name == "custom_attributes"
            || model.hidden.contains(&name)
            || internal.iter().any(|known| known == name)
        {
            continue;
        }
        if timestamps.contains(&name) {
            specs.push((name.to_owned(), json!({ "type": "datetime", "readOnly": true, "sortable": true })));
            continue;
        }
        let reference = foreign.get(name).and_then(|table| super::key_of_table(table));
        let mut spec = column_spec(model, column, reference);
        if write_only.iter().any(|known| known == name) || (is_secret(name) && !read_only.iter().any(|known| known == name)) {
            spec.insert("writeOnly".to_owned(), json!(true));
        }
        if create_only.iter().any(|known| known == name) {
            spec.insert("createOnly".to_owned(), json!(true));
        } else if read_only.iter().any(|known| known == name) || model.guards(name) {
            spec.insert("readOnly".to_owned(), json!(true));
        }
        if spec.get("readOnly") == Some(&json!(true)) {
            spec.remove("max");
        } else {
            let required = !column.nullable && column.default.is_none() && !column.auto_increment && !model.defaults.iter().any(|(known, _)| *known == name);
            spec.insert(if required { "required" } else { "nullable" }.to_owned(), json!(true));
        }
        if filterable.iter().any(|known| known == name) {
            spec.insert("filterable".to_owned(), json!(true));
        }
        let ty = spec.get("type").and_then(Value::as_str).unwrap_or_default();
        if !matches!(ty, "map" | "mixed") && !column.is_long_text() {
            spec.insert("sortable".to_owned(), json!(true));
        }
        specs.push((name.to_owned(), Value::Object(spec)));
    }
    Ok(specs)
}

/// The spec of one column (PHP `TableFields::columnSpec`).
pub fn column_spec(model: &super::Model, column: &schema::Column, reference: Option<String>) -> Map<String, Value> {
    let mut spec = Map::new();
    if let Some(reference) = reference {
        spec.insert("type".to_owned(), json!("reference"));
        spec.insert("resource".to_owned(), json!(reference));
        return spec;
    }
    let cast = model.cast(&column.name);
    if let Some(super::Cast::Enum(values)) = cast {
        spec.insert("type".to_owned(), json!("enum"));
        spec.insert("values".to_owned(), json!(values));
        return spec;
    }
    if let Some(values) = column.ty.strip_prefix("enum(").and_then(|rest| rest.strip_suffix(')')) {
        let values: Vec<String> = values.split(',').map(|value| value.trim().trim_matches(|c| c == '\'' || c == '"').to_owned()).collect();
        spec.insert("type".to_owned(), json!("enum"));
        spec.insert("values".to_owned(), json!(values));
        return spec;
    }
    let ty = match cast {
        Some(super::Cast::Array) => "map",
        Some(super::Cast::Boolean) => "boolean",
        Some(super::Cast::Date) => "date",
        Some(super::Cast::DateTime) => "datetime",
        Some(super::Cast::Integer) => "integer",
        Some(super::Cast::Float) => "number",
        _ if matches!(column.type_name.as_str(), "json" | "jsonb") => "map",
        _ => match schema::list_type(column) {
            Some("bool") => "boolean",
            Some("date") => "date",
            Some("datetime") => "datetime",
            Some("number") if matches!(column.type_name.as_str(), "decimal" | "numeric" | "float" | "double" | "real") => "number",
            Some("number") => "integer",
            _ => "string",
        },
    };
    spec.insert("type".to_owned(), json!(ty));
    if ty == "string"
        && column.ty.starts_with("varchar(")
        && let Some(length) = column.length()
    {
        spec.insert("max".to_owned(), json!(length));
    }
    spec
}

/// The fields of the screens that are no column (PHP `ScreenFields::derive`).
fn screen_specs(resource: &dyn Resource, columns: &[String]) -> Vec<(String, Value)> {
    let (detail, lists) = screens_of(resource);
    let mut specs: Vec<(String, Value)> = Vec::new();
    let takes = |name: &str, specs: &Vec<(String, Value)>| {
        !name.is_empty()
            && name != "id"
            && name != super::VERSION
            && !name.contains('.')
            && name != "custom_attributes"
            && !columns.iter().any(|column| column == name)
            && !specs.iter().any(|(known, _)| known == name)
    };
    let read_only = |ty: &str| json!({ "type": ty, "nullable": true, "readOnly": true });

    let fields = detail.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    crate::naming::walk_fields(&fields, &mut |field| {
        let Some(name) = field.get("name").and_then(Value::as_str).map(|name| crate::naming::unbind(name).to_owned()) else {
            return;
        };
        if !takes(&name, &specs) {
            return;
        }
        let ty = field.get("type").and_then(Value::as_str).unwrap_or("text");
        let base = match ty {
            "checkbox" | "toggle" => "boolean",
            "number" | "currency" => "number",
            "date" => "date",
            "datetime" => "datetime",
            _ => "string",
        };
        let mut spec = super::relation_fields::bound_spec(ty, field).unwrap_or_else(|| read_only(base));
        if let Some(help) = field.get("helpText").and_then(Value::as_str).filter(|help| !help.is_empty())
            && let Some(map) = spec.as_object_mut()
            && !map.contains_key("description")
        {
            map.insert("description".to_owned(), json!(help));
        }
        specs.push((name, spec));
    });
    for list in &lists {
        for column in list.get("columns").and_then(Value::as_array).into_iter().flatten() {
            let Some(name) = column.get("field").and_then(Value::as_str) else {
                continue;
            };
            if name == "action" || !takes(name, &specs) {
                continue;
            }
            let ty = match column.get("type").and_then(Value::as_str).unwrap_or_default() {
                "boolean" | "checkbox" => "boolean",
                "number" | "currency" => "number",
                "date" => "date",
                "datetime" => "datetime",
                _ => "string",
            };
            specs.push((name.to_owned(), read_only(ty)));
        }
    }
    for name in conditioned(&detail) {
        if takes(&name, &specs) {
            specs.push((name, read_only("mixed")));
        }
    }
    specs
}

/// The field a relation path (`customer.name`) reads: the field of the
/// related resource, or a column of a related model without one.
pub async fn relation_field(resource: &dyn Resource, path: &str) -> laravel::Result<Option<Field>> {
    if !path.contains('.') || path.starts_with("custom_attributes.") {
        return Ok(None);
    }
    let (relation_name, column) = path.split_once('.').expect("checked");
    if column.contains('.') {
        return Ok(None);
    }
    let Some(relation) = resource.model().relation(relation_name) else {
        return Ok(None);
    };
    if matches!(relation.kind, super::RelationKind::HasMany { .. }) {
        return Ok(None);
    }
    let related = relation.model;
    if column == "id" {
        return Ok(Some(Field::integer("id")));
    }
    if let Some((key, owner)) = super::claims_of(related.class).into_iter().next() {
        let definition = of(&key, owner.as_ref()).await?;
        return Ok(definition.fields.iter().find(|field| field.name == column && field.ty != FieldType::Object).cloned());
    }
    let mut allowed = resource.related_columns(relation_name);
    if related.class.ends_with("\\NoerdUser") || related.class.ends_with("\\NoerdTenant") {
        allowed.push("name");
    }
    if related.hidden.contains(&column) || !allowed.contains(&column) {
        return Ok(None);
    }
    let columns = schema::columns(related.table).await?;
    Ok(columns.get(column).and_then(|spec| Field::from_spec(column, &Value::Object(column_spec(related, spec, None))).ok()))
}
