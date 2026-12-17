//! Reading and writing the records of a resource (PHP `ResourceGateway`,
//! `RecordReader`, `RecordWriter`, `FieldRules`, `ValidatesInput`).

use std::sync::Mutex;

use indexmap::IndexMap;
use laravel::db::{self, Builder, col};
use serde_json::{Map, Value, json};

use super::call::{Call, SCREEN};
use super::definition::Operation;
use super::field::Field;
use super::layout::{self, ResourceLayout};
use super::model::Column;
use super::{Record, ResourceError, Result};
use crate::link::{data_get, data_set};

pub const DEFAULT_PER_PAGE: i64 = 30;
pub const MAX_PER_PAGE: i64 = 100;
pub const SCREEN_MAX_PER_PAGE: i64 = 200;
pub const VERSION: &str = "version";

/// One page of records (PHP `LengthAwarePaginator`).
#[derive(Clone, Debug)]
pub struct Page {
    pub rows: Vec<Record>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
}

impl Page {
    pub fn empty(per_page: i64) -> Self {
        Self { rows: Vec::new(), total: 0, page: 1, per_page }
    }

    pub fn last_page(&self) -> i64 {
        ((self.total + self.per_page - 1) / self.per_page.max(1)).max(1)
    }

    pub fn first_item(&self) -> Option<i64> {
        (!self.rows.is_empty()).then(|| (self.page - 1) * self.per_page + 1)
    }

    pub fn last_item(&self) -> Option<i64> {
        self.first_item().map(|first| first + self.rows.len() as i64 - 1)
    }

    pub fn has_more_pages(&self) -> bool {
        self.page < self.last_page()
    }
}

/// Whether the call may do $operation (PHP `ResourceGateway::within()`).
pub async fn authorize(call: &Call, operation: Operation) -> Result<()> {
    if offers_on(call, operation) && call.permits(operation).await? {
        return Ok(());
    }
    Err(ResourceError::Forbidden(call.t("This action is unauthorized.")))
}

/// PHP `Resource::offersOn()`.
pub fn offers_on(call: &Call, operation: Operation) -> bool {
    if !call.definition.operations.contains(&operation) || !call.opens_channel(call.context.channel) {
        return false;
    }
    if call.context.channel == SCREEN {
        return true;
    }
    let channel = call.context.channel;
    let list = call.resource.list_yaml().and_then(|component| crate::app_configs::loader::opens_on("list", component, channel, None));
    let detail = call.resource.detail_yaml().and_then(|component| crate::app_configs::loader::opens_on("detail", component, channel, None));
    match operation {
        Operation::List => list.or(detail).unwrap_or(true),
        Operation::Delete => detail.or(list).unwrap_or(true),
        _ => detail.or(list).unwrap_or(true),
    }
}

/// `''` → `null`, everywhere (PHP `ValidatesInput::clean()`).
pub fn clean(value: Value) -> Value {
    match value {
        Value::String(text) if text.is_empty() => Value::Null,
        Value::Array(items) => Value::Array(items.into_iter().map(clean).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, clean(value))).collect()),
        other => other,
    }
}

