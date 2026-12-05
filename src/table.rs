//! A resource over one table, described by its resource YAML
//! (`resources/{key}.yml`, PHP `Resource` + `ResourceGateway`): the fields,
//! what a list searches, sorts and filters by, and the write rules a field
//! declares (`required`, `max`, `enum`, …). What a module adds — scopes,
//! computed values, relation forms, deletion blockers — goes into
//! [`TableHooks`].

use std::sync::{Arc, LazyLock, RwLock};
use std::collections::HashMap;

use laravel::db::{self, AnyRow, Builder, Condition, FromRow, Values, col};
use laravel::numeric::Decimal;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::Timestamp;
use serde_json::{Map, Number, Value, json};

use crate::resource::{ListPage, ListQuery, Resource, Saved};
use crate::screens::{BoxFuture, Cx, as_int, scalar_string};

/// One row with its columns as JSON.
#[derive(Clone, Debug, Default)]
pub struct Row(pub Map<String, Value>);

fn decode_column(row: &AnyRow, index: usize) -> Value {
    macro_rules! attempt {
        ($type:ty, $map:expr) => {
            if let Ok(value) = row.try_get::<Option<$type>>(index) {
                return value.map($map).unwrap_or(Value::Null);
            }
        };
    }

    attempt!(i64, |value: i64| json!(value));
    attempt!(bool, |value: bool| json!(value));
    attempt!(Decimal, |value: Decimal| json!(value.to_string()));
    attempt!(f64, |value: f64| Number::from_f64(value).map_or(Value::Null, Value::Number));
    attempt!(Timestamp, |value: Timestamp| json!(value.strftime("%Y-%m-%d %H:%M:%S").to_string()));
    attempt!(DateTime, |value: DateTime| json!(value.strftime("%Y-%m-%d %H:%M:%S").to_string()));
    attempt!(Date, |value: Date| json!(value.strftime("%Y-%m-%d").to_string()));
    attempt!(Time, |value: Time| json!(value.strftime("%H:%M:%S").to_string()));
    attempt!(Value, |value: Value| value);
    attempt!(String, |value: String| json!(value));
    Value::Null
}

impl FromRow for Row {
    fn from_row(row: &AnyRow) -> laravel::Result<Self> {
        let names: Vec<String> = row.column_names().into_iter().map(str::to_owned).collect();
        Ok(Self(names.into_iter().enumerate().map(|(index, name)| (name, decode_column(row, index))).collect()))
    }
}

/// The rows of $query as JSON maps.
pub async fn rows(query: &Builder) -> laravel::Result<Vec<Map<String, Value>>> {
    Ok(query.get::<Row>().await?.into_iter().map(|row| row.0).collect())
}

/// The first row of $query as a JSON map.
pub async fn first(query: &Builder) -> laravel::Result<Option<Map<String, Value>>> {
    Ok(query.first::<Row>().await?.map(|row| row.0))
}

/// One field of a resource definition.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub name: String,
    pub kind: String,
    pub required: bool,
    pub nullable: bool,
    pub searchable: bool,
    pub sortable: bool,
    pub filterable: bool,
    pub read_only: bool,
    pub create_only: bool,
    pub max: Option<f64>,
    pub min: Option<f64>,
    pub size: Option<usize>,
    pub format: Option<String>,
    pub values: Vec<String>,
    pub children: Vec<Field>,
}

impl Field {
    fn parse(name: &str, config: &Value) -> Self {
        let flag = |key: &str| config.get(key).and_then(Value::as_bool).unwrap_or(false);
        Self {
            name: name.to_owned(),
            kind: config.get("type").and_then(Value::as_str).unwrap_or("string").to_owned(),
            required: flag("required"),
            nullable: flag("nullable"),
            searchable: flag("searchable"),
            sortable: flag("sortable"),
            filterable: flag("filterable"),
            read_only: flag("readOnly"),
            create_only: flag("createOnly"),
            max: config.get("max").and_then(Value::as_f64),
            min: config.get("min").and_then(Value::as_f64),
            size: config.get("size").and_then(Value::as_u64).map(|size| size as usize),
            format: config.get("format").and_then(Value::as_str).map(str::to_owned),
            values: config.get("values").and_then(Value::as_array).into_iter().flatten().map(scalar_string).collect(),
            children: fields_of(config.get("fields")),
        }
    }

