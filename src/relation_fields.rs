//! Form fields that name a record of another model (PHP `RelationFieldDefinition`, `RelationFieldRegistryService`):
//! a module registers `customerRelation` with the routes of its list and form and the model it names.

use std::sync::{Arc, LazyLock, RwLock};

use indexmap::IndexMap;
use laravel::db::col;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::field_types::{self, FieldType};
use crate::link::{self, data_get};
use crate::resources::layout;
use crate::resources::{self, Call, ResourceContext};

pub const ELEMENT: &str = "noerd::relation-field";

/// A relation field type (PHP `RelationFieldDefinition::model()`).
#[derive(Clone, Debug)]
pub struct RelationField {
    pub list_route: String,
    pub detail_route: Option<String>,
    /// The PHP class of the model it names: its owning resource reads it.
    pub model_class: Option<String>,
    pub element: String,
    /// List parameter → field of the record.
    pub scope: Vec<(String, String)>,
    pub record_fields: Vec<String>,
    /// A value or `$field` of the record, left out while empty.
    pub filters: Vec<(String, Value)>,
}

impl RelationField {
    pub fn model(list_route: &str, detail_route: Option<&str>, model_class: &str) -> Self {
        Self {
            list_route: list_route.to_owned(),
            detail_route: detail_route.map(str::to_owned),
            model_class: Some(model_class.to_owned()),
            element: ELEMENT.to_owned(),
            scope: Vec::new(),
            record_fields: Vec::new(),
            filters: Vec::new(),
        }
    }

    pub fn element(mut self, element: &str) -> Self {
        self.element = element.to_owned();
        self
    }

    pub fn scope(mut self, scope: &[(&str, &str)]) -> Self {
        self.scope = scope.iter().map(|(parameter, field)| ((*parameter).to_owned(), (*field).to_owned())).collect();
        self
    }

    pub fn record_fields(mut self, fields: &[&str]) -> Self {
        self.record_fields = fields.iter().map(|field| (*field).to_owned()).collect();
        self
    }

    /// The title and the record fields of the record $value names in the tenant; nothing for another tenant's key.
    async fn resolve(&self, ctx: &Ctx, value: Option<&Value>) -> laravel::Result<(String, Value)> {
        let nothing = (String::new(), Value::Null);
        let id = match value {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(text)) if !text.is_empty() => text.clone(),
            _ => return Ok(nothing),
        };
        let Some(owner) = self.model_class.as_deref().and_then(resources::owner_of_class) else {
            return Ok(nothing);
        };
        let model = owner.model();
        let query = model.query(ctx.tenant_id()).filter(col(model.qualify("id")).eq(id)).select([format!("{}.*", model.table)]);
        let Some(row) = crate::table::first(&query).await? else {
            return Ok(nothing);
        };
        let call = Call::new(owner, ResourceContext::screen(ctx)).await?;
        // The title may be a value the resource computes (an accessor in PHP).
        let mut loaded = [model.read(row)];
        call.resource.load(&call, &mut loaded).await.map_err(crate::resources::ResourceError::into_laravel)?;
        let [row] = loaded;
        let title = crate::list_filter::record_title(&call, &row, crate::list_filter::title_column(&call)?.as_ref(), &ctx.locale);
        let record = if self.record_fields.is_empty() {
            Value::Null
        } else {
            let source = Value::Object(row);
            Value::Object(self.record_fields.iter().map(|field| (field.clone(), data_get(&source, field).cloned().unwrap_or(Value::Null))).collect())
        };
        Ok((title, record))
    }

    /// PHP `pickedTitleField()`: the column of the title column of the model's resource.
    async fn picked_title_field(&self, ctx: &Ctx) -> laravel::Result<Option<String>> {
        let Some(owner) = self.model_class.as_deref().and_then(resources::owner_of_class) else {
            return Ok(None);
        };
        let call = Call::new(owner, ResourceContext::screen(ctx)).await?;
        Ok(crate::list_filter::title_column(&call)?.and_then(|column| column.get("field").and_then(Value::as_str).map(str::to_owned)))
    }

    /// The `relation` extra of a field of the type (PHP `RelationFieldRegistryService::relation()`).
    pub async fn relation(&self, ctx: &Ctx, field: &Value, record: &Map<String, Value>) -> laravel::Result<Value> {
        let source = Value::Object(record.clone());
        let mut scope = Map::new();
        for (parameter, path) in &self.scope {
            scope.insert(parameter.clone(), data_get(&source, path).cloned().unwrap_or(Value::Null));
        }
        let complete = !scope.values().any(Value::is_null);
        let mut filters = Map::new();
        for (parameter, value) in &self.filters {
            let value = match value.as_str().and_then(|text| text.strip_prefix('$')) {
                Some(path) => data_get(&source, path).cloned().unwrap_or(Value::Null),
                None => value.clone(),
            };
            if !value.is_null() && value != json!("") {
                filters.insert(parameter.clone(), value);
            }
        }
        let name = field.get("field").and_then(Value::as_str).unwrap_or_default();
        let value = data_get(&source, name);
        let (title, related) = self.resolve(ctx, value).await?;
        let detail = self.detail_route.as_deref().and_then(|route| {
            let mut arguments = Map::new();
            arguments.insert("modelId".into(), json!(0));
            arguments.extend(scope.clone());
            link::url(route, &arguments)
        });
        let picker = complete.then(|| {
            let mut arguments = filters.clone();
            arguments.extend(scope.clone());
            arguments.insert("select".into(), json!(1));
            link::url(&self.list_route, &arguments)
        });
        let create = match (&self.detail_route, complete) {
            (Some(route), true) => link::url(route, &scope),
            _ => None,
        };
        Ok(json!({
            // The title belongs to this record only: the form may hold another id meanwhile.
            "id": value.filter(|value| matches!(value, Value::Number(_) | Value::String(_))).cloned().unwrap_or(Value::Null),
            "title": title,
            "record": related,
            "recordFields": self.record_fields,
            "titleField": self.picked_title_field(ctx).await?,
            "pickerUrl": picker.flatten(),
            "detailUrl": detail.map(|url| replace_zero_id(&url)),
            "createUrl": create,
        }))
    }
}