fn clean_map(map: &Map<String, Value>) -> Map<String, Value> {
    match clean(Value::Object(map.clone())) {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// Validate $data against $rules in the call's language; the valid values in input order.
pub fn validate(call: &Call, data: &Map<String, Value>, rules: &IndexMap<String, Vec<String>>, labels: &Map<String, Value>) -> Result<Map<String, Value>> {
    let locale = call.context.ctx.locale.clone();
    let validated = run_validator(data, rules, &Map::new(), labels, &locale).map_err(ResourceError::Validation)?;
    Ok(in_input_order(validated, data))
}

fn in_input_order(validated: Map<String, Value>, input: &Map<String, Value>) -> Map<String, Value> {
    let mut ordered = Map::new();
    for (key, value) in input {
        if let Some(valid) = validated.get(key) {
            let valid = match (valid, value) {
                (Value::Object(valid), Value::Object(value)) => Value::Object(in_input_order(valid.clone(), value)),
                _ => valid.clone(),
            };
            ordered.insert(key.clone(), valid);
        }
    }
    for (key, value) in validated {
        ordered.entry(key).or_insert(value);
    }
    ordered
}

/// The validated list input (PHP `RecordReader::validateListInput()`).
pub fn validate_list_input(call: &Call, input: &Map<String, Value>) -> Result<Map<String, Value>> {
    let view = input.get("view").and_then(Value::as_str).filter(|view| !view.is_empty());
    let offered = call.list_filters_of(view)?;
    let max = if call.context.channel == SCREEN { SCREEN_MAX_PER_PAGE } else { MAX_PER_PAGE };
    let mut rules: IndexMap<String, Vec<String>> = IndexMap::new();
    let strings = |items: &[&str]| items.iter().map(|item| (*item).to_owned()).collect::<Vec<_>>();
    rules.insert("search".into(), strings(&["nullable", "string", "max:255"]));
    rules.insert("view".into(), strings(&["nullable", "string", "max:255"]));
    rules.insert("sort".into(), vec!["nullable".into(), "string".into(), format!("in:{}", call.sort_columns(view)?.join(","))]);
    rules.insert("direction".into(), strings(&["nullable", "in:asc,desc"]));
    rules.insert("page".into(), strings(&["nullable", "integer", "min:1"]));
    rules.insert("per_page".into(), vec!["nullable".into(), "integer".into(), "min:1".into(), format!("max:{max}")]);
    rules.insert("filters".into(), strings(&["nullable", "array"]));
    rules.insert("column_filters".into(), strings(&["nullable", "array"]));
    rules.insert("column_filters.*".into(), strings(&["nullable", "string", "max:255"]));
    for filter in &offered {
        for (name, filter_rules) in filter.validation_rules(false, "filters.") {
            rules.entry(name).or_insert(filter_rules);
        }
    }
    let mut validated = validate(call, &clean_map(input), &rules, &Map::new())?;
    if let Some(Value::Object(filters)) = validated.get_mut("filters") {
        filters.retain(|name, _| offered.iter().any(|filter| filter.name == *name));
    }
    Ok(validated)
}

/// PHP `RecordReader::query()`.
pub fn query(call: &Call, search: Option<&str>, filters: &Map<String, Value>, view: Option<&str>) -> Result<Builder> {
    let resource = &call.resource;
    let mut query = resource.new_query(call).select([format!("{}.*", call.model.table)]);
    query = resource.apply_filters(call, query, filters);
    let list = call.list(view)?;
    for scope in &list.required_scopes {
        let missing = match filters.get(scope) {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.is_empty(),
            Some(Value::Array(items)) => items.is_empty(),
            _ => false,
        };
        if missing {
            query = query.filter(db::raw!("1 = 0"));
        }
    }
    if let Some(search) = search.map(str::trim).filter(|search| !search.is_empty()) {
        query = resource.apply_search(call, query, search, &list.search_columns, filters);
    }
    Ok(query)
}

fn apply_column_filters(call: &Call, mut query: Builder, filters: &Map<String, Value>, view: Option<&str>) -> Result<Builder> {
    let types = call.column_filter_types();
    for (field, raw) in filters {
        if !call.may_filter_by(field, view)? {
            continue;
        }
        let relation_field = if types.contains_key(field) { None } else { call.relation_field(field) };
        let kind = types.get(field).and_then(Value::as_str).map(str::to_owned).or_else(|| relation_field.as_ref().map(|field| field.filter_type().to_owned()));
        let (Some(raw), Some(kind)) = (raw.as_str().filter(|raw| !raw.trim().is_empty()), kind) else {
            continue;
        };
        match call.relation_column_of(field) {
            Some((relation, column)) => {
                if let Some(related) = call.related_query(&relation) {
                    let qualified = format!("{}.{column}", call.related_table(&relation));
                    query = query.filter(crate::column_filter::apply_relation(related, &qualified, &kind, raw));
                }
            }
            None => query = query.filter(crate::column_filter::apply(&call.qualified_path(field), &kind, raw)),
        }
    }
    Ok(query)
}

/// The filtered query of a list input (PHP `RecordReader::filtered()`).
pub fn filtered(call: &Call, input: &Map<String, Value>) -> Result<Builder> {
    let validated = validate_list_input(call, input)?;
    let view = validated.get("view").and_then(Value::as_str);
    let filters = validated.get("filters").and_then(Value::as_object).cloned().unwrap_or_default();
    let query = query(call, validated.get("search").and_then(Value::as_str), &filters, view)?;
    let column_filters = validated.get("column_filters").and_then(Value::as_object).cloned().unwrap_or_default();
    apply_column_filters(call, query, &column_filters, view)
}

fn ordered_query(call: &Call, validated: &Map<String, Value>) -> Result<Builder> {
    let view = validated.get("view").and_then(Value::as_str);
    if view.is_some() {
        call.list(view)?;
    }
    let filters = validated.get("filters").and_then(Value::as_object).cloned().unwrap_or_default();
    let query = query(call, validated.get("search").and_then(Value::as_str), &filters, view)?;
    let column_filters = validated.get("column_filters").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut query = apply_column_filters(call, query, &column_filters, None)?;

    let mut sort = validated.get("sort").and_then(Value::as_str).map(str::to_owned);
    let mut direction = if validated.get("direction").and_then(Value::as_str) == Some("desc") { "desc" } else { "asc" };
    let list = call.list(view)?;
    if sort.is_none()
        && let Some(default) = &list.default_sort
        && call.sort_columns(view)?.contains(default)
    {
        sort = Some(default.clone());
        direction = list.default_direction;
    }
    if let Some(group) = &list.group
        && sort.as_deref() != Some(group.field.as_str())
        && call.resource_sort_columns().contains(&group.field)
    {
        let column = call.model.qualify(&group.field);
        query = if group.direction == "desc" { query.order_by(col(column).desc()) } else { query.order_by(col(column).asc()) };
    }
    Ok(call.resource.order(call, query, sort.as_deref(), direction))
}

/// One page of records, as the model reads them (PHP `RecordReader::page()`).
pub async fn page(call: &Call, input: &Map<String, Value>, prepare: Option<&(dyn Fn(Builder) -> Builder + Sync)>) -> Result<Page> {
    let validated = validate_list_input(call, input)?;
    let mut query = ordered_query(call, &validated)?;
    if let Some(prepare) = prepare {
        query = prepare(query);
    }
    let integer = |value: &Value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse().ok()));
    let per_page = validated.get("per_page").and_then(integer).unwrap_or(DEFAULT_PER_PAGE);
    let page = validated.get("page").and_then(integer).unwrap_or(1);
    let total = query.clone().unordered().count().await? as i64;
    let rows = crate::table::rows(&query.for_page(page as u64, per_page as u64)).await?;
    let mut rows: Vec<Record> = rows.into_iter().map(|row| call.model.read(row)).collect();
    call.resource.load(call, &mut rows).await?;
    Ok(Page { rows, total, page, per_page })
}