    /// Whether the field is a column of the table (not an object or list of
    /// another table, nor a computed value).
    pub fn is_column(&self) -> bool {
        !matches!(self.kind.as_str(), "object" | "list") && !self.read_only
    }
}

fn fields_of(config: Option<&Value>) -> Vec<Field> {
    config.and_then(Value::as_object).into_iter().flatten().map(|(name, field)| Field::parse(name, field)).collect()
}

/// The key of the read shape that carries the record's version (its `updated_at`).
pub const VERSION: &str = "version";

/// `2026-12-05 00:43:32` or `2026-12-05T00:43:32+00:00` as an ATOM timestamp in UTC.
pub fn version_of(text: &str) -> Option<String> {
    let text = text.trim();
    if let Ok(timestamp) = text.parse::<laravel::time::Timestamp>() {
        return Some(timestamp.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string());
    }
    let datetime: laravel::time::civil::DateTime = text.get(0..19)?.replace('T', " ").parse().ok()?;
    Some(datetime.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
}

/// A resource YAML.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub key: String,
    pub label: String,
    pub fields: Vec<Field>,
    pub filters: Vec<Field>,
    pub title: Vec<String>,
    /// `None`: the records are shared between the tenants.
    pub tenant_column: Option<String>,
    pub search: Vec<String>,
    pub sort: Vec<String>,
    pub detail: Option<String>,
    pub list: Option<String>,
}

static DEFINITIONS: LazyLock<RwLock<HashMap<String, Arc<Definition>>>> = LazyLock::new(Default::default);

/// The definition of the resource $key (`crm_account`), read once.
pub fn definition(key: &str) -> Arc<Definition> {
    if let Some(found) = DEFINITIONS.read().expect("resource definitions").get(key) {
        return found.clone();
    }

    let config = crate::app_config::resource(key);
    let fields = fields_of(config.get("fields"));
    let flagged = |flag: fn(&Field) -> bool| -> Vec<String> {
        let mut paths = Vec::new();
        for field in &fields {
            if flag(field) {
                paths.push(field.name.clone());
            }
            if field.kind == "object" {
                paths.extend(field.children.iter().filter(|child| flag(child)).map(|child| format!("{}.{}", field.name, child.name)));
            }
        }
        paths
    };
    let list = |key: &str| config.get(key).and_then(Value::as_array).map(|items| items.iter().map(scalar_string).collect::<Vec<_>>());

    let definition = Arc::new(Definition {
        key: key.to_owned(),
        label: config.get("label").and_then(Value::as_str).unwrap_or(key).to_owned(),
        filters: fields_of(config.get("filters")),
        title: list("title").unwrap_or_else(|| ["name", "title", "label", "number"].map(str::to_owned).to_vec()),
        tenant_column: match config.get("tenantColumn") {
            Some(Value::Null) => None,
            Some(Value::String(column)) => Some(column.clone()),
            _ => Some("tenant_id".to_owned()),
        },
        search: list("search").unwrap_or_else(|| flagged(|field| field.searchable)),
        sort: list("sort").unwrap_or_else(|| flagged(|field| field.sortable)),
        detail: config.pointer("/screens/detail").and_then(Value::as_str).map(str::to_owned),
        list: config.pointer("/screens/list").and_then(Value::as_str).map(str::to_owned),
        fields,
    });

    DEFINITIONS.write().expect("resource definitions").insert(key.to_owned(), definition.clone());
    definition
}

impl Definition {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// The title of $row: its first non-empty title attribute, else `#id`.
    pub fn title(&self, row: &Map<String, Value>) -> String {
        self.title
            .iter()
            .filter_map(|attribute| row.get(attribute))
            .map(scalar_string)
            .find(|text| !text.is_empty())
            .unwrap_or_else(|| format!("#{}", row.get("id").map(scalar_string).unwrap_or_default()))
    }
}

