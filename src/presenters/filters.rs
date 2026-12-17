//! The dropdown filters above a list (PHP `ListPresenter::headerFilters()`).

use serde_json::{Map, Value, json};

use crate::list_filter::{DATE_KINDS, ListFilter};
use crate::resources::ResourceError;
use crate::resources::call::Call;

fn no_titles(_field: &str, _value: &Value) -> Option<String> {
    None
}

pub async fn present(call: &Call, declared: &[&Value], query: &Map<String, Value>, scope: &Map<String, Value>) -> Result<Vec<Map<String, Value>>, ResourceError> {
    let ctx = call.ctx();
    let filterable: Vec<String> = call.list_filters().into_iter().map(|field| field.name).collect();
    let chosen = query.get("filter").and_then(Value::as_object).cloned().unwrap_or_default();
    let formatting = crate::formatting::of(ctx).await?;
    let mut presented = Vec::new();
    for filter in declared {
        let definition = ListFilter::from_array(filter, Some(call.model.clone()), Some(&ctx.locale)).map_err(|message| ResourceError::Other(crate::error(500, message)))?;
        if scope.contains_key(&definition.field) {
            continue;
        }
        let mut definition = definition.for_model(Some(call.model.clone())).within(scope.clone());
        let options = definition.resolved_options(ctx).await?.clone();
        let is_date = DATE_KINDS.contains(&definition.kind);
        if !is_date && options.is_empty() {
            continue;
        }
        // An empty filter in the query string is still a choice: only a missing one takes its default.
        let value = match chosen.get(&definition.field) {
            Some(Value::Null) => String::new(),
            Some(Value::Array(_) | Value::Object(_)) => String::new(),
            Some(value) => crate::routes::scalar(value),
            None => definition.default_value().unwrap_or_default().to_owned(),
        };
        let mut value = value;
        let mut applied = if is_date { crate::list_filter::resolve_date(&value).unwrap_or_default() } else { value.clone() };
        if !is_date && !value.is_empty() && !options.contains_key(&value) {
            value.clear();
            applied.clear();
        }
        let value_label = if applied.is_empty() {
            String::new()
        } else {
            match options.get(&value) {
                Some(label) => label.clone(),
                None if is_date => {
                    let mut column = Map::new();
                    column.insert("type".into(), json!("date"));
                    crate::cells::format(&json!(applied), &column, &formatting, &no_titles)
                }
                None => value.clone(),
            }
        };
        let mut entry = Map::new();
        entry.insert("field".into(), json!(definition.field));
        entry.insert("label".into(), json!(definition.label));
        entry.insert("kind".into(), json!(if is_date { "date" } else { "picklist" }));
        entry.insert("value".into(), json!(if applied.is_empty() { String::new() } else { value.clone() }));
        entry.insert("valueLabel".into(), json!(value_label));
        entry.insert("isCustomDate".into(), json!(is_date && !applied.is_empty() && !options.contains_key(&value)));
        entry.insert("options".into(), Value::Array(options.iter().map(|(key, label)| json!({ "value": key, "label": label })).collect()));
        entry.insert("applies".into(), json!(!applied.is_empty() && filterable.contains(&definition.field)));
        entry.insert("applied".into(), json!(applied));
        presented.push(entry);
    }
    Ok(presented)
}