/// Load the related rows of $paths into $records under the relation's name.
pub async fn load_relations(call: &Call, records: &mut [Record], paths: &[String]) -> Result<()> {
    let mut relations: Vec<String> = Vec::new();
    for path in paths {
        if let Some((relation, _)) = call.relation_column_of(path)
            && !relations.contains(&relation)
        {
            relations.push(relation);
        }
    }
    for name in relations {
        let Some(relation) = call.model.relation_named(&name).cloned() else { continue };
        let tenant = relation.tenant_scoped.then(|| call.tenant_id());
        match relation.kind {
            super::RelationKind::BelongsTo => {
                let ids: Vec<i64> = records.iter().filter_map(|record| record.get(&relation.foreign_key).and_then(|id| crate::format::numeric(id))).map(|id| id as i64).collect();
                let related = super::rows_by_id(&relation.table, &ids, tenant).await?;
                for record in records.iter_mut() {
                    let id = record.get(&relation.foreign_key).and_then(|id| crate::format::numeric(id)).map(|id| id as i64);
                    let found = related.iter().find(|row| row.get("id").and_then(Value::as_i64) == id).cloned();
                    record.insert(name.clone(), found.map_or(Value::Null, Value::Object));
                }
            }
            super::RelationKind::HasOne => {
                let ids: Vec<i64> = records.iter().filter_map(|record| record.get("id").and_then(Value::as_i64)).collect();
                if ids.is_empty() {
                    continue;
                }
                let mut query = db::table(relation.table.clone()).filter(col(relation.foreign_key.clone()).is_in(ids));
                if let Some(tenant) = tenant {
                    query = query.filter(col("tenant_id").eq(tenant));
                }
                let related = crate::table::rows(&query).await?;
                for record in records.iter_mut() {
                    let id = record.get("id").and_then(Value::as_i64);
                    let found = related.iter().find(|row| row.get(&relation.foreign_key).and_then(|key| crate::format::numeric(key)).map(|key| key as i64) == id).cloned();
                    record.insert(name.clone(), found.map_or(Value::Null, Value::Object));
                }
            }
            super::RelationKind::HasMany => {}
        }
    }
    Ok(())
}

/// The version of a record: its `updated_at` as ATOM (PHP `RecordReader::version()`).
pub fn version(call: &Call, record: &Record) -> Option<String> {
    if !call.model.timestamps {
        return None;
    }
    record.get("updated_at").and_then(Value::as_str).and_then(crate::table::atom)
}

/// The values of a record in the read shape (PHP `Resource::values()` + `RecordReader::values()`).
pub fn values(call: &Call, record: &Record, paths: &[String]) -> Record {
    let resource = &call.resource;
    let mut values = Record::new();
    values.insert("id".into(), record.get("id").cloned().unwrap_or(Value::Null));
    if call.model.custom_attributes {
        let attributes = match record.get("custom_attributes") {
            Some(Value::Object(map)) => Value::Object(map.clone()),
            Some(Value::Array(items)) => Value::Array(items.clone()),
            _ => json!([]),
        };
        values.insert("custom_attributes".into(), attributes);
    }
    for field in call.fields() {
        if field.kind == "object" {
            let mut object = Map::new();
            for child in &field.children {
                let value = if child.write_only { Value::Null } else { child.read_value(resource.current_value(call, record, &format!("{}.{}", field.name, child.name))) };
                object.insert(child.name.clone(), value);
            }
            data_set(&mut values, &field.name, Value::Object(object));
            continue;
        }
        let value = if field.write_only { Value::Null } else { field.read_value(resource.current_value(call, record, &field.name)) };
        data_set(&mut values, &field.name, value);
    }
    for hidden in resource.hidden_values() {
        values.shift_remove(*hidden);
    }
    for path in paths {
        if data_get(&Value::Object(values.clone()), path).is_none() {
            data_set(&mut values, path, related_value(call, record, path));
        }
    }
    if let Some(version) = version(call, record) {
        values.insert(VERSION.into(), json!(version));
    }
    values
}

fn related_value(call: &Call, record: &Record, path: &str) -> Value {
    if !call.may_read_relation(path) {
        return Value::Null;
    }
    let Some((relation, column)) = path.split_once('.') else {
        return Value::Null;
    };
    let Some(Value::Object(related)) = record.get(relation) else {
        return Value::Null;
    };
    let field = call.relation_field(path);
    let mut value = related.get(column).cloned().unwrap_or(Value::Null);
    if let Some(owner) = call.model.relation_named(relation).and_then(|relation| super::owner_of_class(&relation.class)) {
        value = super::model::cast_value_for(&owner.model(), column, value);
    }
    field.map_or(value.clone(), |field| field.read_value(value))
}

