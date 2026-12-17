//! Rows of any table as JSON maps.

use laravel::db::{AnyRow, Builder, FromRow};
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use serde_json::{Map, Number, Value, json};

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
    // Text before JSON: the JSON decoder also takes a text column and would read "52091" as a number.
    attempt!(String, |value: String| json!(value));
    attempt!(Value, |value: Value| value);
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

/// `2026-12-05 00:43:32` as an ATOM timestamp in UTC (`2026-12-05T00:43:32+00:00`).
pub fn atom(text: &str) -> Option<String> {
    let text = text.trim();
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return Some(timestamp.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string());
    }
    let datetime: DateTime = text.get(0..19)?.replace('T', " ").parse().ok()?;
    Some(datetime.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
}

/// JSON values as the values of an insert or update: objects and lists as JSON text.
pub fn values(map: &Map<String, Value>) -> laravel::db::Values {
    map.iter().fold(laravel::db::Values::new(), |values, (column, value)| match value {
        Value::Null => values.set(column, Option::<String>::None),
        Value::Bool(flag) => values.set(column, *flag),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => values.set(column, integer),
            None => values.set(column, number.as_f64().unwrap_or_default()),
        },
        Value::String(text) => values.set(column, text.clone()),
        other => values.set(column, other.to_string()),
    })
}
