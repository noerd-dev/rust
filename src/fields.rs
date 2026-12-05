//! The field types a detail form knows: the built-in ones a theme element
//! renders, and the ones a screen of their own renders (relation fields).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value, json};

use crate::screens::{self, BoxFuture, Cx, Screen, object};

/// Props of a screen-rendered field: `(field, host, modelId)` → mount params.
pub type PropsFn = Arc<dyn Fn(&Value, &Cx, &Value) -> Map<String, Value> + Send + Sync>;

#[derive(Clone)]
pub enum FieldType {
    /// Rendered by a theme element: `target`'s last segment names it.
    Include { target: &'static str },
    /// Rendered by the screen `target`, mounted with `props`.
    Screen { target: &'static str, props: PropsFn },
}

static TYPES: LazyLock<RwLock<HashMap<String, FieldType>>> = LazyLock::new(|| {
    let include = |target| FieldType::Include { target };
    let types = [
        ("picklist", include("noerd::components.forms.picklist")),
        ("setupCollectionSelect", include("noerd::components.forms.setup-collection-select")),
        ("belongsToMany", include("themes::default.belongs-to-many")),
        ("checkbox", include("noerd::components.forms.checkbox")),
        ("translatableRichText", include("themes::default.translatable-rich-text")),
        ("translatableText", include("noerd::components.forms.translatable-text")),
        ("translatableTextarea", include("noerd::components.forms.translatable-textarea")),
        ("button", include("themes::default.button")),
        ("colorHex", include("themes::default.color-hex")),
        ("currency", include("noerd::components.forms.input-currency")),
        ("textarea", include("noerd::components.forms.input-textarea")),
        ("file", include("noerd::components.forms.file")),
        ("spacer", include("noerd::components.forms.spacer")),
        ("phone", include("noerd::components.forms.phone")),
        ("email", include("noerd::components.forms.email")),
        ("select", include("noerd::components.forms.input-select")),
        ("richText", include("themes::default.rich-text")),
        ("image", include("themes::default.image")),
        ("icon", include("themes::default.icon")),
    ];

    RwLock::new(types.into_iter().map(|(name, kind)| (name.to_owned(), kind)).collect())
});

pub fn get(field_type: &str) -> Option<FieldType> {
    TYPES.read().ok()?.get(field_type).cloned()
}

/// A field type rendered by the screen $target (`stageProgress` → `crm::stage-progress`).
pub fn register_screen(field_type: &str, target: &'static str, props: impl Fn(&Value, &Cx, &Value) -> Map<String, Value> + Send + Sync + 'static) {
    if let Ok(mut types) = TYPES.write() {
        types.insert(field_type.to_owned(), FieldType::Screen { target, props: Arc::new(props) });
    }
}

/// The title of the record $id of a relation, read in the tenant.
pub type TitleFn = Arc<dyn Fn(Option<i64>, Value) -> BoxFuture<'static, laravel::Result<String>> + Send + Sync>;

/// A relation type (`accountRelation`): the list it picks from, the detail
/// it opens and how a record's title reads.
#[derive(Clone)]
pub struct Relation {
    pub list: &'static str,
    pub detail: Option<&'static str>,
    pub detail_route: Option<&'static str>,
    pub select_event: Option<&'static str>,
    pub title: TitleFn,
}

impl Relation {
    pub fn new<F, Fut>(list: &'static str, title: F) -> Self
    where
        F: Fn(Option<i64>, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<String>> + Send + 'static,
    {
        Self { list, detail: None, detail_route: None, select_event: None, title: Arc::new(move |tenant, id| Box::pin(title(tenant, id))) }
    }

    pub fn detail(mut self, detail: &'static str) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn route(mut self, route: &'static str) -> Self {
        self.detail_route = Some(route);
        self
    }

    pub fn select_event(mut self, event: &'static str) -> Self {
        self.select_event = Some(event);
        self
    }

    fn detail_component(&self) -> Option<String> {
        self.detail.map(str::to_owned).or_else(|| paired_detail(self.list))
    }

    fn event(&self) -> Option<String> {
        self.select_event.map(str::to_owned).or_else(|| select_event(self.list))
    }
}

static RELATIONS: LazyLock<RwLock<HashMap<String, Relation>>> = LazyLock::new(Default::default);

/// Register the relation type $field_type: a field of that type picks a record
/// of $relation's list.
pub fn register_relation(field_type: &'static str, relation: Relation) {
    if let Ok(mut relations) = RELATIONS.write() {
        relations.insert(field_type.to_owned(), relation);
    }

    register_screen(field_type, "noerd::noerd-relation-field", move |field, host, model_id| {
        let name = field.get("name").and_then(Value::as_str).unwrap_or_default();
        let mut props = object(json!({
            "relationType": field_type,
            "fieldName": name,
            "label": field.get("label").cloned().unwrap_or(json!("")),
            "value": crate::presenter::data_get(host.get("detailData"), name.strip_prefix("detailData.").unwrap_or(name)),
            "required": field.get("required").cloned().unwrap_or(json!(false)),
            "readonly": field.get("readonly").cloned().unwrap_or(json!(false)),
            "helpText": field.get("helpText").cloned().unwrap_or(json!("")),
            "modelId": model_id,
            "owner": host.id,
            "errorMessages": host.errors.get(name).cloned().unwrap_or(json!([])),
        }));
        if let Some(number) = field.get("number") {
            props.insert("number".to_owned(), number.clone());
        }
        props.insert("theme".to_owned(), field.get("theme").cloned().unwrap_or(json!("default")));
        props
    });
}

pub fn relation(field_type: &str) -> Option<Relation> {
    RELATIONS.read().ok()?.get(field_type).cloned()
}

/// The relation type of a foreign key column: `customer_id` → `customerRelation`.
pub fn relation_for_column(column: &str) -> Option<(String, Relation)> {
    let base = column.strip_suffix("_id")?;
    let field_type = format!("{}Relation", camel(base));

    relation(&field_type).map(|relation| (field_type, relation))
}

/// `crm::accounts-list` → `account`.
fn list_entity(list: &str) -> Option<String> {
    let bare = list.rsplit("::").next().unwrap_or(list).rsplit('.').next().unwrap_or(list);
    bare.strip_suffix("-list").map(singular)
}

/// `crm::accounts-list` → `crm::account-detail`.
pub fn paired_detail(list: &str) -> Option<String> {
    let entity = list_entity(list)?;
    let prefix = list.rsplit_once("::").map(|(prefix, _)| format!("{prefix}::")).unwrap_or_default();

    Some(format!("{prefix}{entity}-detail"))
}

/// `crm::accounts-list` → `accountSelected`.
pub fn select_event(list: &str) -> Option<String> {
    list_entity(list).map(|entity| format!("{}Selected", camel(&entity)))
}

/// `crm::account-page` / `crm::account-detail` → `crm::accounts-list`.
pub fn paired_list(component: &str) -> String {
    let (prefix, bare) = component.rsplit_once("::").map(|(prefix, bare)| (format!("{prefix}::"), bare)).unwrap_or((String::new(), component));
    if bare.ends_with("-list") {
        return component.to_owned();
    }
    let entity = bare.strip_suffix("-page").or_else(|| bare.strip_suffix("-detail")).unwrap_or(bare);

    format!("{prefix}{}-list", plural(entity))
}

pub fn camel(text: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for (index, ch) in text.chars().enumerate() {
        if ch == '_' || ch == '-' || ch == ' ' {
            upper = index > 0;
        } else if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn singular(word: &str) -> String {
    let (head, last) = word.rsplit_once('-').map(|(head, last)| (format!("{head}-"), last)).unwrap_or((String::new(), word));
    let single = if let Some(stem) = last.strip_suffix("ies") {
        format!("{stem}y")
    } else if last.ends_with("sses") || last.ends_with("ches") || last.ends_with("shes") || last.ends_with("xes") {
        last[..last.len() - 2].to_owned()
    } else if let Some(stem) = last.strip_suffix('s').filter(|_| !last.ends_with("ss")) {
        stem.to_owned()
    } else {
        last.to_owned()
    };

    format!("{head}{single}")
}

fn plural(word: &str) -> String {
    let (head, last) = word.rsplit_once('-').map(|(head, last)| (format!("{head}-"), last)).unwrap_or((String::new(), word));
    let many = if last.ends_with('y') && !last.ends_with("ay") && !last.ends_with("ey") && !last.ends_with("oy") {
        format!("{}ies", &last[..last.len() - 1])
    } else if last.ends_with('s') || last.ends_with("ch") || last.ends_with("sh") || last.ends_with('x') {
        format!("{last}es")
    } else {
        format!("{last}s")
    };

    format!("{head}{many}")
}

/// `noerd::noerd-relation-field`: the field that shows a related record's
/// title and picks another one from the relation's list.
pub(crate) struct RelationField;

impl RelationField {
    fn relation(cx: &Cx) -> Option<Relation> {
        relation(&cx.string("relationType"))
    }

    fn selection_context(cx: &Cx) -> String {
        let field = cx.string("fieldName");
        match cx.get("owner").as_str() {
            Some(owner) if !owner.is_empty() => format!("{field}@{owner}"),
            _ => field,
        }
    }

    async fn resolve_title(cx: &mut Cx) -> laravel::Result<()> {
        let value = cx.get("value").clone();
        let title = match Self::relation(cx) {
            Some(relation) if !value.is_null() && value.as_str() != Some("") => (relation.title)(cx.tenant_id, value).await?,
            _ => String::new(),
        };

        cx.set("displayTitle", title);
        Ok(())
    }

    fn sync(cx: &mut Cx, field: &str, value: Value, title: Value) {
        let owner = cx.get("owner").clone();
        cx.dispatch("setFieldValue", json!({ "field": field, "value": value, "relationTitle": title, "owner": owner }));
    }
}

impl Screen for RelationField {
    fn writable(&self) -> Vec<&'static str> {
        vec!["value", "displayTitle", "errorMessages"]
    }

    fn listeners(&self, _cx: &Cx) -> Vec<String> {
        vec!["noerdRelationSelected".to_owned()]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let relation_type = cx.param_string("relationType").unwrap_or_default();
        let Some(relation) = relation(&relation_type) else {
            return Err(crate::error(500, format!("Relation field type [{relation_type}] is not registered.")));
        };
        let param = |key: &str, default: Value| cx.param(key).cloned().unwrap_or(default);

        cx.state = object(json!({
            "relationType": relation_type,
            "listComponent": relation.list,
            "detailComponent": relation.detail_component(),
            "detailRoute": relation.detail_route,
            "selectEvent": relation.event(),
            "fieldName": param("fieldName", json!("")),
            "label": param("label", json!("")),
            "value": param("value", Value::Null),
            "required": screens::as_bool(&param("required", json!(false))),
            "readonly": screens::as_bool(&param("readonly", json!(false))),
            "helpText": param("helpText", json!("")),
            "modelId": param("modelId", Value::Null),
            "number": param("number", Value::Null),
            "theme": param("theme", json!("default")),
            "displayTitle": "",
            "owner": param("owner", Value::Null),
            "errorMessages": param("errorMessages", json!([])),
        }));

        Self::resolve_title(cx).await
    }

    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        match method {
            "noerdRelationSelected" => {
                let first = params.first().cloned().unwrap_or(Value::Null);
                let (value, context) = match &first {
                    Value::Object(map) => (map.get("value").or_else(|| map.get("id")).cloned().unwrap_or(Value::Null), map.get("context").cloned()),
                    Value::Array(list) => (list.first().cloned().unwrap_or(Value::Null), list.get(1).cloned()),
                    other => (other.clone(), params.get(1).cloned()),
                };
                let context = context.as_ref().and_then(Value::as_str).map(str::to_owned);

                if cx.bool("readonly") || context.as_deref() != Some(Self::selection_context(cx).as_str()) {
                    return Ok(());
                }

                cx.set("value", value.clone());
                Self::resolve_title(cx).await?;
                let field = cx.string("fieldName");
                let title = cx.get("displayTitle").clone();
                Self::sync(cx, &field, value.clone(), title);

                if let Some(event) = Self::relation(cx).and_then(|relation| relation.event()) {
                    cx.dispatch(event, json!([value, field]));
                }
                Ok(())
            }
            "clear" => {
                if cx.bool("readonly") {
                    return Ok(());
                }
                cx.set("value", Value::Null);
                cx.set("displayTitle", "");
                let field = cx.string("fieldName");
                Self::sync(cx, &field, Value::Null, json!(""));
                Ok(())
            }
            "openDetail" => {
                let value = cx.get("value").clone();
                let Some(relation) = Self::relation(cx) else {
                    return Ok(());
                };
                if value.is_null() || value.as_str() == Some("") {
                    return Ok(());
                }
                crate::modal::dispatch(cx, relation.detail_route, relation.detail_component().as_deref(), json!({ "modelId": value }));
                Ok(())
            }
            "$refresh" => Ok(()),
            other => Err(crate::error(404, format!("Unknown screen action [{other}]."))),
        }
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let theme = cx.string("theme");

        Ok(json!({
            "template": crate::theme::resolve_element("relation-field", &theme).unwrap_or_else(|| "themes::default.relation-field".to_owned()),
            "selectionContext": Self::selection_context(cx),
            "numberedRowField": {
                "name": cx.get("fieldName"),
                "label": cx.get("label"),
                "required": cx.get("required"),
                "number": cx.get("number"),
                "helpText": cx.get("helpText"),
            },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_derives_component_names() {
        assert_eq!(paired_detail("crm::accounts-list").as_deref(), Some("crm::account-detail"));
        assert_eq!(paired_detail("crm::opportunities-list").as_deref(), Some("crm::opportunity-detail"));
        assert_eq!(select_event("crm::sales-processes-list").as_deref(), Some("salesProcessSelected"));
        assert_eq!(paired_list("crm::account-page"), "crm::accounts-list");
        assert_eq!(paired_list("party::party-address-detail"), "party::party-addresses-list");
        assert_eq!(paired_list("crm::opportunity-detail"), "crm::opportunities-list");
        assert_eq!(camel("product_group"), "productGroup");
    }
}