/// The columns a list answers: the listed ones, or the requested ones it declares.
fn answered_columns(call: &Call, input: &Map<String, Value>, requested: Option<&[String]>) -> Result<Option<Vec<String>>> {
    let view = input.get("view").and_then(Value::as_str);
    let listed = list_columns(call, view)?;
    Ok(match (listed, requested) {
        (None, None) => None,
        (None, Some(requested)) => Some(requested.iter().filter(|column| call.declares(column)).cloned().collect()),
        (Some(listed), None) => Some(listed),
        (Some(listed), Some(requested)) => Some(requested.iter().filter(|column| listed.contains(column)).cloned().collect()),
    })
}

/// The columns of a list on a machine channel (PHP `ResourceList::$columns`); `None` on the screen.
pub fn list_columns(call: &Call, view: Option<&str>) -> Result<Option<Vec<String>>> {
    if call.context.list.is_some() || call.context.channel == SCREEN {
        return Ok(None);
    }
    let Some(config) = call.list_config(view)? else { return Ok(None) };
    let Some(columns) = config.get("columns").and_then(Value::as_array) else { return Ok(None) };
    let mut listed = Vec::new();
    for column in columns {
        if let Some(field) = column.get("field").and_then(Value::as_str)
            && field != "id"
            && call.declares(field)
            && !listed.iter().any(|known: &String| known == field)
        {
            listed.push(field.to_owned());
        }
    }
    Ok(Some(listed))
}

fn only_columns(values: &Record, columns: &[String]) -> Record {
    let mut row = Record::new();
    row.insert("id".into(), values.get("id").cloned().unwrap_or(Value::Null));
    let source = Value::Object(values.clone());
    for column in columns {
        if let Some(value) = data_get(&source, column) {
            data_set(&mut row, column, value.clone());
        }
    }
    row
}

/// One page in the read shape (PHP `ResourceGateway::rows()`): $columns narrow it, $list_paths name the columns a
/// screen list shows.
pub async fn rows(call: &Call, input: &Map<String, Value>, requested: Option<&[String]>, list_paths: &[String]) -> Result<Page> {
    authorize(call, Operation::List).await?;
    let mut page = page(call, input, None).await?;
    let columns = answered_columns(call, input, requested)?;
    let paths = call.relation_paths(columns.as_deref().unwrap_or(list_paths));
    load_relations(call, &mut page.rows, &paths).await?;
    page.rows = page
        .rows
        .iter()
        .map(|record| {
            let values = values(call, record, &paths);
            match &columns {
                Some(columns) => only_columns(&values, columns),
                None => values,
            }
        })
        .collect();
    Ok(page)
}

/// The record $identifier names (PHP `RecordReader::find()`).
pub async fn find(call: &Call, identifier: &Map<String, Value>) -> Result<Record> {
    let fields = call.definition.identifier_fields().unwrap_or_else(|| vec![Field::integer("id").required()]);
    let mut rules = IndexMap::new();
    for field in &fields {
        rules.extend(field.validation_rules(true, ""));
    }
    let locale = call.context.ctx.locale.clone();
    let valid = run_validator(identifier, &rules, &Map::new(), &Map::new(), &locale).ok();
    let record = match valid {
        Some(valid) => call.resource.find_record(call, &valid).await?,
        None => None,
    };
    let mut loaded = vec![record.ok_or(ResourceError::NotFound)?];
    call.resource.load(call, &mut loaded).await?;
    Ok(loaded.remove(0))
}

pub fn id_identifier(id: &str) -> Map<String, Value> {
    let mut identifier = Map::new();
    identifier.insert("id".into(), id.parse::<i64>().map_or_else(|_| json!(id), |id| json!(id)));
    identifier
}

/// A record in the read shape of its form (PHP `RecordReader::shape()`).
pub async fn shape(call: &Call, record: &Record) -> Result<Record> {
    let layout = call.layout(&Value::Null);
    let paths = call.relation_paths(&layout.shown);
    let mut loaded = vec![record.clone()];
    load_relations(call, &mut loaded, &paths).await?;
    let values = values(call, &loaded[0], &paths);
    let mut shape = Record::new();
    shape.insert("id".into(), values.get("id").cloned().unwrap_or_else(|| record.get("id").cloned().unwrap_or(Value::Null)));
    let source = Value::Object(values.clone());
    for path in layout.shown.iter().chain(layout.scopes.iter()) {
        if let Some(value) = data_get(&source, path) {
            data_set(&mut shape, path, value.clone());
        }
    }
    if let Some(version) = values.get(VERSION) {
        shape.insert(VERSION.into(), version.clone());
    }
    Ok(shape)
}

/// PHP `ResourceGateway::read()`.
pub async fn read(call: &Call, identifier: &Map<String, Value>) -> Result<Record> {
    authorize(call, Operation::Get).await?;
    let record = find(call, identifier).await?;
    shape(call, &record).await
}

/// PHP `ResourceGateway::get()`.
pub async fn get(call: &Call, identifier: &Map<String, Value>) -> Result<Record> {
    authorize(call, Operation::Get).await?;
    find(call, identifier).await
}