/// $value bound as the column type of $kind (PostgreSQL wants typed parameters).
pub fn bind(value: &Value, kind: &str) -> db::Value<'static> {
    let text = match value {
        Value::Null => None,
        Value::String(text) if text.trim().is_empty() && kind != "string" => None,
        other => Some(scalar_string(other)),
    };

    match kind {
        "integer" | "reference" | "foreignId" | "id" => db::Value::BigInteger(text.and_then(|text| text.trim().parse::<f64>().ok()).map(|number| number as i64)),
        "number" | "decimal" | "currency" | "float" => db::Value::Double(text.and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok())),
        "boolean" | "bool" => db::Value::Boolean(if value.is_null() { None } else { Some(crate::list::truthy(value)) }),
        "date" => db::Value::Date(text.and_then(|text| text.get(0..10).and_then(|date| date.parse::<Date>().ok()))),
        "datetime" | "timestamp" => db::Value::DateTime(text.and_then(|text| parse_date_time(&text))),
        "time" => db::Value::Time(text.and_then(|text| text.parse::<Time>().ok().or_else(|| format!("{text}:00").parse().ok()))),
        "map" | "mixed" | "json" | "array" => {
            if value.is_null() {
                db::Value::Json(None)
            } else {
                <db::Value<'static> as From<Value>>::from(value.clone())
            }
        }
        _ => match value {
            Value::Null => db::Value::Text(None),
            Value::Object(_) | Value::Array(_) => <db::Value<'static> as From<Value>>::from(value.clone()),
            other => db::Value::Text(Some(scalar_string(other).into())),
        },
    }
}

fn parse_date_time(text: &str) -> Option<DateTime> {
    let text = text.trim().replace('T', " ");
    let text = text.trim_end_matches('Z');
    let base = text.get(0..19).unwrap_or(text);
    let base = if base.len() == 16 { format!("{base}:00") } else { base.to_owned() };
    base.replace(' ', "T").parse::<DateTime>().ok().or_else(|| text.get(0..10)?.parse::<Date>().ok().map(|date| date.to_datetime(Time::midnight())))
}

/// The JSON kind of a value without a declared field.
fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_i64() || number.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::Object(_) | Value::Array(_) => "map",
        _ => "string",
    }
}

