//! The entries of the setup collections, validated against their collection definition (PHP
//! `NoerdCollectionEntryResource`, `NoerdCollectionEntry`, `SetupCollectionService::getCollectionFields()`,
//! `SetupFieldTypeConverter`).

use std::sync::LazyLock;

use indexmap::IndexMap;
use laravel::db::{self, col};
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::resources::call::Call;
use crate::resources::model::{Cast, ModelSpec};
use crate::resources::{BoxFuture, Record, Resource, ResourceError, Result, gateway, layout, scalar_value};

const TABLE: &str = "noerd_collection_entries";
const COLLECTIONS: &str = "noerd_collections";
const TRANSLATABLE: [&str; 3] = ["translatableText", "translatableRichText", "translatableTextarea"];

/// The client names the definition file: only a bare identifier, or it reads any `.yml` on the filesystem.
static KEY_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").expect("key pattern"));
static SEARCH_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_]+$").expect("search key"));

pub struct NoerdCollectionEntryResource;

/// The definition of the collection $key (PHP `SetupCollectionService::getCollectionFields()`), its fields a list.
pub fn definition(key: &str) -> Option<Map<String, Value>> {
    if !KEY_PATTERN.is_match(key) {
        return None;
    }
    let path = crate::app_configs::loader::host_root().join("setup/collections").join(format!("{key}.yml"));
    if !path.is_file() {
        return None;
    }
    let mut definition = match crate::app_configs::loader::parse_file(&path).ok()? {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let fields = match definition.get("fields") {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(map)) => map.values().cloned().collect(),
        _ => Vec::new(),
    };
    definition.insert("fields".into(), Value::Array(fields));
    Some(definition)
}

fn fields_of(definition: Option<&Map<String, Value>>) -> Vec<Value> {
    definition.and_then(|definition| definition.get("fields")).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// PHP `schemaOf()`: the definition the address names, or 404.
fn schema_of(key: Option<&Value>) -> Result<Map<String, Value>> {
    match key {
        Some(Value::String(key)) if KEY_PATTERN.is_match(key) => definition(&key.to_lowercase()).ok_or(ResourceError::NotFound),
        _ => Err(ResourceError::NotFound),
    }
}

fn type_of(field: &Value) -> Option<&str> {
    field.get("type").and_then(Value::as_str)
}

fn name_of(field: &Value) -> Option<&str> {
    field.get("field").and_then(Value::as_str).filter(|name| !name.is_empty())
}

fn binds_value(field: &Value) -> bool {
    name_of(field).is_some() && !matches!(type_of(field), Some("button" | "spacer" | "block"))
}

fn text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(flag)) => Some(if *flag { "1" } else { "" }.to_owned()),
        _ => None,
    }
}

/// What names the entry: the first value of its data (PHP `entryTitle()`).
fn entry_title(data: &Value) -> Option<String> {
    let Value::Object(data) = data else { return None };
    for value in data.values() {
        let value = match value {
            Value::Object(map) => map.values().next(),
            Value::Array(items) => items.first(),
            other => Some(other),
        };
        if let Some(text) = text(value).filter(|text| !text.is_empty()) {
            return Some(text);
        }
    }
    None
}

/// PHP `NoerdLanguage::activeCodes()`.
async fn active_codes(tenant_id: i64) -> laravel::Result<Vec<String>> {
    db::table("noerd_languages")
        .filter(col("tenant_id").eq(tenant_id) & col("is_active").eq(true))
        .order_by(col("is_default").desc())
        .order_by("sort_order")
        .pluck("code")
        .await
}

/// The lowercased codes a translatable value may be keyed by; deactivated languages keep theirs.
async fn language_codes(tenant_id: i64) -> laravel::Result<Vec<String>> {
    let mut codes: Vec<String> = db::table("noerd_languages").filter(col("tenant_id").eq(tenant_id)).pluck("code").await?;
    if codes.is_empty() {
        codes.push("en".into());
        for locale in crate::formatting::SUPPORTED_LOCALES {
            codes.push(locale.to_owned());
            codes.push(locale.split('-').next().unwrap_or(locale).to_owned());
        }
    }
    let mut unique: Vec<String> = Vec::new();
    for code in codes.into_iter().map(|code| code.to_lowercase()) {
        if !unique.contains(&code) {
            unique.push(code);
        }
    }
    Ok(unique)
}

