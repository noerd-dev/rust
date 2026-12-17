//! What a resource knows of its table (the part of an Eloquent model the
//! resource engine reads): the table, its tenant column, the casts, the
//! hidden and guarded columns and the relations a list or form may show.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use laravel::db::{self, col};
use serde_json::{Map, Value, json};

/// How a column reads (PHP `$casts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    Bool,
    Int,
    Float,
    /// `decimal:N`: read as a string with N places, like Eloquent.
    Decimal(u8),
    Date,
    DateTime,
    /// `array`, `json`, `collection`: the column holds JSON.
    Json,
    /// `encrypted` and other casts the engine leaves as they are.
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guarded {
    /// `$guarded = ['*']`: no column is mass assigned.
    All,
    Columns(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationKind {
    /// The row holds the key of the related row (`customer_id` → `customers.id`).
    BelongsTo,
    /// The related row holds the key of this row.
    HasOne,
    /// Many related rows hold the key of this row (only counted).
    HasMany,
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub name: String,
    pub kind: RelationKind,
    /// The PHP class of the related model: who owns it and what gates guard it.
    pub class: String,
    pub table: String,
    /// BelongsTo: the column of this row; HasOne/HasMany: the column of the related row.
    pub foreign_key: String,
    pub tenant_scoped: bool,
    pub hidden: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ModelSpec {
    /// The PHP class (`Noerd\Models\NoerdLanguage`): what the object permissions name.
    pub class: String,
    pub table: String,
    /// The model belongs to a tenant (`BelongsToTenant`): every query is narrowed to it.
    pub tenant_scoped: bool,
    pub timestamps: bool,
    pub soft_deletes: bool,
    pub hidden: Vec<String>,
    pub guarded: Guarded,
    pub casts: Vec<(String, Cast)>,
    /// Columns the model fills itself on create (PHP `$attributes`).
    pub attribute_defaults: Vec<(String, Value)>,
    /// The model casts `custom_attributes` (every `NoerdModel`).
    pub custom_attributes: bool,
    pub relations: Vec<Relation>,
}

impl ModelSpec {
    /// A `NoerdModel`: tenant scoped, with timestamps and `custom_attributes`, `id` guarded.
    pub fn noerd(class: &str, table: &str) -> Self {
        Self {
            class: class.to_owned(),
            table: table.to_owned(),
            tenant_scoped: true,
            timestamps: true,
            soft_deletes: false,
            hidden: Vec::new(),
            guarded: Guarded::Columns(vec!["id".to_owned()]),
            casts: vec![("id".to_owned(), Cast::Int), ("custom_attributes".to_owned(), Cast::Json)],
            attribute_defaults: Vec::new(),
            custom_attributes: true,
            relations: Vec::new(),
        }
    }

    /// A plain model without a tenant.
    pub fn plain(class: &str, table: &str) -> Self {
        Self { tenant_scoped: false, custom_attributes: false, casts: vec![("id".to_owned(), Cast::Int)], ..Self::noerd(class, table) }
    }

    pub fn cast(mut self, column: &str, cast: Cast) -> Self {
        self.casts.retain(|(name, _)| name != column);
        self.casts.push((column.to_owned(), cast));
        self
    }

    pub fn hidden(mut self, columns: &[&str]) -> Self {
        self.hidden.extend(columns.iter().map(|column| (*column).to_owned()));
        self
    }

    pub fn guarded(mut self, guarded: Guarded) -> Self {
        self.guarded = guarded;
        self
    }

    pub fn without_timestamps(mut self) -> Self {
        self.timestamps = false;
        self
    }

    pub fn soft_deletes(mut self) -> Self {
        self.soft_deletes = true;
        self
    }

    pub fn default_attribute(mut self, column: &str, value: Value) -> Self {
        self.attribute_defaults.push((column.to_owned(), value));
        self
    }

    pub fn relation(mut self, relation: Relation) -> Self {
        self.relations.push(relation);
        self
    }

    pub fn timestamp_columns(&self) -> Vec<&'static str> {
        if self.timestamps { vec!["created_at", "updated_at"] } else { Vec::new() }
    }

    pub fn cast_of(&self, column: &str) -> Option<Cast> {
        self.casts.iter().find(|(name, _)| name == column).map(|(_, cast)| *cast).or_else(|| {
            (self.timestamps && (column == "created_at" || column == "updated_at")).then_some(Cast::DateTime)
        })
    }

    pub fn relation_named(&self, name: &str) -> Option<&Relation> {
        self.relations.iter().find(|relation| relation.name == name)
    }

    /// $row as the model reads it: the casts applied, dates as ATOM.
    pub fn read(&self, mut row: Map<String, Value>) -> Map<String, Value> {
        for (column, value) in row.iter_mut() {
            if let Some(cast) = self.cast_of(column) {
                *value = cast_value(cast, std::mem::take(value));
            }
        }
        row
    }

    /// A new query of the model's table, narrowed to $tenant_id when the model belongs to a tenant.
    pub fn query(&self, tenant_id: Option<i64>) -> db::Builder {
        let mut query = db::table(self.table.as_str());
        if self.tenant_scoped {
            query = query.filter(col(format!("{}.tenant_id", self.table)).eq(tenant_id.unwrap_or(0)));
        }
        if self.soft_deletes {
            query = query.filter(col(format!("{}.deleted_at", self.table)).is_null());
        }
        query
    }

    /// `table.column`.
    pub fn qualify(&self, column: &str) -> String {
        format!("{}.{}", self.table, column)
    }
}

pub fn cast_value(cast: Cast, value: Value) -> Value {
    match (cast, value) {
        (_, Value::Null) => Value::Null,
        (Cast::Bool, Value::Number(number)) => json!(number.as_f64().unwrap_or_default() != 0.0),
        (Cast::Bool, Value::String(text)) => json!(!(text.is_empty() || text == "0")),
        (Cast::Int, Value::String(text)) => text.trim().parse::<i64>().map_or(Value::String(text), |number| json!(number)),
        (Cast::Int, Value::Bool(flag)) => json!(i64::from(flag)),
        (Cast::Float, Value::String(text)) => text.trim().parse::<f64>().map_or(Value::String(text), |number| json!(number)),
        (Cast::Decimal(places), value) => match crate::format::numeric(&value) {
            Some(number) => json!(format!("{number:.*}", usize::from(places))),
            None => value,
        },
        (Cast::Json, Value::String(text)) => serde_json::from_str(&text).unwrap_or(Value::Null),
        (Cast::DateTime, Value::String(text)) => crate::table::atom(&text).map_or(Value::String(text), Value::String),
        (Cast::Date, Value::String(text)) => Value::String(text.get(0..10).unwrap_or(&text).to_owned()),
        (_, value) => value,
    }
}

/// A column of a table as the schema describes it (PHP `Schema::getColumns()`).
#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    /// The full type, lower case: `varchar(255)`, `tinyint(1)`, `enum('a','b')`.
    pub column_type: String,
    /// The bare type: `varchar`, `text`.
    pub type_name: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub auto_increment: bool,
}

static COLUMNS: LazyLock<RwLock<HashMap<String, Vec<Column>>>> = LazyLock::new(Default::default);
static FOREIGN_KEYS: LazyLock<RwLock<HashMap<String, Vec<(String, String)>>>> = LazyLock::new(Default::default);

fn text(row: &Map<String, Value>, key: &str) -> Option<String> {
    match row.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Null) | None => None,
        Some(other) => Some(crate::routes::scalar(other)),
    }
}