/// A column filter of a list (`=value`, `!=value`, `>0`, `<=10`, `=` for
/// empty, `!=` for not empty, else contains) as a condition (PHP
/// `ColumnFilterParser`).
pub fn column_filter(column: &str, filter: &str, kind: &str) -> Option<Condition> {
    let filter = filter.trim();
    if filter.is_empty() {
        return None;
    }

    let empty = || col(column).is_null() | col(column).eq("");
    let typed = |text: &str| bind(&json!(text.trim()), kind);

    Some(match filter {
        "=" | "empty" => if matches!(kind, "string" | "enum") { empty() } else { col(column).is_null() },
        "!=" | "!empty" | "notempty" => if matches!(kind, "string" | "enum") { !empty() } else { col(column).is_not_null() },
        _ => {
            for (operator, build) in [
                (">=", (|column: &str, value| col(column).ge(value)) as fn(&str, db::Value<'static>) -> Condition),
                ("<=", |column, value| col(column).le(value)),
                ("!=", |column, value| col(column).ne(value)),
                (">", |column, value| col(column).gt(value)),
                ("<", |column, value| col(column).lt(value)),
                ("=", |column, value| col(column).eq(value)),
            ] {
                if let Some(rest) = filter.strip_prefix(operator) {
                    return Some(build(column, if matches!(kind, "string" | "enum" | "text") { db::Value::Text(Some(rest.trim().to_owned().into())) } else { typed(rest) }));
                }
            }
            match kind {
                "boolean" | "bool" => col(column).eq(crate::list::truthy(&json!(filter))),
                "integer" | "number" | "reference" => col(column).eq(typed(filter)),
                _ => col(column).contains(filter),
            }
        }
    })
}

/// Validation messages per `detailData.` field.
#[derive(Default)]
pub struct Errors(pub Map<String, Value>);

impl Errors {
    pub fn add(&mut self, field: &str, message: impl Into<String>) {
        let key = if field.starts_with("detailData.") { field.to_owned() } else { format!("detailData.{field}") };
        let entry = self.0.entry(key).or_insert_with(|| json!([]));
        if let Value::Array(messages) = entry {
            messages.push(json!(message.into()));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn attribute(name: &str) -> String {
    name.rsplit('.').next().unwrap_or(name).replace('_', " ")
}

/// Check $value against the rules of $field (the YAML `required`, `max`, …).
pub fn validate_field(cx: &Cx, field: &Field, value: &Value, creating: bool, path: &str, errors: &mut Errors) {
    let t = |key: &str| crate::i18n::translate(cx, key);
    let name = attribute(&field.name);
    let empty = value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty());

    if empty {
        if field.required && (creating || !field.create_only) {
            errors.add(path, t("The :attribute field is required.").replace(":attribute", &name));
        }
        return;
    }

    let text = scalar_string(value);
    match field.kind.as_str() {
        "string" | "text" => {
            if !value.is_string() && !value.is_number() {
                errors.add(path, t("The :attribute field must be a string.").replace(":attribute", &name));
                return;
            }
            let length = text.chars().count();
            if let Some(max) = field.max
                && length as f64 > max
            {
                errors.add(path, t("The :attribute field must not be greater than :max characters.").replace(":attribute", &name).replace(":max", &format!("{max}")));
            }
            if let Some(min) = field.min
                && (length as f64) < min
            {
                errors.add(path, t("The :attribute field must be at least :min characters.").replace(":attribute", &name).replace(":min", &format!("{min}")));
            }
            if let Some(size) = field.size
                && length != size
            {
                errors.add(path, t("The :attribute field must be :size characters.").replace(":attribute", &name).replace(":size", &size.to_string()));
            }
            if field.format.as_deref() == Some("email") && !is_email(&text) {
                errors.add(path, t("The :attribute field must be a valid email address.").replace(":attribute", &name));
            }
        }
        "integer" | "reference" => {
            if text.trim().parse::<i64>().is_err() {
                errors.add(path, t("The :attribute field must be an integer.").replace(":attribute", &name));
            }
        }
        "number" | "decimal" => match text.trim().replace(',', ".").parse::<f64>() {
            Ok(number) => {
                if let Some(max) = field.max
                    && number > max
                {
                    errors.add(path, t("The :attribute field must not be greater than :max.").replace(":attribute", &name).replace(":max", &format!("{max}")));
                }
                if let Some(min) = field.min
                    && number < min
                {
                    errors.add(path, t("The :attribute field must be at least :min.").replace(":attribute", &name).replace(":min", &format!("{min}")));
                }
            }
            Err(_) => errors.add(path, t("The :attribute field must be a number.").replace(":attribute", &name)),
        },
        "enum" => {
            if !field.values.is_empty() && !field.values.contains(&text) {
                errors.add(path, t("The selected :attribute is invalid.").replace(":attribute", &name));
            }
        }
        "date" => {
            if text.get(0..10).and_then(|date| date.parse::<Date>().ok()).is_none() {
                errors.add(path, t("The :attribute field must be a valid date.").replace(":attribute", &name));
            }
        }
        "datetime" => {
            if parse_date_time(&text).is_none() {
                errors.add(path, t("The :attribute field must be a valid date.").replace(":attribute", &name));
            }
        }
        _ => {}
    }
}

fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.trim().split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !text.contains(char::is_whitespace)
}

/// What a module adds to a table resource.
pub trait TableHooks: Send + Sync + 'static {
    /// Narrow every read (list and find): a type column, the parent record.
    fn scope(&self, query: Builder, tenant_id: Option<i64>) -> Builder {
        let _ = tenant_id;
        query
    }

    /// Narrow a list by its relations (`accountId`) and header filters.
    fn list_scope<'a>(&'a self, query: Builder, list: &'a ListQuery) -> BoxFuture<'a, laravel::Result<Option<Builder>>> {
        let _ = list;
        Box::pin(async move { Ok(Some(query)) })
    }

    /// The order of a list sorted by $field (a computed column), if the hooks own it.
    fn order(&self, query: Builder, field: &str, asc: bool) -> Result<Builder, Builder> {
        let _ = (field, asc);
        Err(query)
    }

    /// Search across related tables: a condition OR-ed with the column search.
    fn search(&self, term: &str, tenant_id: Option<i64>) -> Option<Condition> {
        let _ = (term, tenant_id);
        None
    }

    /// Add computed columns to the rows of a list.
    fn rows<'a>(&'a self, rows: &'a mut Vec<Map<String, Value>>, tenant_id: Option<i64>) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (rows, tenant_id);
        Box::pin(async { Ok(()) })
    }

    /// Add computed columns that depend on the list's own state (its relations).
    fn list_rows<'a>(&'a self, rows: &'a mut Vec<Map<String, Value>>, list: &'a ListQuery) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (rows, list);
        Box::pin(async { Ok(()) })
    }

    /// Add to the `detailData` of one record.
    fn values<'a>(&'a self, values: &'a mut Map<String, Value>, row: &'a Map<String, Value>, tenant_id: Option<i64>) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (values, row, tenant_id);
        Box::pin(async { Ok(()) })
    }

    /// The `detailData` defaults of a new record.
    fn blank(&self, cx: &Cx, data: &mut Map<String, Value>) {
        let _ = (cx, data);
    }

    /// Rules beyond the YAML: uniqueness, cross-field checks.
    fn validate<'a>(&'a self, cx: &'a Cx, id: Option<i64>, data: &'a Map<String, Value>, errors: &'a mut Errors) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, id, data, errors);
        Box::pin(async { Ok(()) })
    }

    /// Change the columns about to be written (derived columns, defaults).
    fn saving<'a>(&'a self, cx: &'a Cx, id: Option<i64>, data: &'a Map<String, Value>, columns: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, id, data, columns);
        Box::pin(async { Ok(()) })
    }

    /// After the record $id was written: relation forms, side effects.
    fn saved<'a>(&'a self, cx: &'a mut Cx, id: i64, created: bool, data: &'a Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, id, created, data);
        Box::pin(async { Ok(()) })
    }

    /// Why the record may not be deleted.
    fn deletion_blocker<'a>(&'a self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        let _ = (tenant_id, id);
        Box::pin(async { Ok(None) })
    }

    /// Before the record is deleted: dependent records.
    fn deleting<'a>(&'a self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (tenant_id, id);
        Box::pin(async { Ok(()) })
    }
}