/// A plain map like `{min: 1}` is no translation although its keys look like language codes.
fn is_language_map(value: &Map<String, Value>, codes: &[String]) -> bool {
    !value.is_empty() && value.iter().all(|(key, translation)| codes.contains(&key.to_lowercase()) && !translation.is_array() && !translation.is_object())
}

/// Entry data after the field types of a collection changed (PHP `SetupFieldTypeConverter::convertCollectionData()`).
async fn convert_collection_data(tenant_id: i64, data: Map<String, Value>, key: &str) -> laravel::Result<Map<String, Value>> {
    let Some(definition) = definition(key).filter(|definition| definition.contains_key("fields")) else {
        return Ok(data);
    };
    let codes = language_codes(tenant_id).await?;
    let mut converted = data.clone();
    for field in fields_of(Some(&definition)) {
        let name = field.get("field").map(crate::routes::scalar).unwrap_or_default();
        let Some(current) = data.get(&name) else { continue };
        let translatable = TRANSLATABLE.contains(&type_of(&field).unwrap_or("text"));
        let value = match current {
            Value::Object(map) if is_language_map(map, &codes) => {
                if translatable {
                    current.clone()
                } else {
                    let default = crate::formatting::default_language_code(Some(tenant_id)).await?;
                    let filled = |value: &&Value| !value.is_null() && value.as_str() != Some("");
                    map.get(&default).filter(filled).or_else(|| map.values().find(filled)).cloned().unwrap_or(json!(""))
                }
            }
            _ if translatable => {
                let mut active = active_codes(tenant_id).await?;
                if active.is_empty() {
                    active.push("en".into());
                }
                let text = text(Some(current)).unwrap_or_default();
                Value::Object(active.into_iter().map(|code| (code, json!(text))).collect())
            }
            _ => current.clone(),
        };
        converted.insert(name, value);
    }
    Ok(converted)
}

/// The data of an entry as its definition allows it: validated, converted, only the declared keys (PHP `entryData()`).
async fn entry_data(call: &Call, key: &str, values: Map<String, Value>) -> Result<Map<String, Value>> {
    let definition = definition(key);
    let fields = fields_of(definition.as_ref());
    let state = Value::Object(values.clone());
    let mut rules: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut labels = Map::new();
    collect_rules(call, &fields, &state, &mut rules, &mut labels);
    rules.retain(|_, rules| !rules.is_empty());
    let mut input = Map::new();
    input.insert("data".into(), state);
    gateway::validate(call, &input, &rules, &labels)?;

    let mut declared: Vec<String> = Vec::new();
    layout::walk(&fields, &mut |field| {
        if let Some(name) = name_of(field)
            && !matches!(type_of(field), Some("button" | "spacer"))
        {
            declared.push(name.split('.').next().unwrap_or(name).to_owned());
        }
    });
    let mut converted = convert_collection_data(call.tenant_id(), values, key).await?;
    converted.retain(|name, _| declared.contains(name));
    Ok(converted)
}

fn collect_rules(call: &Call, fields: &[Value], state: &Value, rules: &mut IndexMap<String, Vec<String>>, labels: &mut Map<String, Value>) {
    for field in fields {
        if !field.is_object() || !layout::visible_on(field, state) {
            continue;
        }
        if type_of(field) == Some("block") {
            let children = field.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
            collect_rules(call, &children, state, rules, labels);
            continue;
        }
        let Some(name) = name_of(field) else { continue };
        if matches!(type_of(field), Some("button" | "spacer")) || layout::is_computed(field) {
            continue;
        }
        let path = format!("data.{name}");
        rules.insert(path.clone(), gateway::field_rules(field, &[], &Value::Null));
        let label = call.t(&field.get("label").map(crate::routes::scalar).unwrap_or_default());
        if label.is_empty() {
            labels.shift_remove(&path);
        } else {
            labels.insert(path, json!(label));
        }
    }
}

