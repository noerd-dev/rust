//! The columns and foreign keys of a table, read once from the database
//! (PHP `SchemaColumnCache`, `Schema::getColumns`, `Schema::getForeignKeys`).

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use indexmap::IndexMap;
use laravel::db::{self, col};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    /// The full type (`varchar(255)`, `bigint unsigned`, `enum('a','b')`).
    pub ty: String,
    /// The base type (`varchar`, `bigint`, `text`).
    pub type_name: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub auto_increment: bool,
}

impl Column {
    /// The maximal length of a `varchar(n)` / `char(n)` column.
    pub fn length(&self) -> Option<u64> {
        let open = self.ty.find('(')?;
        let close = self.ty[open..].find(')')? + open;
        self.ty[open + 1..close].parse().ok()
    }

    pub fn is_long_text(&self) -> bool {
        matches!(self.type_name.as_str(), "text" | "tinytext" | "mediumtext" | "longtext")
    }
}

static COLUMNS: LazyLock<RwLock<HashMap<String, IndexMap<String, Column>>>> = LazyLock::new(Default::default);
static FOREIGN: LazyLock<RwLock<HashMap<String, HashMap<String, String>>>> = LazyLock::new(Default::default);

/// The columns of $table by name, in their order.
pub async fn columns(table: &str) -> laravel::Result<IndexMap<String, Column>> {
    if let Some(columns) = COLUMNS.read().expect("schema cache").get(table) {
        return Ok(columns.clone());
    }

    let rows = crate::table::rows(
        &db::table("information_schema.COLUMNS")
            .select(["COLUMN_NAME as name", "COLUMN_TYPE as ty", "DATA_TYPE as type_name", "IS_NULLABLE as nullable", "COLUMN_DEFAULT as dflt", "EXTRA as extra"])
            .filter(col("TABLE_SCHEMA").eq(db::raw!("DATABASE()")))
            .filter(col("TABLE_NAME").eq(table))
            .order_by("ORDINAL_POSITION"),
    )
    .await?;

    let text = |row: &serde_json::Map<String, Value>, key: &str| row.get(key).map(crate::routes::scalar).unwrap_or_default();
    let columns: IndexMap<String, Column> = rows
        .iter()
        .map(|row| {
            let column = Column {
                name: text(row, "name"),
                ty: text(row, "ty").to_lowercase(),
                type_name: text(row, "type_name").to_lowercase(),
                nullable: text(row, "nullable") == "YES",
                default: row.get("dflt").filter(|value| !value.is_null()).map(crate::routes::scalar),
                auto_increment: text(row, "extra").contains("auto_increment"),
            };
            (column.name.clone(), column)
        })
        .collect();

    if !columns.is_empty() {
        COLUMNS.write().expect("schema cache").insert(table.to_owned(), columns.clone());
    }
    Ok(columns)
}

pub async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    Ok(columns(table).await?.contains_key(column))
}

/// The single-column foreign keys of $table: column → referenced table.
pub async fn foreign_keys(table: &str) -> laravel::Result<HashMap<String, String>> {
    if let Some(keys) = FOREIGN.read().expect("schema cache").get(table) {
        return Ok(keys.clone());
    }

    let rows = crate::table::rows(
        &db::table("information_schema.KEY_COLUMN_USAGE")
            .select(["COLUMN_NAME as name", "REFERENCED_TABLE_NAME as target", "CONSTRAINT_NAME as constraint_name"])
            .filter(col("TABLE_SCHEMA").eq(db::raw!("DATABASE()")))
            .filter(col("TABLE_NAME").eq(table))
            .filter(col("REFERENCED_TABLE_NAME").is_not_null()),
    )
    .await?;

    let mut per_constraint: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for row in &rows {
        let constraint = row.get("constraint_name").map(crate::routes::scalar).unwrap_or_default();
        per_constraint.entry(constraint).or_default().push((
            row.get("name").map(crate::routes::scalar).unwrap_or_default(),
            row.get("target").map(crate::routes::scalar).unwrap_or_default(),
        ));
    }
    let keys: HashMap<String, String> = per_constraint.into_values().filter(|columns| columns.len() == 1).map(|mut columns| columns.remove(0)).collect();

    FOREIGN.write().expect("schema cache").insert(table.to_owned(), keys.clone());
    Ok(keys)
}

/// Forget what was read (after a migration).
pub fn forget() {
    COLUMNS.write().expect("schema cache").clear();
    FOREIGN.write().expect("schema cache").clear();
}

/// The list type of a column type (PHP `ListColumnIntrospection::columnType`).
pub fn list_type(column: &Column) -> Option<&'static str> {
    if column.ty.starts_with("tinyint(1)") {
        return Some("bool");
    }
    Some(match column.type_name.as_str() {
        "tinyint" | "int" | "integer" | "bigint" | "mediumint" | "smallint" | "decimal" | "numeric" | "float" | "double" | "real" => "number",
        "boolean" | "bool" => "bool",
        "date" => "date",
        "datetime" | "timestamp" => "datetime",
        "time" => "time",
        _ => return None,
    })
}