/// PHP `FieldRules::for()`: the rules a form field adds.
pub fn field_rules(field: &Value, columns: &[Column], stored: &Value) -> Vec<String> {
    let required = crate::link::truthy(field.get("required"));
    if crate::link::truthy(field.get("readOnly")) {
        return if required { vec!["required".into()] } else { Vec::new() };
    }
    let mut rules = vec![if required { "required" } else { "nullable" }.to_owned()];
    let kind = field.get("type").and_then(Value::as_str).unwrap_or("text");
    match kind {
        "email" => rules.push("email".into()),
        "number" | "currency" => rules.push("numeric".into()),
        "date" | "datetime" => rules.push("date".into()),
        "checkbox" => rules.push("boolean".into()),
        "select" => {
            if let Some(options) = layout::option_rows(field)
                && field.get("allowOther") != Some(&Value::Bool(true))
            {
                let mut values: Vec<String> = Vec::new();
                for (_, option) in layout::option_entries(&options) {
                    let value = if option.is_object() { option.get("value").map(crate::routes::scalar).unwrap_or_default() } else { crate::routes::scalar(&option) };
                    if !values.contains(&value) {
                        values.push(value);
                    }
                }
                if !matches!(stored, Value::Null | Value::Array(_) | Value::Object(_)) && stored != &json!("") {
                    let value = crate::routes::scalar(stored);
                    if !values.contains(&value) {
                        values.push(value);
                    }
                }
                rules.push(format!("in:{}", values.join(",")));
            }
        }
        "text" | "textarea" => {
            let column = layout::field_name(field).filter(|name| !name.contains('.'));
            if let Some(column) = column.and_then(|name| columns.iter().find(|candidate| candidate.name == name))
                && matches!(&*column.type_name, "varchar" | "char" | "character varying" | "character")
            {
                let length = column.column_type.split_once('(').and_then(|(_, rest)| rest.split(')').next()).and_then(|length| length.parse::<i64>().ok());
                match length {
                    None => rules.push("string".into()),
                    Some(length) => {
                        rules.push("string".into());
                        let declared = field.get("max").and_then(|max| crate::format::numeric(max));
                        if !declared.is_some_and(|max| max as i64 <= length) {
                            rules.push(format!("max:{length}"));
                        }
                    }
                }
            }
        }
        _ => {}
    }
    match field.get("format").and_then(Value::as_str) {
        Some("email") => rules.push("email".into()),
        Some("url") => rules.push("url".into()),
        Some("uuid") => rules.push("uuid".into()),
        Some("integer") => rules.push("integer".into()),
        Some("time") => rules.push("date_format:H:i,H:i:s".into()),
        _ => {}
    }
    for limit in ["min", "max"] {
        if let Some(value) = field.get(limit).filter(|value| crate::format::numeric(value).is_some()) {
            rules.push(format!("{limit}:{}", crate::routes::scalar(value)));
        }
    }
    if let Some(pattern) = field.get("pattern").and_then(Value::as_str).filter(|pattern| !pattern.is_empty()) {
        rules.push(format!("regex:/{}/u", pattern.replace('/', "\\/")));
    }
    rules
}

/// The rules of a write (PHP `RecordWriter::rules()`).
fn rules(call: &Call, layout: &ResourceLayout, record: Option<&Record>) -> IndexMap<String, Vec<String>> {
    let creating = record.is_none();
    let mut rules: IndexMap<String, Vec<String>> = IndexMap::new();
    for field in call.input_fields(layout, record.is_some(), true) {
        if field.read_only || (!creating && field.create_only) {
            continue;
        }
        for (name, field_rules) in field.validation_rules(creating, "") {
            rules.entry(name).or_insert(field_rules);
        }
        if let Some(target) = &field.reference
            && let Some(entry) = rules.get_mut(&field.name)
        {
            entry.push(format!("noerd_reference:{target}"));
        }
        if let Some(options) = &field.options_name
            && let Some(entry) = rules.get_mut(&field.name)
        {
            entry.push(format!("noerd_options:{options}"));
        }
    }
    for (name, layout_field) in &layout.fields {
        if !rules.contains_key(name) || name.starts_with("custom_attributes.") {
            continue;
        }
        let stored = record.map_or(Value::Null, |record| call.resource.current_value(call, record, name));
        for rule in field_rules(layout_field, &call.columns, &stored) {
            if rule != "required" && rule != "nullable" {
                rules.get_mut(name).expect("rule").push(rule);
            }
        }
    }
    for name in &layout.required {
        if !layout.is_readonly(name)
            && let Some(entry) = rules.get_mut(name)
        {
            for rule in entry.iter_mut() {
                if rule == "nullable" {
                    *rule = "required".into();
                }
            }
        }
    }
    rules
}

fn form_of(call: &Call, state: &Value) -> Result<ResourceLayout> {
    let layout = call.layout(state);
    if !layout.exists {
        return Err(ResourceError::Refused(call.context.ctx.t_with("The :record has no form to write it with.", &[("record", call.definition.label.clone())])));
    }
    Ok(layout)
}

