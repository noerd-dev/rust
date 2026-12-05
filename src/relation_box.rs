//! `noerd::relation-box`: the tiles of a page's relations, each with the
//! number of related records (PHP `RelationBox`).
//!
//! A module registers how a relation is counted ([`register`]); a tile whose
//! relation has no counter shows 0.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value, json};

use crate::screens::{self, BoxFuture, Cx, Screen, as_int};

type Counter = Arc<dyn Fn(Option<i64>, i64) -> BoxFuture<'static, laravel::Result<i64>> + Send + Sync>;

static COUNTERS: LazyLock<RwLock<HashMap<(String, String), Counter>>> = LazyLock::new(Default::default);

/// Count the records of $relation of a $model record (`Noerd\Party\Models\Party`, `roles`).
pub fn register<F, Fut>(model: &str, relation: &str, count: F)
where
    F: Fn(Option<i64>, i64) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<i64>> + Send + 'static,
{
    let counter: Counter = Arc::new(move |tenant_id, id| Box::pin(count(tenant_id, id)));
    COUNTERS.write().expect("relation counters").insert((model.to_owned(), relation.to_owned()), counter);
}

fn counter(model: &str, relation: &str) -> Option<Counter> {
    COUNTERS.read().expect("relation counters").get(&(model.to_owned(), relation.to_owned())).cloned()
}

/// A list sent as query parameters (`relations[0][label]`) arrives as an object.
fn list_of(value: Option<&Value>) -> Value {
    match value {
        Some(Value::Array(items)) => Value::Array(items.clone()),
        Some(Value::Object(map)) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by_key(|(key, _)| key.parse::<usize>().unwrap_or(usize::MAX));
            Value::Array(entries.into_iter().map(|(_, item)| item.clone()).collect())
        }
        _ => json!([]),
    }
}

pub struct RelationBox;

impl RelationBox {
    async fn resolve(cx: &mut Cx) -> laravel::Result<()> {
        let model = cx.string("modelClass");
        let model_id = cx.get("modelId").clone();
        let mut tiles = Vec::new();

        if let Some(id) = as_int(&model_id).filter(|id| *id > 0) {
            let relations = cx.get("relations").as_array().cloned().unwrap_or_default();
            for tile in relations {
                let text = |key: &str| tile.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
                let route = text("modalRoute").filter(|route| screens::route(route).is_some());
                let component = text("modalComponent");
                if route.is_none() && component.is_none() {
                    continue;
                }

                let count = match text("relation").and_then(|relation| counter(&model, &relation)) {
                    Some(count) => count(cx.tenant_id, id).await?,
                    None => 0,
                };

                tiles.push(json!({
                    "label": text("label").unwrap_or_default(),
                    "heroicon": text("heroicon").unwrap_or_else(|| "rectangle-stack".to_owned()),
                    "modalRoute": route,
                    "modalComponent": component,
                    "arguments": crate::presenter::map_value(crate::presenter::arguments(cx, tile.get("arguments"), &model_id)),
                    "count": count,
                }));
            }
        }

        cx.set("resolvedRelations", tiles);
        Ok(())
    }
}

impl Screen for RelationBox {
    fn listeners(&self, _cx: &Cx) -> Vec<String> {
        vec!["closeTopModal".to_owned()]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = screens::object(json!({
            "modelClass": cx.param_string("modelClass").unwrap_or_default(),
            "modelId": cx.param("modelId").cloned().unwrap_or(Value::Null),
            "relations": list_of(cx.param("relations")),
            "resolvedRelations": [],
        }));
        Self::resolve(cx).await
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method == "closeTopModal" || method == "refreshCounts" {
            Self::resolve(cx).await?;
        }
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(Value::Object(Map::new()))
    }
}