fn integer(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number.as_i64().unwrap_or_else(|| number.as_f64().unwrap_or_default() as i64),
        Some(Value::String(text)) => crate::format::numeric(&json!(text)).map_or(0, |number| number as i64),
        Some(Value::Bool(flag)) => i64::from(*flag),
        _ => 0,
    }
}

/// The key of the entry's collection, in lower case.
fn collection_of(record: &Record) -> Option<String> {
    record.get("collection").and_then(|collection| collection.get("collection_key")).and_then(Value::as_str).map(str::to_lowercase)
}

impl Resource for NoerdCollectionEntryResource {
    fn key(&self) -> &'static str {
        "noerd_collection_entry"
    }

    fn model(&self) -> ModelSpec {
        ModelSpec::noerd("Noerd\\Models\\NoerdCollectionEntry", TABLE).cast("data", Cast::Json)
    }

    fn list_yaml(&self) -> Option<&'static str> {
        Some("noerd::setup-collections-list")
    }

    fn detail_yaml(&self) -> Option<&'static str> {
        Some("noerd::setup-collection-detail")
    }

    fn contract(&self) -> Value {
        json!({
            "label": "setup collection entry",
            "fields": {
                "collection": {
                    "type": "string",
                    "required": true,
                    "createOnly": true,
                    "filterable": true,
                    "description": "The key of the collection definition, e.g. units.",
                    "max": 255,
                },
                "sort": { "type": "integer", "nullable": true, "sortable": true },
                "data": { "type": "map", "nullable": true, "description": "The values of the fields the collection definition declares." },
                "updated_at": { "type": "datetime", "sortable": true },
                "entry_title": { "type": "string", "readOnly": true, "description": "What names the entry: the first value of its data." },
            },
        })
    }

    /// PHP `eagerLoads()`: the collection of every entry.
    fn load<'a>(&'a self, call: &'a Call, records: &'a mut [Record]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let ids: Vec<i64> = records.iter().filter_map(|record| record.get("setup_collection_id").and_then(|id| crate::format::numeric(id))).map(|id| id as i64).collect();
            let collections = crate::resources::rows_by_id(COLLECTIONS, &ids, Some(call.tenant_id())).await?;
            for record in records.iter_mut() {
                let id = record.get("setup_collection_id").and_then(|id| crate::format::numeric(id)).map(|id| id as i64);
                let found = collections.iter().find(|row| row.get("id").and_then(Value::as_i64) == id).cloned();
                record.insert("collection".into(), found.map_or(Value::Null, Value::Object));
            }
            Ok(())
        })
    }

    fn current_value(&self, _call: &Call, record: &Record, field: &str) -> Value {
        match field {
            "collection" => collection_of(record).map_or(Value::Null, Value::String),
            "entry_title" => entry_title(record.get("data").unwrap_or(&Value::Null)).map_or(Value::Null, Value::String),
            _ => crate::link::data_get(&Value::Object(record.clone()), field).cloned().unwrap_or(Value::Null),
        }
    }

    fn apply_filters(&self, call: &Call, mut query: db::Builder, filters: &Map<String, Value>) -> db::Builder {
        if let Some(Value::String(collection)) = filters.get("collection")
            && !collection.is_empty()
        {
            let parents = db::table(COLLECTIONS).select(["id"]).filter(col("tenant_id").eq(call.tenant_id()) & col("collection_key").eq(collection.to_uppercase()));
            query = query.filter(col(call.model.qualify("setup_collection_id")).is_in(parents));
        }
        for filter in call.list_filters().into_iter().filter(|filter| filter.name != "collection") {
            if let Some(value) = filters.get(&filter.name).filter(|value| !value.is_null()) {
                query = query.filter(col(call.model.qualify(&filter.name)).eq(scalar_value(value)));
            }
        }
        query
    }

    /// Search every text value in `data`, in every active language.
    fn apply_search(&self, call: &Call, query: db::Builder, search: &str, _columns: &[String], filters: &Map<String, Value>) -> db::Builder {
        let search = search.trim();
        if search.is_empty() {
            return query;
        }
        let escaped = format!("%{}%", search.replace('!', "!!").replace('%', "!%").replace('_', "!_"));
        let mut keys: Vec<String> = Vec::new();
        if let Some(Value::String(collection)) = filters.get("collection") {
            layout::walk(&fields_of(definition(collection).as_ref()), &mut |field| {
                let key = field.get("field").and_then(Value::as_str).unwrap_or_default();
                if type_of(field) != Some("image") && SEARCH_KEY.is_match(key) && !keys.iter().any(|known| known == key) {
                    keys.push(key.to_owned());
                }
            });
        }
        // No searchable field: an empty group would match every entry.
        if keys.is_empty() {
            return query.filter(db::raw!("1 = 0"));
        }
        let tenant_id = call.tenant_id();
        let mut terms = Vec::new();
        for key in &keys {
            let path = format!("$.{key}");
            let (direct, translated) = (escaped.clone(), escaped.clone());
            terms.push(db::raw!("JSON_EXTRACT(noerd_collection_entries.data, {path}) LIKE {direct} ESCAPE '!'"));
            // Every active language whose code is plain letters (PHP filters `NoerdLanguage::activeCodes()` so).
            terms.push(db::raw!(
                "EXISTS (SELECT 1 FROM noerd_languages AS search_languages WHERE search_languages.tenant_id = {tenant_id} AND search_languages.is_active = 1 AND CHAR_LENGTH(search_languages.code) BETWEEN 2 AND 5 AND search_languages.code NOT REGEXP '[^a-zA-Z]' AND JSON_EXTRACT(noerd_collection_entries.data, CONCAT({path}, '.', search_languages.code)) LIKE {translated} ESCAPE '!')"
            ));
        }
        query.filter(db::any(terms))
    }

    fn order(&self, call: &Call, query: db::Builder, sort: Option<&str>, direction: &str) -> db::Builder {
        match sort {
            Some(sort) if call.resource_sort_columns().iter().any(|column| column == sort) => {
                let column = call.model.qualify(sort);
                let ordered = if direction == "desc" { query.order_by(col(column).desc()) } else { query.order_by(col(column).asc()) };
                ordered.order_by(col(call.model.qualify("id")).asc())
            }
            Some(_) => query.order_by(col(call.model.qualify("id")).desc()),
            None => query.order_by(col(call.model.qualify("sort")).asc()).order_by(col(call.model.qualify("created_at")).desc()),
        }
    }

    fn defaults<'a>(&'a self, _call: &'a Call, _given: &'a Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async { Ok(Record::from_iter([("sort".to_owned(), json!(0))])) })
    }

    /// A column per field of the collection the address names, in the language chosen above the list.
    fn list_layout<'a>(&'a self, call: &'a Call, config: Value, query: &'a Map<String, Value>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let definition = schema_of(query.get("collection"))?;
            let tenant_id = call.tenant_id();
            let active = active_codes(tenant_id).await?;
            if let Some(Value::String(chosen)) = query.get("filter").and_then(|filter| filter.get("language"))
                && active.contains(chosen)
            {
                call.ctx().session.put(crate::formatting::SELECTED_LANGUAGE, chosen.clone());
            }

            let mut columns: Vec<Value> = Vec::new();
            layout::walk(&fields_of(Some(&definition)), &mut |field| {
                if binds_value(field) {
                    let kind = type_of(field).unwrap_or("text");
                    let width = match kind {
                        "image" => 0.8,
                        "translatableText" => 1.2,
                        "translatableTextarea" => 1.5,
                        _ => 1.0,
                    };
                    columns.push(json!({
                        "field": format!("data.{}", name_of(field).unwrap_or_default()),
                        "label": field.get("label").map(crate::routes::scalar).unwrap_or_default(),
                        "type": if kind == "image" { "boolCheck" } else { "text" },
                        "translatable": kind.starts_with("translatable"),
                        "width": width,
                    }));
                }
            });
            columns.push(json!({ "field": "sort", "label": "Sort Order", "type": "number", "width": 0.6 }));
            columns.push(json!({ "field": "updated_at", "label": "Last Modified", "type": "datetime", "width": 0.6 }));

            let mut config = match config {
                Value::Object(map) => map,
                _ => Map::new(),
            };
            let title = definition.get("listTitle").filter(|title| !title.is_null()).or_else(|| definition.get("title").filter(|title| !title.is_null())).cloned().unwrap_or(json!(""));
            config.insert("title".into(), title);
            config.insert("defaultSort".into(), json!({ "field": "sort", "direction": "asc" }));
            config.insert("actions".into(), json!([{ "label": "New Entry", "route": "noerd.collections.create", "arguments": { "collection": "$collection" } }]));
            config.insert(
                "filters".into(),
                json!([{
                    "field": "language",
                    "label": "Language",
                    "options": { "picklist": crate::picklists::ACTIVE_LANGUAGES },
                    "default": crate::formatting::selected_language_code(call.ctx()).await?,
                }]),
            );
            config.insert("columns".into(), Value::Array(columns));
            Ok(Value::Object(config))
        })
    }

    /// The form the definition of the collection describes; an entry only under its own collection.
    fn detail_layout<'a>(&'a self, call: &'a Call, layout_yaml: Value, query: &'a Map<String, Value>, model_id: Option<&'a str>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let key = query.get("collection");
            let definition = schema_of(key)?;
            if let Some(model_id) = model_id {
                let id = model_id.parse::<i64>().unwrap_or_default();
                let own: Option<i64> = db::table(TABLE).filter(col("id").eq(id) & col("tenant_id").eq(call.tenant_id())).value("setup_collection_id").await?;
                let own_key: Option<String> = match own {
                    Some(parent) => db::table(COLLECTIONS).filter(col("id").eq(parent) & col("tenant_id").eq(call.tenant_id())).value("collection_key").await?,
                    None => None,
                };
                let wanted = key.and_then(Value::as_str).unwrap_or_default().to_lowercase();
                if own_key.is_none_or(|own| own.to_lowercase() != wanted) {
                    return Err(ResourceError::NotFound);
                }
            }

            let languages = crate::table::rows(
                &db::table("noerd_languages")
                    .select(["code", "name"])
                    .filter(col("tenant_id").eq(call.tenant_id()) & col("is_active").eq(true))
                    .order_by(col("is_default").desc())
                    .order_by("sort_order"),
            )
            .await?;
            let first = if languages.len() > 1 {
                json!({
                    "type": "languageSwitch",
                    "span": 9,
                    "languages": languages.iter().map(|language| json!({
                        "code": language.get("code").map(crate::routes::scalar).unwrap_or_default(),
                        "name": language.get("name").map(crate::routes::scalar).unwrap_or_default(),
                    })).collect::<Vec<_>>(),
                    "url": crate::routes::url_with("noerd.language.select", &[]).unwrap_or_default(),
                })
            } else {
                json!({ "type": "spacer", "span": 9 })
            };
            let mut fields = vec![first, json!({ "field": "sort", "label": "Sort Order", "type": "number", "span": 3 })];
            fields.extend(layout::map_fields(&fields_of(Some(&definition)), &mut |mut field| {
                if binds_value(&field) {
                    let name = format!("data.{}", name_of(&field).unwrap_or_default());
                    field["field"] = json!(name);
                }
                field
            }));

            let mut layout_yaml = match layout_yaml {
                Value::Object(map) => map,
                _ => Map::new(),
            };
            layout_yaml.insert("title".into(), definition.get("title").filter(|title| !title.is_null()).cloned().unwrap_or(json!("Entry")));
            layout_yaml.insert("fields".into(), Value::Array(fields));
            Ok(Value::Object(layout_yaml))
        })
    }

    fn perform_create<'a>(&'a self, call: &'a Call, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            let key = data.get("collection").map(crate::routes::scalar).unwrap_or_default().to_lowercase();
            let upper = key.to_uppercase();
            let found: Option<i64> = db::table(COLLECTIONS).filter(col("tenant_id").eq(call.tenant_id()) & col("collection_key").eq(upper.clone())).order_by("id").value("id").await?;
            let parent = match found {
                Some(id) => id,
                None => {
                    let name = definition(&key).and_then(|definition| text(definition.get("listTitle"))).unwrap_or_else(|| {
                        let mut chars = key.chars();
                        chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
                    });
                    let now = laravel::now().strftime("%Y-%m-%d %H:%M:%S").to_string();
                    let mut row = Map::new();
                    row.insert("collection_key".into(), json!(upper));
                    row.insert("name".into(), json!(name));
                    row.insert("tenant_id".into(), json!(call.tenant_id()));
                    row.insert("created_at".into(), json!(now));
                    row.insert("updated_at".into(), json!(now));
                    db::table(COLLECTIONS).insert_get_id(crate::table::values(&row), "id").await?
                }
            };
            let values = data.get("data").and_then(Value::as_object).cloned().unwrap_or_default();
            let mut row = Record::new();
            row.insert("setup_collection_id".into(), json!(parent));
            row.insert("data".into(), Value::Object(entry_data(call, &key, values).await?));
            row.insert("sort".into(), json!(integer(data.get("sort"))));
            Ok(gateway::insert(call, row).await?)
        })
    }

    fn perform_update<'a>(&'a self, call: &'a Call, record: Record, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            let key = collection_of(&record).unwrap_or_default();
            let mut changes = Record::new();
            let entry = match data.get("data") {
                Some(given) => entry_data(call, &key, given.as_object().cloned().unwrap_or_default()).await?,
                // Saving converts the stored data too (PHP `NoerdCollectionEntry::saving`).
                None => match record.get("data") {
                    Some(Value::Object(stored)) => convert_collection_data(call.tenant_id(), stored.clone(), &key).await?,
                    _ => Map::new(),
                },
            };
            if data.contains_key("data") || record.get("data").is_some_and(Value::is_object) {
                changes.insert("data".into(), Value::Object(entry));
            }
            if data.contains_key("sort") {
                changes.insert("sort".into(), json!(integer(data.get("sort"))));
            }
            Ok(gateway::update_row(call, &record, changes).await?)
        })
    }

    /// An entry is referenced by its values, never by its id, so nothing blocks deleting it.
    fn perform_delete<'a>(&'a self, call: &'a Call, record: &'a Record) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            gateway::delete_row(call, record).await?;
            Ok(())
        })
    }
}