/// `/0` as the first path segment of its own becomes `/:id` (PHP `preg_replace('#/0(?=/|$|\?)#', '/:id', …, 1)`).
fn replace_zero_id(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut index = 0;
    while let Some(found) = url[index..].find("/0") {
        let at = index + found;
        let next = bytes.get(at + 2).copied();
        if matches!(next, None | Some(b'/') | Some(b'?')) {
            return format!("{}/:id{}", &url[..at], &url[at + 2..]);
        }
        index = at + 2;
    }
    url.to_owned()
}

static REGISTRY: LazyLock<RwLock<IndexMap<String, Arc<RelationField>>>> = LazyLock::new(Default::default);

/// Register the relation field type $name and the element that draws it.
pub fn register(name: &str, definition: RelationField) {
    let definition = Arc::new(definition);
    REGISTRY.write().expect("relation fields").insert(name.to_owned(), definition.clone());
    field_types::register(
        name,
        FieldType::element(&definition.element).with_async_resolver(Arc::new(move |ctx, field, record| {
            let definition = definition.clone();
            Box::pin(async move {
                let mut extra = Map::new();
                extra.insert("relation".into(), definition.relation(ctx, field, record).await?);
                Ok(extra)
            })
        })),
    );
}

pub fn get(name: &str) -> Option<Arc<RelationField>> {
    REGISTRY.read().expect("relation fields").get(name).cloned()
}

/// How the records behind the filled-in $values are called, by field, so a form shows them (PHP
/// `RelationFieldRegistryService::named()`).
pub async fn named(ctx: &Ctx, fields: &[Value], values: &Map<String, Value>) -> laravel::Result<Map<String, Value>> {
    let source = Value::Object(values.clone());
    let mut filled = Vec::new();
    layout::walk(fields, &mut |field| {
        let definition = field.get("type").and_then(Value::as_str).and_then(get);
        if let (Some(name), Some(definition)) = (layout::field_name(field), definition)
            && let Some(id @ (Value::Number(_) | Value::String(_))) = data_get(&source, name)
            && id.as_str() != Some("")
        {
            filled.push((name.to_owned(), definition, id.clone()));
        }
    });

    let mut relations = Map::new();
    for (name, definition, id) in filled {
        let (title, record) = definition.resolve(ctx, Some(&id)).await?;
        relations.insert(name, json!({ "id": id, "title": title, "record": record }));
    }
    Ok(relations)
}

#[cfg(test)]
mod tests {
    use super::replace_zero_id;

    #[test]
    fn the_zero_id_becomes_a_placeholder() {
        assert_eq!(replace_zero_id("/customer/addresses/0/edit?customer_id=3"), "/customer/addresses/:id/edit?customer_id=3");
        assert_eq!(replace_zero_id("/customer/addresses/0"), "/customer/addresses/:id");
        assert_eq!(replace_zero_id("/a/01/0?x=1"), "/a/01/:id?x=1");
    }
}