fn with_defaults(mut data: Map<String, Value>, layout: &ResourceLayout, rules: &IndexMap<String, Vec<String>>, resource_defaults: Map<String, Value>) -> Map<String, Value> {
    for (name, value) in resource_defaults {
        if rules.contains_key(&name) && data_get(&Value::Object(data.clone()), &name).is_none() && !has_path(&data, &name) {
            data_set(&mut data, &name, value);
        }
    }
    for (name, value) in &layout.defaults {
        if rules.contains_key(name) && data_get(&Value::Object(data.clone()), name).is_none_or(Value::is_null) {
            data_set(&mut data, name, value.clone());
        }
    }
    data
}

fn has_path(data: &Map<String, Value>, path: &str) -> bool {
    let mut current = match path.split_once('.') {
        None => return data.contains_key(path),
        Some(_) => Value::Object(data.clone()),
    };
    for segment in path.split('.') {
        match current.get(segment) {
            Some(next) => current = next.clone(),
            None => return false,
        }
    }
    true
}

fn forget(data: &mut Map<String, Value>, path: &str) {
    match path.split_once('.') {
        None => {
            data.remove(path);
        }
        Some((head, rest)) => {
            if let Some(Value::Object(child)) = data.get_mut(head) {
                forget(child, rest);
            }
        }
    }
}

/// PHP `SameValue::of()`.
pub fn same_value(sent: &Value, held: &Value) -> bool {
    if let (Value::String(sent_text), Value::String(held_text)) = (sent, held)
        && let (Some(a), Some(b)) = (crate::table::atom(sent_text), crate::table::atom(held_text))
        && held_text.len() >= 19
    {
        return a == b;
    }
    if sent.is_array() || sent.is_object() || held.is_array() || held.is_object() {
        return sent == held;
    }
    let comparable = |value: &Value| match value {
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "1" } else { "0" }.to_owned(),
        other => crate::routes::scalar(other),
    };
    comparable(sent) == comparable(held)
}

fn guard_readonly(call: &Call, layout: &ResourceLayout, mut data: Map<String, Value>, record: Option<&Record>) -> Result<Map<String, Value>> {
    let mut errors: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut readonly = layout.readonly.clone();
    for name in layout.fields.keys() {
        if call.relation_column_of(name).is_some() && !readonly.contains(name) {
            readonly.push(name.clone());
        }
    }
    let type_readonly: Vec<&str> = call.declared_fields().iter().filter(|field| field.read_only).map(|field| field.name.as_str()).collect();
    for name in readonly {
        if !has_path(&data, &name) {
            continue;
        }
        if type_readonly.contains(&name.as_str()) {
            forget(&mut data, &name);
            continue;
        }
        let sent = data_get(&Value::Object(data.clone()), &name).cloned().unwrap_or(Value::Null);
        let held = match record {
            Some(record) => call.resource.current_value(call, record, &name),
            None => layout.defaults.get(&name).cloned().unwrap_or(Value::Null),
        };
        if same_value(&sent, &held) {
            if record.is_some() || sent.is_null() {
                forget(&mut data, &name);
            }
            continue;
        }
        let attribute = layout.labels.get(&name).map(crate::routes::scalar).unwrap_or_else(|| name.rsplit('.').next().unwrap_or(&name).replace('_', " "));
        errors.insert(name.clone(), vec![call.context.ctx.t_with("The :attribute field cannot be changed.", &[("attribute", attribute)])]);
    }
    if !errors.is_empty() {
        return Err(ResourceError::Validation(errors));
    }
    Ok(data)
}

fn conflict(call: &Call) -> ResourceError {
    ResourceError::Conflict(call.t("The record was changed in the meantime. Load it again and repeat your change."))
}

fn assert_current_version(call: &Call, record: &Record, sent: &Value) -> Result<()> {
    let (false, Some(current)) = (sent.is_null(), version(call, record)) else {
        return Ok(());
    };
    let unchanged = sent.as_str().and_then(crate::table::atom).is_some_and(|sent| sent == current);
    if unchanged { Ok(()) } else { Err(conflict(call)) }
}