pub struct NoTableHooks;

impl TableHooks for NoTableHooks {}

/// A resource over the table $table described by the resource YAML $key.
pub struct TableResource<H: TableHooks = NoTableHooks> {
    pub key: &'static str,
    pub table: &'static str,
    /// The records carry `deleted_at` and are soft deleted.
    pub soft_deletes: bool,
    /// The table has `created_at` / `updated_at`.
    pub timestamps: bool,
    pub hooks: Arc<H>,
}

impl TableResource<NoTableHooks> {
    pub fn new(key: &'static str, table: &'static str) -> Self {
        Self { key, table, soft_deletes: false, timestamps: true, hooks: Arc::new(NoTableHooks) }
    }
}

impl<H: TableHooks> TableResource<H> {
    pub fn with<N: TableHooks>(self, hooks: N) -> TableResource<N> {
        TableResource { key: self.key, table: self.table, soft_deletes: self.soft_deletes, timestamps: self.timestamps, hooks: Arc::new(hooks) }
    }

    pub fn soft_deletes(mut self) -> Self {
        self.soft_deletes = true;
        self
    }

    pub fn without_timestamps(mut self) -> Self {
        self.timestamps = false;
        self
    }

    pub fn definition(&self) -> Arc<Definition> {
        definition(self.key)
    }

