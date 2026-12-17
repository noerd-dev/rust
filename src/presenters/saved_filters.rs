//! A person's saved states of a list (PHP `SavedFiltersService`).

use laravel::db::{self, col};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::resources::ResourceError;

const TABLE: &str = "noerd_saved_filters";
const STATE: [&str; 6] = ["search", "sort", "direction", "view", "cf", "filter"];

fn truncated(text: &str) -> String {
    text.chars().take(255).collect()
}

/// The list state of $query: known keys only, sorted, nothing empty (PHP `SavedFiltersService::state()`).
pub fn state(query: &Map<String, Value>) -> Map<String, Value> {
    let mut keys: Vec<&String> = query.keys().filter(|key| STATE.contains(&key.as_str())).collect();
    keys.sort();
    let mut state = Map::new();
    for key in keys {
        let value = match &query[key] {
            Value::Object(entries) => {
                let mut names: Vec<&String> = entries.keys().take(50).collect();
                names.sort();
                Value::Object(names.into_iter().map(|name| (name.clone(), json!(scalar_text(&entries[name])))).collect())
            }
            Value::Array(entries) => Value::Object(entries.iter().take(50).enumerate().map(|(index, entry)| (index.to_string(), json!(scalar_text(entry)))).collect()),
            Value::Null => continue,
            scalar => json!(truncated(&crate::routes::scalar(scalar))),
        };
        let empty = match &value {
            Value::String(text) => text.is_empty(),
            Value::Object(map) => map.is_empty(),
            _ => false,
        };
        if !empty {
            state.insert(key.clone(), value);
        }
    }
    state
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::Array(_) | Value::Object(_) | Value::Null => String::new(),
        scalar => truncated(&crate::routes::scalar(scalar)),
    }
}

fn as_value(state: Map<String, Value>) -> Value {
    if state.is_empty() { json!([]) } else { Value::Object(state) }
}

pub async fn present(ctx: &Ctx, list: &str, route: &str, query: &Map<String, Value>, scope: &Map<String, Value>) -> Result<Value, ResourceError> {
    let (Some(tenant_id), Some(user_id)) = (ctx.tenant_id(), ctx.user_id()) else {
        return Ok(Value::Null);
    };
    let index = format!("{route}.index");
    if crate::link::url(&index, scope).is_none() {
        return Ok(Value::Null);
    }
    let current = state(query);
    let rows = crate::table::rows(
        &db::table(TABLE).filter(col("tenant_id").eq(tenant_id)).filter(col("user_id").eq(user_id)).filter(col("list").eq(list.to_owned())).order_by(col("name").asc()),
    )
    .await?;
    let mut items = Vec::new();
    for row in rows {
        let stored = match row.get("query") {
            Some(Value::Object(map)) => map.clone(),
            Some(Value::String(text)) => serde_json::from_str::<Map<String, Value>>(text).unwrap_or_default(),
            _ => Map::new(),
        };
        let saved = state(&stored);
        let mut arguments = saved.clone();
        arguments.extend(scope.clone());
        let id = row.get("id").and_then(Value::as_i64).unwrap_or_default();
        items.push(json!({
            "id": id,
            "name": row.get("name").map(crate::routes::scalar).unwrap_or_default(),
            "url": crate::link::url(&index, &arguments).unwrap_or_default(),
            "active": !current.is_empty() && saved == current,
            "deleteUrl": crate::routes::url("noerd.saved-filters.destroy", &Map::from_iter([("modelId".to_owned(), json!(id))])).unwrap_or_default(),
        }));
    }
    Ok(json!({
        "list": list,
        "storeUrl": crate::routes::url("noerd.saved-filters.store", &Map::new()).unwrap_or_default(),
        "query": as_value(current),
        "items": items,
    }))
}

/// Store $query under $name, replacing a filter of the same name (PHP `SavedFiltersService::save()`).
pub async fn save(ctx: &Ctx, list: &str, name: &str, query: &Map<String, Value>) -> laravel::Result<()> {
    let (Some(tenant_id), Some(user_id)) = (ctx.tenant_id(), ctx.user_id()) else {
        return Err(crate::error(403, "This action is unauthorized."));
    };
    let stored = serde_json::to_string(&as_value(state(query))).unwrap_or_else(|_| "[]".into());
    let now = laravel::now().strftime("%Y-%m-%d %H:%M:%S").to_string();
    let existing = db::table(TABLE).filter(col("tenant_id").eq(tenant_id)).filter(col("user_id").eq(user_id)).filter(col("list").eq(list.to_owned())).filter(col("name").eq(name.to_owned()));
    let mut values = Map::new();
    values.insert("query".into(), json!(stored));
    values.insert("updated_at".into(), json!(now));
    if existing.clone().exists().await? {
        existing.update(crate::table::values(&values)).await?;
    } else {
        values.insert("tenant_id".into(), json!(tenant_id));
        values.insert("user_id".into(), json!(user_id));
        values.insert("list".into(), json!(list));
        values.insert("name".into(), json!(name));
        values.insert("created_at".into(), json!(now));
        db::table(TABLE).insert(crate::table::values(&values)).await?;
    }
    Ok(())
}

pub async fn delete(ctx: &Ctx, id: i64) -> laravel::Result<()> {
    let (Some(tenant_id), Some(user_id)) = (ctx.tenant_id(), ctx.user_id()) else {
        return Err(crate::error(404, "Not Found"));
    };
    let deleted = db::table(TABLE).filter(col("id").eq(id)).filter(col("tenant_id").eq(tenant_id)).filter(col("user_id").eq(user_id)).delete().await?;
    if deleted == 0 {
        return Err(crate::error(404, "Not Found"));
    }
    Ok(())
}