/// The collections of the setup as navigation entries, for administrators (PHP `SetupCollectionsNavigationProvider`).
pub async fn navigation(ctx: crate::Ctx) -> laravel::Result<Vec<Value>> {
    if !crate::routes::has("noerd.collections.index") || !ctx.is_admin().await? {
        return Ok(Vec::new());
    }
    let directory = crate::app_configs::loader::host_root().join("setup/collections");
    let mut definitions: Vec<(String, String)> = Vec::new();
    for entry in std::fs::read_dir(&directory).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("yml") {
            continue;
        }
        let Some(filename) = path.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned) else {
            continue;
        };
        let Ok(Value::Object(content)) = crate::app_configs::loader::parse_file(&path) else {
            continue;
        };
        if content.is_empty() {
            continue;
        }
        let title = content.get("listTitle").filter(|title| !title.is_null()).map_or_else(|| filename.clone(), crate::routes::scalar);
        definitions.push((filename, title));
    }
    definitions.sort_by_key(|(_, title)| title.to_lowercase());
    Ok(definitions
        .into_iter()
        .map(|(filename, title)| {
            json!({
                "key": filename,
                "title": title,
                "url": crate::routes::url_with("noerd.collections.index", &[("collection", json!(filename))]),
                "icon": "archive",
            })
        })
        .collect())
}