    /// The records of the tenant, scoped by the hooks.
    pub fn query(&self, tenant_id: Option<i64>) -> Builder {
        let mut query = db::table(self.table);
        if let (Some(column), Some(tenant_id)) = (self.definition().tenant_column.clone(), tenant_id) {
            query = query.filter(col(format!("{}.{column}", self.table)).eq(tenant_id));
        }
        if self.soft_deletes {
            query = query.filter(col(format!("{}.deleted_at", self.table)).is_null());
        }
        self.hooks.scope(query, tenant_id)
    }

    /// The record $id of the tenant as its raw columns.
    pub async fn row(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<Map<String, Value>>> {
        first(&self.query(tenant_id).filter(col(format!("{}.id", self.table)).eq(id))).await
    }

    /// The title of the record $id (`relationTitles`, relation fields).
    pub async fn title(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<String>> {
        Ok(self.row(tenant_id, id).await?.map(|row| self.definition().title(&row)))
    }

    /// The resource values of a row: `id`, the declared fields, and the
    /// columns no field declares stay out.
    fn values_of(&self, row: &Map<String, Value>) -> Map<String, Value> {
        let definition = self.definition();
        let mut values = Map::new();
        values.insert("id".to_owned(), row.get("id").cloned().unwrap_or(Value::Null));
        if self.timestamps
            && let Some(version) = row.get("updated_at").and_then(Value::as_str).and_then(version_of)
        {
            values.insert(VERSION.to_owned(), json!(version));
        }
        for field in &definition.fields {
            if field.kind == "object" {
                values.insert(field.name.clone(), Value::Object(field.children.iter().map(|child| (child.name.clone(), Value::Null)).collect()));
                continue;
            }
            // The read shape carries the record's own columns, never what only a create takes.
            if field.create_only || !row.contains_key(&field.name) {
                continue;
            }
            let value = row.get(&field.name).cloned().unwrap_or(Value::Null);
            let value = match (field.kind.as_str(), value) {
                ("map" | "mixed" | "list", Value::String(text)) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
                ("boolean", Value::Number(number)) => json!(number.as_i64() == Some(1)),
                ("date", Value::String(text)) => json!(text.get(0..10).unwrap_or(&text)),
                (_, value) => value,
            };
            values.insert(field.name.clone(), value);
        }
        values
    }

    fn sort_columns(&self) -> Vec<String> {
        self.definition().sort.clone()
    }
}

/// `'static` names of the columns a list may sort and filter by.
fn leak(names: Vec<String>) -> Vec<&'static str> {
    static LEAKED: LazyLock<RwLock<HashMap<String, &'static str>>> = LazyLock::new(Default::default);
    names
        .into_iter()
        .map(|name| {
            if let Some(found) = LEAKED.read().expect("leaked names").get(&name) {
                return *found;
            }
            let leaked: &'static str = Box::leak(name.clone().into_boxed_str());
            LEAKED.write().expect("leaked names").insert(name, leaked);
            leaked
        })
        .collect()
}

impl<H: TableHooks> Resource for TableResource<H> {
    fn column_type(&self, field: &str) -> Option<&'static str> {
        if matches!(field, "created_at" | "updated_at" | "deleted_at") {
            return Some("datetime");
        }
        let definition = self.definition();
        let field = definition.field(field)?;
        // A computed value (`campaign_participations_count`) shows as plain text.
        if !field.is_column() && !field.filterable {
            return None;
        }
        match field.kind.as_str() {
            "integer" | "number" | "decimal" | "float" => Some("number"),
            "boolean" => Some("bool"),
            "date" => Some("date"),
            "datetime" | "timestamp" => Some("datetime"),
            "time" => Some("time"),
            _ => None,
        }
    }