/// Checks the rules with closures in PHP: a reference names a record, a picklist offers the value.
async fn check_closures(call: &Call, rules: &IndexMap<String, Vec<String>>, validated: &Map<String, Value>) -> Result<()> {
    let mut errors: IndexMap<String, Vec<String>> = IndexMap::new();
    for (name, field_rules) in rules {
        let Some(value) = validated.get(name).filter(|value| !value.is_null()) else { continue };
        for rule in field_rules {
            if let Some(target) = rule.strip_prefix("noerd_reference:")
                && let Some(resource) = super::get(target)
            {
                let other = Call::new(resource, call.context.clone()).await?;
                let id = crate::format::numeric(value).unwrap_or_default() as i64;
                if other.resource.find_record(&other, &id_identifier(&id.to_string())).await?.is_none() {
                    errors.entry(name.clone()).or_default().push(crate::validation::line(&call.context.ctx.locale, "exists", name));
                }
            }
            if rule.starts_with("noerd_options:")
                && let Some(field) = call.field(name)
            {
                let allowed: Vec<String> = field.options_for(call.ctx()).await?.unwrap_or_default().iter().map(|option| option.get("value").map(crate::routes::scalar).unwrap_or_default()).collect();
                if !allowed.contains(&crate::routes::scalar(value)) {
                    errors.entry(name.clone()).or_default().push(crate::validation::line(&call.context.ctx.locale, "in", name));
                }
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(ResourceError::Validation(errors)) }
}

/// Validate $data against $rules that may hold the closure stand-ins (`noerd_reference:`, `noerd_options:`).
pub async fn validate_checked(call: &Call, data: &Map<String, Value>, rules: &IndexMap<String, Vec<String>>, labels: &Map<String, Value>) -> Result<Map<String, Value>> {
    let validated = validate(call, data, &validator_rules(rules), labels)?;
    check_closures(call, rules, &validated).await?;
    Ok(validated)
}

/// Rules without the closure stand-ins, for the validator.
fn validator_rules(rules: &IndexMap<String, Vec<String>>) -> IndexMap<String, Vec<String>> {
    rules
        .iter()
        .map(|(name, field_rules)| (name.clone(), field_rules.iter().filter(|rule| !rule.starts_with("noerd_")).cloned().collect()))
        .collect()
}

/// Run $work in one transaction; a refusal rolls it back and is answered as it is.
pub async fn in_transaction<T, F>(work: F) -> Result<T>
where
    F: AsyncFnOnce() -> Result<T>,
{
    let refusal: Mutex<Option<ResourceError>> = Mutex::new(None);
    let outcome = db::transaction(async |_| match work().await {
        Ok(value) => Ok(value),
        Err(ResourceError::Other(error)) => Err(error),
        Err(error) => {
            *refusal.lock().expect("refusal") = Some(error);
            Err(crate::error(422, "refused"))
        }
    })
    .await;
    match outcome {
        Ok(value) => Ok(value),
        Err(error) => Err(refusal.lock().expect("refusal").take().unwrap_or(ResourceError::Other(error))),
    }
}

/// Create a record (PHP `RecordWriter::create()`).
pub async fn create(call: &Call, data: &Map<String, Value>) -> Result<Record> {
    authorize(call, Operation::Create).await?;
    let mut data = clean_map(data);
    data.remove(VERSION);
    let layout = form_of(call, &Value::Object(data.clone()))?;
    let rules = rules(call, &layout, None);
    let defaults = call.resource.defaults(call, &data).await?;
    let data = with_defaults(data, &layout, &rules, defaults);
    let data = guard_readonly(call, &layout, data, None)?;
    let validated = validate(call, &data, &validator_rules(&rules), &layout.labels)?;
    check_closures(call, &rules, &validated).await?;
    in_transaction(async || call.resource.perform_create(call, validated.clone()).await).await
}

/// Update a record (PHP `RecordWriter::update()`).
pub async fn update(call: &Call, identifier: &Map<String, Value>, data: &Map<String, Value>) -> Result<Record> {
    authorize(call, Operation::Update).await?;
    let record = find(call, identifier).await?;
    let mut data = clean_map(data);
    for field in call.fields().iter().filter(|field| field.write_only) {
        if data.get(&field.name).is_some_and(Value::is_null) {
            data.remove(&field.name);
        }
    }
    let version = data.remove(VERSION).unwrap_or(Value::Null);
    assert_current_version(call, &record, &version)?;
    let mut state = record.clone();
    for (key, value) in &data {
        state.insert(key.clone(), value.clone());
    }
    let layout = form_of(call, &Value::Object(state))?;
    let rules = rules(call, &layout, Some(&record));
    let data = guard_readonly(call, &layout, data, Some(&record))?;
    let validated = validate(call, &data, &validator_rules(&rules), &layout.labels)?;
    check_closures(call, &rules, &validated).await?;
    in_transaction(async || {
        if !version.is_null() && version_of_locked(call, &record).await?.as_deref() != version.as_str().and_then(crate::table::atom).as_deref() && self::version(call, &record).is_some() {
            return Err(conflict(call));
        }
        call.resource.perform_update(call, record.clone(), validated.clone()).await
    })
    .await
}

async fn version_of_locked(call: &Call, record: &Record) -> Result<Option<String>> {
    let id = record.get("id").cloned().unwrap_or(Value::Null);
    let query = call.resource.new_query(call).filter(col(call.model.qualify("id")).eq(super::scalar_value(&id))).select([format!("{}.*", call.model.table)]).lock_for_update();
    let locked = crate::table::first(&query).await?.ok_or(ResourceError::NotFound)?;
    Ok(version(call, &call.model.read(locked)))
}

/// Delete a record (PHP `RecordWriter::delete()`).
pub async fn delete(call: &Call, identifier: &Map<String, Value>) -> Result<Record> {
    authorize(call, Operation::Delete).await?;
    let record = find(call, identifier).await?;
    if let Some(reason) = call.resource.deletion_blocker(call, &record).await? {
        return Err(ResourceError::Refused(reason));
    }
    in_transaction(async || call.resource.perform_delete(call, &record).await).await?;
    Ok(record)
}

/// What a write may set of $data: no id, no tenant, custom attributes merged (PHP `ModelResource::writable()`).
fn writable(call: &Call, record: Option<&Record>, mut data: Map<String, Value>) -> Map<String, Value> {
    data.remove("id");
    if call.model.tenant_scoped {
        data.remove("tenant_id");
    }
    if let Some(Value::Object(given)) = data.get("custom_attributes").cloned() {
        let mut merged = record.and_then(|record| record.get("custom_attributes")).and_then(Value::as_object).cloned().unwrap_or_default();
        merged.extend(given);
        data.insert("custom_attributes".into(), Value::Object(merged));
    }
    data.retain(|column, _| call.has_column(column));
    data
}

pub fn now() -> String {
    laravel::now().strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// Store $data as values the database takes: booleans and JSON by their columns.
fn storable(call: &Call, data: Map<String, Value>) -> Map<String, Value> {
    data.into_iter()
        .map(|(column, value)| {
            let value = match (call.model.cast_of(&column), value) {
                (Some(super::Cast::DateTime), Value::String(text)) => Value::String(crate::table::atom(&text).map_or(text, |atom| atom[..19].replace('T', " "))),
                (_, value) => value,
            };
            (column, value)
        })
        .collect()
}

/// Insert a row of the call's table and read it back (PHP `ModelResource::performCreate()`).
pub async fn insert(call: &Call, data: Map<String, Value>) -> laravel::Result<Record> {
    let mut data = writable(call, None, data);
    for (column, value) in &call.model.attribute_defaults {
        data.entry(column.clone()).or_insert_with(|| value.clone());
    }
    if call.model.tenant_scoped {
        data.insert("tenant_id".into(), json!(call.tenant_id()));
    }
    if call.model.timestamps {
        let now = now();
        data.insert("created_at".into(), json!(now));
        data.insert("updated_at".into(), json!(now));
    }
    let mut stored = storable(call, data);
    let id = db::table(call.model.table.clone()).insert_get_id(crate::table::values(&stored), "id").await?;
    // Like a created Eloquent model: what was written and the id, never the columns the database filled in.
    stored.insert("id".into(), json!(id));
    Ok(call.model.read(stored))
}

/// Update the row of $record and read it back (PHP `ModelResource::performUpdate()`).
pub async fn update_row(call: &Call, record: &Record, data: Map<String, Value>) -> laravel::Result<Record> {
    let mut data = writable(call, Some(record), data);
    let id = record.get("id").and_then(Value::as_i64).unwrap_or_default();
    let changed: Map<String, Value> = data.iter().filter(|(column, value)| !same_value(value, record.get(*column).unwrap_or(&Value::Null))).map(|(column, value)| (column.clone(), value.clone())).collect();
    if !changed.is_empty() {
        data = changed;
        if call.model.timestamps {
            data.insert("updated_at".into(), json!(now()));
        }
        db::table(call.model.table.clone()).filter(col("id").eq(id)).update(crate::table::values(&storable(call, data))).await?;
    }
    let query = db::table(call.model.table.clone()).filter(col("id").eq(id));
    Ok(call.model.read(crate::table::first(&query).await?.unwrap_or_default()))
}

/// Delete the row of $record (soft deletes stamp `deleted_at`).
pub async fn delete_row(call: &Call, record: &Record) -> laravel::Result<()> {
    let id = record.get("id").and_then(Value::as_i64).unwrap_or_default();
    let query = db::table(call.model.table.clone()).filter(col("id").eq(id));
    if call.model.soft_deletes {
        let mut values = Map::new();
        values.insert("deleted_at".into(), json!(now()));
        query.update(crate::table::values(&values)).await?;
    } else {
        query.delete().await?;
    }
    Ok(())
}

/// The values a field change fills in (PHP `RecordWriter::preview()`).
pub async fn preview(call: &Call, values: Map<String, Value>, changed: &str, record: Option<&Record>) -> Result<Map<String, Value>> {
    if !call.resource.reactions().contains(&changed) {
        return Err(ResourceError::Unknown(format!("Nothing follows from the field [{changed}] of the resource [{}].", call.key())));
    }
    let answer = call.resource.react(call, changed, values.clone(), record).await?;
    let layout = call.layout(&Value::Null);
    let mut filled = Map::new();
    let answer_value = Value::Object(answer);
    let values_value = Value::Object(values);
    for field in call.input_fields(&layout, false, true) {
        if layout.is_readonly(&field.name) {
            continue;
        }
        if let Some(new) = data_get(&answer_value, &field.name)
            && data_get(&values_value, &field.name) != Some(new)
        {
            data_set(&mut filled, &field.name, new.clone());
        }
    }
    Ok(filled)
}

/// The bridge to the validator port: Laravel rule strings, custom messages and attribute names.
pub fn run_validator(
    data: &Map<String, Value>,
    rules: &IndexMap<String, Vec<String>>,
    messages: &Map<String, Value>,
    attributes: &Map<String, Value>,
    locale: &str,
) -> std::result::Result<Map<String, Value>, IndexMap<String, Vec<String>>> {
    use crate::validation::Rule;
    let parsed: Vec<(String, Vec<Rule>)> = rules.iter().map(|(name, rules)| (name.clone(), rules.iter().filter_map(|rule| Rule::parse(rule)).collect())).collect();
    let texts = |map: &Map<String, Value>| map.iter().map(|(key, value)| (key.clone(), crate::routes::scalar(value))).collect::<std::collections::HashMap<_, _>>();
    crate::validation::validate(&Value::Object(data.clone()), &parsed, &texts(messages), &texts(attributes), locale)
}
