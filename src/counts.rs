//! The numbers of navigation entries, relation tiles and dashboard cards (PHP `CountResolverService`,
//! `CountSource`, `DashboardCardValue`).

use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::resources::call::{Call, ResourceContext};
use crate::resources::{ResourceError, gateway};

/// A `count:` entry: a lookup with arguments or a resource with filters.
pub struct CountSource {
    pub lookup: Option<String>,
    pub resource: Option<String>,
    pub arguments: Value,
    pub filters: Value,
}

impl CountSource {
    pub fn of(config: &Value) -> Option<Self> {
        if problem(config).is_some() {
            return None;
        }
        Some(Self {
            lookup: config.get("lookup").and_then(Value::as_str).map(str::to_owned),
            resource: config.get("resource").and_then(Value::as_str).map(str::to_owned),
            arguments: config.get("arguments").filter(|value| value.is_object() || value.is_array()).cloned().unwrap_or_else(|| json!({})),
            filters: config.get("filters").filter(|value| value.is_object() || value.is_array()).cloned().unwrap_or_else(|| json!({})),
        })
    }
}

/// What is wrong with a `count:` entry (PHP `CountSource::problem()`).
pub fn problem(config: &Value) -> Option<&'static str> {
    let Some(map) = config.as_object() else {
        return Some("`count:` names a `lookup:` (with `arguments:`) or a `resource:` (with `filters:`).");
    };
    let lookup = map.get("lookup").filter(|value| !value.is_null());
    let resource = map.get("resource").filter(|value| !value.is_null());
    if lookup.is_some() && resource.is_some() {
        return Some("`count:` names a `lookup:` or a `resource:`, never both.");
    }
    let named = |value: Option<&Value>| value.and_then(Value::as_str).is_some_and(|text| !text.is_empty());
    if !named(lookup) && !named(resource) {
        return Some("`count:` names a `lookup:` (with `arguments:`) or a `resource:` (with `filters:`).");
    }
    if map.get("arguments").is_some_and(|value| !value.is_object() && !value.is_array()) {
        return Some("`count.arguments` is a map of names to values.");
    }
    if map.get("filters").is_some_and(|value| !value.is_object() && !value.is_array()) {
        return Some("`count.filters` is a map of names to values.");
    }
    if lookup.is_some() && map.contains_key("filters") {
        return Some("A lookup takes `arguments:`, a resource `filters:`.");
    }
    if resource.is_some() && map.contains_key("arguments") {
        return Some("A resource takes `filters:`, a lookup `arguments:`.");
    }
    None
}

/// The number of $config, `null` when it cannot be counted (PHP `CountResolverService::resolve()`).
pub async fn resolve(ctx: &Ctx, _owner: Option<&Call>, config: &Value, values: &Value) -> Result<Value, ResourceError> {
    let Some(source) = CountSource::of(config) else {
        return Ok(Value::Null);
    };
    let Some(key) = source.resource else {
        // Lookups answer with the resource steps.
        return Ok(Value::Null);
    };
    let Ok(call) = Call::of(&key, ResourceContext::screen(ctx)).await else {
        return Ok(Value::Null);
    };
    let filters: Map<String, Value> = crate::link::arguments(&source.filters, values);
    let counted = async {
        gateway::authorize(&call, crate::resources::Operation::List).await?;
        let query = gateway::query(&call, None, &filters, None)?;
        Ok::<_, ResourceError>(query.unordered().count().await?)
    }
    .await;
    match counted {
        Ok(count) => Ok(json!(count)),
        Err(ResourceError::Other(error)) => {
            tracing::error!("count of [{key}] failed: {error}");
            Ok(Value::Null)
        }
        Err(_) => Ok(Value::Null),
    }
}

/// The number a navigation entry shows; `null` without one.
pub async fn of_shell(ctx: &Ctx, count: &Value) -> laravel::Result<Value> {
    if ctx.tenant_id().is_none() {
        return Ok(Value::Null);
    }
    let values = json!({ "userId": ctx.user_id(), "today": laravel::time::today().to_string() });
    resolve(ctx, None, count, &values).await.map_err(crate::resources::ResourceError::into_laravel)
}

/// A count as a card shows it (PHP `DashboardCardValue::format()`).
pub fn format(value: &Value, locale: &str) -> Value {
    match value {
        Value::Null => Value::Null,
        other => match crate::format::numeric(other) {
            Some(number) => json!(crate::cells::number(number.round(), 0, locale)),
            None => match other {
                Value::String(text) => json!(text),
                Value::Bool(flag) => json!(if *flag { "1" } else { "" }),
                _ => Value::Null,
            },
        },
    }
}