    fn columns(&self) -> Vec<&'static str> {
        let definition = self.definition();
        let mut names: Vec<String> = definition.sort.clone();
        for field in &definition.fields {
            // A computed value (`roles_label`) is no column a list could filter by; the timestamps are.
            let stored = field.is_column() || matches!(field.name.as_str(), "created_at" | "updated_at" | "deleted_at");
            if (field.filterable || field.searchable || field.sortable || stored) && !names.contains(&field.name) && field.kind != "object" {
                names.push(field.name.clone());
            }
        }
        leak(names)
    }

    fn filter_columns(&self) -> Vec<&'static str> {
        let definition = self.definition();
        let names: Vec<String> = definition
            .fields
            .iter()
            .filter(|field| field.is_column() || (field.filterable && field.kind != "object") || matches!(field.name.as_str(), "created_at" | "updated_at" | "deleted_at"))
            .map(|field| field.name.clone())
            .collect();
        leak(names)
    }

    async fn list(&self, list: ListQuery) -> laravel::Result<ListPage> {
        let definition = self.definition();
        let mut query = self.query(list.tenant_id);

        let term = list.search.trim();
        if !term.is_empty() {
            let mut any: Vec<Condition> = definition.search.iter().filter(|column| !column.contains('.')).map(|column| col(format!("{}.{column}", self.table)).contains(term)).collect();
            any.extend(self.hooks.search(term, list.tenant_id));
            if !any.is_empty() {
                query = query.filter(db::any(any));
            }
        }

        for (column, filter) in &list.column_filters {
            let Some(field) = definition.field(column) else { continue };
            if field.read_only && !field.sortable {
                continue;
            }
            if let Some(condition) = column_filter(&format!("{}.{column}", self.table), &scalar_string(filter), &field.kind) {
                query = query.filter(condition);
            }
        }

        for (column, value) in &list.filters {
            if let Some(field) = definition.fields.iter().find(|field| field.name == *column && field.filterable) {
                query = query.filter(col(format!("{}.{column}", self.table)).eq(bind(value, &field.kind)));
            }
        }

        let Some(query) = self.hooks.list_scope(query, &list).await? else {
            return Ok(ListPage { rows: Vec::new(), total: 0 });
        };

        let total = query.count().await?;
        let sortable = self.sort_columns();
        let query = match self.hooks.order(query, &list.sort_field, list.sort_asc) {
            Ok(ordered) => ordered.order_by(col(format!("{}.id", self.table)).asc()),
            Err(query) if sortable.contains(&list.sort_field) && !list.sort_field.contains('.') => {
                let column = col(format!("{}.{}", self.table, list.sort_field));
                (if list.sort_asc { query.order_by(column.asc()) } else { query.order_by(column.desc()) }).order_by(col(format!("{}.id", self.table)).asc())
            }
            Err(query) => query.order_by(col(format!("{}.id", self.table)).desc()),
        };

        let query = query.select([col(format!("{}.*", self.table))]);
        let mut records = rows(&query.for_page(list.page, list.per_page)).await?;
        self.hooks.rows(&mut records, list.tenant_id).await?;
        self.hooks.list_rows(&mut records, &list).await?;

        Ok(ListPage { rows: records, total })
    }

    async fn find(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<Map<String, Value>>> {
        let Some(row) = self.row(tenant_id, id).await? else {
            return Ok(None);
        };
        let mut values = self.values_of(&row);
        self.hooks.values(&mut values, &row, tenant_id).await?;
        Ok(Some(values))
    }

    fn blank(&self, cx: &Cx) -> Map<String, Value> {
        // A new record starts with what its domain presets, nothing else.
        let mut data = Map::new();
        self.hooks.blank(cx, &mut data);
        data
    }

    async fn save(&self, cx: &mut Cx, id: Option<i64>, data: Map<String, Value>) -> laravel::Result<Saved> {
        let definition = self.definition();
        let creating = id.is_none();
        let mut errors = Errors::default();

        for field in &definition.fields {
            if field.read_only || (field.create_only && !creating) {
                continue;
            }
            if field.kind == "object" {
                if let Some(Value::Object(object)) = data.get(&field.name) {
                    for child in &field.children {
                        validate_field(cx, child, object.get(&child.name).unwrap_or(&Value::Null), creating, &format!("{}.{}", field.name, child.name), &mut errors);
                    }
                }
                continue;
            }
            if !creating && !data.contains_key(&field.name) {
                continue;
            }
            validate_field(cx, field, data.get(&field.name).unwrap_or(&Value::Null), creating, &field.name, &mut errors);
        }
        self.hooks.validate(cx, id, &data, &mut errors).await?;
        if !errors.is_empty() {
            return Ok(Saved::Invalid(errors.0));
        }

        // An update that names the version it read is refused when the record changed since.
        if let (Some(id), Some(sent)) = (id, data.get(VERSION).and_then(Value::as_str).filter(|_| self.timestamps)) {
            let current = self.row(cx.tenant_id, id).await?.and_then(|row| row.get("updated_at").and_then(Value::as_str).and_then(version_of));
            if current.is_some_and(|current| version_of(sent).as_deref() != Some(current.as_str())) {
                errors.add(VERSION, crate::i18n::translate(cx, "The record was changed in the meantime. Load it again and repeat your change."));
                return Ok(Saved::Invalid(errors.0));
            }
        }

        let mut columns = Map::new();
        for field in &definition.fields {
            if !field.is_column() || (field.create_only && !creating) || field.name.starts_with("initial_") {
                continue;
            }
            if let Some(value) = data.get(&field.name) {
                let value = match value {
                    Value::String(text) if text.trim().is_empty() && field.nullable => Value::Null,
                    Value::String(text) if field.kind == "string" => json!(text.trim()),
                    other => other.clone(),
                };
                columns.insert(field.name.clone(), value);
            }
        }
        self.hooks.saving(cx, id, &data, &mut columns).await?;

        let kinds: HashMap<String, String> = definition.fields.iter().map(|field| (field.name.clone(), field.kind.clone())).collect();
        let mut values = Values::new();
        for (column, value) in &columns {
            let kind = kinds.get(column).cloned().unwrap_or_else(|| kind_of(value).to_owned());
            values = values.set(column, bind(value, &kind));
        }
        let now = laravel::now().timestamp();
        if self.timestamps {
            values = values.set("updated_at", now);
        }

        let id = match id {
            Some(id) => {
                if !columns.is_empty() || self.timestamps {
                    self.query(cx.tenant_id).filter(col(format!("{}.id", self.table)).eq(id)).update(values).await?;
                }
                id
            }
            None => {
                if let (Some(column), Some(tenant_id)) = (definition.tenant_column.clone(), cx.tenant_id)
                    && !columns.contains_key(&column)
                {
                    values = values.set(column, tenant_id);
                }
                if self.timestamps {
                    values = values.set("created_at", now);
                }
                db::table(self.table).insert_get_id(values, "id").await?
            }
        };

        self.hooks.saved(cx, id, creating, &data).await?;
        Ok(Saved::Stored(id))
    }

    async fn delete(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<String>> {
        if self.row(tenant_id, id).await?.is_none() {
            return Ok(None);
        }
        if let Some(reason) = self.hooks.deletion_blocker(tenant_id, id).await? {
            return Ok(Some(reason));
        }
        self.hooks.deleting(tenant_id, id).await?;

        let query = self.query(tenant_id).filter(col(format!("{}.id", self.table)).eq(id));
        if self.soft_deletes {
            query.update(Values::new().set("deleted_at", laravel::now().timestamp())).await?;
        } else {
            query.delete().await?;
        }
        Ok(None)
    }
}

/// The id in $value (`5`, `"5"`), the shape relation fields send.
pub fn id_of(value: &Value) -> Option<i64> {
    as_int(value).filter(|id| *id > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_times_parse_in_the_shapes_forms_send() {
        assert!(parse_date_time("2026-12-05 14:30").is_some());
        assert!(parse_date_time("2026-12-05T14:30:00.000000Z").is_some());
        assert!(parse_date_time("2026-12-05").is_some());
        assert!(parse_date_time("tomorrow").is_none());
    }

    #[test]
    fn email_format() {
        assert!(is_email("a@b.de"));
        assert!(!is_email("a@b"));
        assert!(!is_email("a b@c.de"));
    }
}