/// The columns of $table, cached for the process.
pub async fn columns(table: &str) -> laravel::Result<Vec<Column>> {
    if let Some(columns) = COLUMNS.read().expect("columns").get(table) {
        return Ok(columns.clone());
    }
    let query = db::table("information_schema.columns")
        .select([
            "column_name as name",
            "column_type as column_type",
            "data_type as type_name",
            "is_nullable as nullable",
            "column_default as column_default",
            "extra as extra",
        ])
        .filter(db::raw!("table_schema = database()"))
        .filter(col("table_name").eq(table.to_owned()))
        .order_by("ordinal_position");
    let rows = crate::table::rows(&query).await?;
    let columns: Vec<Column> = rows
        .iter()
        .map(|row| Column {
            name: text(row, "name").unwrap_or_default(),
            column_type: text(row, "column_type").unwrap_or_default().to_lowercase(),
            type_name: text(row, "type_name").unwrap_or_default().to_lowercase(),
            nullable: text(row, "nullable").as_deref() == Some("YES"),
            default: text(row, "column_default").filter(|default| default != "NULL"),
            auto_increment: text(row, "extra").is_some_and(|extra| extra.contains("auto_increment")),
        })
        .collect();
    if !columns.is_empty() {
        COLUMNS.write().expect("columns").insert(table.to_owned(), columns.clone());
    }
    Ok(columns)
}

pub async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    Ok(columns(table).await?.iter().any(|candidate| candidate.name == column))
}

/// The single-column foreign keys of $table: (column, referenced table).
pub async fn foreign_keys(table: &str) -> laravel::Result<Vec<(String, String)>> {
    if let Some(keys) = FOREIGN_KEYS.read().expect("foreign keys").get(table) {
        return Ok(keys.clone());
    }
    let query = db::table("information_schema.key_column_usage")
        .select(["constraint_name as constraint_name", "column_name as name", "referenced_table_name as referenced"])
        .filter(db::raw!("table_schema = database()"))
        .filter(col("table_name").eq(table.to_owned()))
        .filter(col("referenced_table_name").is_not_null());
    let rows = crate::table::rows(&query).await?;
    let mut by_constraint: indexmap::IndexMap<String, Vec<(String, String)>> = indexmap::IndexMap::new();
    for row in rows {
        by_constraint
            .entry(text(&row, "constraint_name").unwrap_or_default())
            .or_default()
            .push((text(&row, "name").unwrap_or_default(), text(&row, "referenced").unwrap_or_default()));
    }
    let keys: Vec<(String, String)> = by_constraint.into_values().filter(|columns| columns.len() == 1).map(|mut columns| columns.remove(0)).collect();
    FOREIGN_KEYS.write().expect("foreign keys").insert(table.to_owned(), keys.clone());
    Ok(keys)
}

/// $value of $column as the model $model casts it.
pub fn cast_value_for(model: &ModelSpec, column: &str, value: Value) -> Value {
    match model.cast_of(column) {
        Some(cast) => cast_value(cast, value),
        None => value,
    }
}
