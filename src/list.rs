//! The list screen: a YAML list config (`lists/{name}.yml`) over a resource
//! (PHP `NoerdList` + `NoerdListPresentation`).

use std::sync::Arc;

use rand::Rng;
use rand::distr::Alphanumeric;
use serde_json::{Map, Value, json};

use crate::format;
use crate::presenter::{data_get, map_value};
use crate::resource::{ListQuery, Resource, SharedResource};
use crate::screens::{self, BoxFuture, Cx, Screen, as_int, object, scalar_string};

const PER_PAGE_OPTIONS: [u64; 5] = [10, 25, 50, 100, 200];
const MAX_PER_PAGE: u64 = 200;

/// How a list opens its records.
#[derive(Clone, Default)]
pub struct ListOptions {
    /// The page route of the record detail, shown as a modal (`customer.detail`).
    pub detail_route: Option<&'static str>,
    /// The detail screen a row opens when no route is registered.
    pub detail_component: Option<&'static str>,
    /// Mount arguments the list hands to the resource as constraints (`customerId`).
    pub relations: Vec<&'static str>,
    /// Relations taken from the session when the list was opened without
    /// them: (relation, session key) — the record a detail screen remembered.
    pub session_relations: Vec<(&'static str, &'static str)>,
    /// The bus event a picker dispatches with the chosen id.
    pub select_event: Option<&'static str>,
    /// Whether `detailRoute` / `detailComponent` are state roots (screens
    /// that declare them as properties).
    pub expose_detail: bool,
}

/// A header filter (`ListFilter`): a picklist or a date range over a column.
#[derive(Clone, Debug)]
pub struct ListFilter {
    pub label: String,
    pub column: String,
    /// `picklist`, or a date kind (`date`, `dateRange`).
    pub kind: String,
    pub options: Vec<(String, String)>,
    pub default: Option<String>,
}

/// What a module's list adds to the generic list.
pub trait ListHooks: Send + Sync + 'static {
    /// Extra state roots, placed before `perPage` (`impersonationNotice`).
    fn state(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        Map::new()
    }

    fn writable(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// State roots the page URL carries besides the list's own (`collectionKey` as `key`).
    fn url_bindings(&self) -> Map<String, Value> {
        Map::new()
    }

    fn listeners(&self, cx: &Cx) -> Vec<String> {
        let _ = cx;
        Vec::new()
    }

    /// Run the action $method; `false` leaves it to the generic list.
    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        let _ = (cx, method, params);
        Box::pin(async { Ok(false) })
    }

    /// The header filters of the list.
    fn filters<'a>(&'a self, cx: &'a Cx) -> BoxFuture<'a, laravel::Result<Vec<ListFilter>>> {
        let _ = cx;
        Box::pin(async { Ok(Vec::new()) })
    }

    /// The summary row: values keyed by column field.
    fn summary<'a>(&'a self, cx: &'a Cx, query: &'a ListQuery) -> BoxFuture<'a, laravel::Result<Option<Map<String, Value>>>> {
        let _ = (cx, query);
        Box::pin(async { Ok(None) })
    }

    /// Add to (or override) the presented `list`.
    fn present<'a>(&'a self, cx: &'a mut Cx, list: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, list);
        Box::pin(async { Ok(()) })
    }

    /// The YAML config of the list (`lists/{name}.yml` by default).
    fn config(&self, cx: &Cx, name: &str) -> Value {
        let _ = cx;
        crate::app_config::list(name)
    }
}

pub struct NoListHooks;

impl ListHooks for NoListHooks {}

/// Register the list screen $name over $resource.
pub fn register(name: &'static str, resource: impl Resource, options: ListOptions) {
    register_with(name, Arc::new(resource), options, NoListHooks);
}

/// Register the list screen $name with the module hooks $hooks.
pub fn register_with(name: &'static str, resource: SharedResource, options: ListOptions, hooks: impl ListHooks) {
    screens::register(name, ListScreen { name, resource, options, hooks: Arc::new(hooks) });
}

struct ListScreen<H: ListHooks> {
    name: &'static str,
    resource: SharedResource,
    options: ListOptions,
    hooks: Arc<H>,
}

/// `field => options` of every select with YAML-listed options of a detail layout.
fn picklist_options(layout: &Value) -> Map<String, Value> {
    fn walk(fields: Option<&Value>, out: &mut Map<String, Value>) {
        for field in fields.and_then(Value::as_array).into_iter().flatten() {
            if field.get("fields").is_some() {
                walk(field.get("fields"), out);
                continue;
            }
            let Some(name) = field.get("name").and_then(Value::as_str) else { continue };
            if field.get("type").and_then(Value::as_str) == Some("select")
                && let Some(options) = field.get("options").filter(|options| options.as_array().is_some_and(|options| !options.is_empty()))
            {
                out.insert(name.strip_prefix("detailData.").unwrap_or(name).to_owned(), options.clone());
            }
        }
    }
    let mut out = Map::new();
    walk(layout.get("fields"), &mut out);
    out
}

/// The setup collection fields of a detail layout: field → (collection, display field, value field).
fn collection_fields(layout: &Value) -> Vec<(String, String, String, Option<String>)> {
    fn walk(fields: Option<&Value>, out: &mut Vec<(String, String, String, Option<String>)>) {
        for field in fields.and_then(Value::as_array).into_iter().flatten() {
            if field.get("fields").is_some() {
                walk(field.get("fields"), out);
                continue;
            }
            let text = |key: &str| field.get(key).and_then(Value::as_str).map(str::to_owned);
            if text("type").as_deref() == Some("setupCollectionSelect")
                && let (Some(name), Some(key)) = (text("name"), text("collectionKey"))
            {
                let name = name.strip_prefix("detailData.").unwrap_or(&name).to_owned();
                out.push((name, key, text("displayField").unwrap_or_else(|| "name".to_owned()), text("valueField")));
            }
        }
    }
    let mut out = Vec::new();
    walk(layout.get("fields"), &mut out);
    out
}

/// A method name from YAML: identifier characters only.
fn identifier(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect()
}

/// The text of an untyped cell value (`ListCellFormatter::text`).
pub fn cell_text(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".to_owned(),
        Value::Array(items) => items
            .iter()
            .filter(|item| !matches!(item, Value::Null | Value::Array(_) | Value::Object(_) | Value::Bool(false)) && item.as_str() != Some(""))
            .map(scalar_string)
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(map) => map.values().filter(|item| item.is_string() || item.is_number()).map(scalar_string).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(", "),
        other => scalar_string(other),
    }
}

/// Whether a raw column value reads as true (`1`, `"1"`, `"true"`, `"yes"`).
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number == 1.0),
        Value::String(text) => matches!(text.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        _ => false,
    }
}

fn badge_with_text(value: &Value) -> Value {
    match value {
        Value::Object(map) => json!({
            "badge": cell_text(map.get("badge").unwrap_or(&Value::Null)),
            "variant": map.get("variant").and_then(Value::as_str).unwrap_or("primary"),
            "text": cell_text(map.get("text").unwrap_or(&Value::Null)),
        }),
        other => json!({ "badge": "", "variant": "primary", "text": cell_text(other) }),
    }
}

fn colored_text(value: &Value) -> Value {
    let styled = value.is_object();
    let get = |key: &str| if styled { value.get(key).cloned().unwrap_or(Value::Null) } else if key == "text" { value.clone() } else { Value::Null };
    json!({
        "text": cell_text(&get("text")),
        "class": get("class").as_str().unwrap_or_default(),
        "prefix": cell_text(&get("prefix")),
        "prefixClass": get("prefixClass").as_str().unwrap_or_default(),
        "icon": get("icon").as_str().filter(|icon| !icon.is_empty()),
        "iconClass": get("iconClass").as_str().unwrap_or("text-gray-500"),
        "styled": styled,
    })
}

fn preview(value: &Value) -> Value {
    let value = match value {
        Value::String(url) => json!({ "url": url }),
        other => other.clone(),
    };
    let text = |key: &str| value.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
    let (url, icon) = (text("url"), text("icon"));
    if url.is_none() && icon.is_none() {
        return Value::Null;
    }
    json!({
        "url": url,
        "icon": icon,
        "class": text("class").unwrap_or_else(|| "bg-gray-100 text-gray-500".to_owned()),
        "label": text("label").unwrap_or_default(),
    })
}

/// The label of $value among a column's options (rows or a value → label map).
fn badge_label(value: &Value, options: &Value) -> String {
    let text = cell_text(value);
    let found = match options {
        Value::Array(rows) => rows.iter().find_map(|option| match option {
            Value::Object(row) => (row.get("value").map(scalar_string).as_deref() == Some(text.as_str()))
                .then(|| cell_text(row.get("label").or(row.get("value")).unwrap_or(&Value::Null))),
            _ => None,
        }),
        Value::Object(map) => map.get(&text).map(cell_text),
        _ => None,
    };
    found.unwrap_or(text)
}

/// The display text of $value for a column (`ListCellFormatter::format`).
pub fn format_cell(cx: &Cx, value: &Value, column: &Value) -> String {
    let locale = format::locale(cx);
    match column.get("type").and_then(Value::as_str).unwrap_or("text") {
        "currency" => match format::numeric(value) {
            Some(amount) => format::currency(amount, "EUR", &locale),
            None => cell_text(value),
        },
        "date" => format::date(value, &locale),
        "datetime" => format::date_time(value, &locale),
        "time" => format::time(value, &locale),
        "number" => match format::numeric(value) {
            Some(number) => format::number(number, 2, &locale),
            None => cell_text(value),
        },
        "bool" => crate::i18n::translate(cx, if truthy(value) { "Yes" } else { "No" }),
        "boolCheck" => if truthy(value) { crate::i18n::translate(cx, "Yes") } else { String::new() },
        "badge" => crate::i18n::translate(cx, &badge_label(value, column.get("options").unwrap_or(&Value::Null))),
        "badgeWithText" => {
            let badge = badge_with_text(value);
            [badge["badge"].as_str().unwrap_or_default(), badge["text"].as_str().unwrap_or_default()].iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ")
        }
        "coloredText" => {
            let colored = colored_text(value);
            [colored["prefix"].as_str().unwrap_or_default().trim(), colored["text"].as_str().unwrap_or_default()].iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ")
        }
        "preview" => preview(value).get("url").and_then(Value::as_str).unwrap_or_default().to_owned(),
        _ => cell_text(value),
    }
}

impl<H: ListHooks> ListScreen<H> {
    /// The detail whose select options label the list's picklist columns: the
    /// detail the rows open when it is one, else the one paired by name.
    fn paired_detail(&self) -> Option<String> {
        match self.options.detail_component {
            Some(detail) if detail.ends_with("-detail") => Some(detail.to_owned()),
            _ => crate::fields::paired_detail(self.name),
        }
    }

    fn config(&self, cx: &Cx) -> Value {
        let mut config = self.hooks.config(cx, self.name);
        let picklists = self.paired_detail().map(|detail| picklist_options(&crate::app_config::detail(&detail))).unwrap_or_default();
        // A column without a type takes the one of its resource field, numbers aligned right.
        if let Some(Value::Array(columns)) = config.get_mut("columns") {
            for column in columns.iter_mut().filter(|column| column.is_object()) {
                // A column mirroring a detail picklist shows the option labels as badges.
                if let Some(options) = column.get("field").and_then(Value::as_str).and_then(|field| picklists.get(field))
                    && column.get("options").is_none()
                    && column.get("type").is_none_or(|kind| kind == "text")
                    && column.get("method").is_none()
                {
                    column["type"] = json!("badge");
                    column["options"] = options.clone();
                }
                if column.get("type").is_none()
                    && let Some(kind) = column.get("field").and_then(Value::as_str).and_then(|field| self.resource.column_type(field))
                {
                    column["type"] = json!(kind);
                }
                if column.get("align").is_none() && matches!(column.get("type").and_then(Value::as_str), Some("number" | "currency")) {
                    column["align"] = json!("right");
                }
            }
        }
        config
    }

    fn columns(config: &Value) -> Vec<Value> {
        config.get("columns").and_then(Value::as_array).map(|columns| columns.iter().filter(|column| column.is_object()).cloned().collect()).unwrap_or_default()
    }

    fn sort_key(&self) -> String {
        format!("listSort.{}", self.name)
    }

    fn not_sortable(&self, config: &Value) -> Vec<String> {
        let allowed = self.resource.columns();
        let mut fields: Vec<String> = config.get("notSortableColumns").and_then(Value::as_array).into_iter().flatten().map(scalar_string).collect();
        for column in Self::columns(config) {
            let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
            if !allowed.contains(&field) || column.get("type").and_then(Value::as_str) == Some("preview") {
                fields.push(field.to_owned());
            }
        }
        fields
    }

    fn is_sortable(field: &str, not_sortable: &[String]) -> bool {
        field != "action" && !field.contains('.') && !not_sortable.iter().any(|blocked| blocked == field)
    }

    fn filterable(&self, config: &Value) -> Vec<String> {
        let allowed = self.resource.filter_columns();
        Self::columns(config)
            .iter()
            .filter_map(|column| column.get("field").and_then(Value::as_str))
            .filter(|field| *field != "action" && allowed.contains(field))
            .map(str::to_owned)
            .collect()
    }

    fn relations(&self, cx: &Cx) -> Map<String, Value> {
        let mut relations = Map::new();

        if let Some(Value::Object(given)) = cx.param("relations") {
            relations.extend(given.clone());
        }

        for key in &self.options.relations {
            if let Some(value) = cx.param(key).or_else(|| cx.state.get(*key)).filter(|value| !value.is_null()) {
                relations.insert((*key).to_owned(), value.clone());
            }
        }

        for (relation, session_key) in &self.options.session_relations {
            if !relations.contains_key(*relation)
                && let Some(value) = cx.session.get::<Value>(session_key)
            {
                relations.insert((*relation).to_owned(), value);
            }
        }

        relations
    }

    fn query(&self, cx: &Cx) -> ListQuery {
        let per_page = cx.int("perPage").unwrap_or(50).clamp(1, MAX_PER_PAGE as i64) as u64;
        let per_page = if cx.bool("minimal") { cx.int("minimalLimit").unwrap_or(5).max(1) as u64 } else { per_page };
        let filters = cx
            .get("listFilters")
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, value)| !value.is_null() && value.as_str() != Some(""))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();

        ListQuery {
            tenant_id: cx.tenant_id,
            search: cx.string("search"),
            sort_field: cx.string("sortField"),
            sort_asc: cx.bool("sortAsc"),
            page: if cx.bool("minimal") { 1 } else { cx.int("currentPage").unwrap_or(1).max(1) as u64 },
            per_page,
            column_filters: cx.get("listColumnFilters").as_object().cloned().unwrap_or_default(),
            relations: self.relations(cx),
            filters,
            actor: cx.user.as_ref().map(|user| user.id),
            locale: crate::i18n::locale(&cx.session),
        }
    }

    fn open_record(&self, cx: &mut Cx, id: Value) {
        if cx.string("listActionMethod") == "selectAction" {
            return self.select(cx, id);
        }
        if id.is_null() && self.options.detail_route.is_none() && self.options.detail_component.is_none() {
            return;
        }

        let mut arguments = Map::new();
        arguments.insert("modelId".to_owned(), id);
        let relations = self.relations(cx);
        if !relations.is_empty() {
            arguments.insert("relations".to_owned(), Value::Object(relations));
        }

        let route = self.options.detail_route.filter(|route| screens::route(route).is_some());
        crate::modal::dispatch(cx, route, if route.is_none() { self.options.detail_component } else { None }, Value::Object(arguments));
    }

    fn select(&self, cx: &mut Cx, id: Value) {
        let context = cx.string("context");
        let id = id.as_str().and_then(|text| text.parse::<i64>().ok()).map_or(id.clone(), Value::from);

        cx.dispatch("noerdRelationSelected", json!([id, context]));
        if let Some(event) = self.options.select_event {
            cx.dispatch(event, json!([id, context]));
        }
        cx.dispatch("closeTopModal", json!([]));
    }

    fn sort_by(&self, cx: &mut Cx, field: String) {
        let config = self.config(cx);
        let listed = Self::columns(&config).iter().any(|column| column.get("field").and_then(Value::as_str) == Some(field.as_str()));

        if !listed || !Self::is_sortable(&field, &self.not_sortable(&config)) {
            return;
        }

        let asc = if cx.string("sortField") == field { !cx.bool("sortAsc") } else { true };
        cx.set("sortField", &field);
        cx.set("sortAsc", asc);
        self.remember_sort(cx);
    }

    fn remember_sort(&self, cx: &Cx) {
        cx.session.put(&self.sort_key(), json!({ "field": cx.string("sortField"), "asc": cx.bool("sortAsc") }));
    }

    fn page_url(&self, cx: &Cx, page: u64) -> String {
        let mut query = Map::new();
        if !cx.string("search").is_empty() {
            query.insert("search".to_owned(), json!(cx.string("search")));
        }
        query.insert("page".to_owned(), json!(page));

        cx.url(&format!("{}?{}", cx.path, screens::build_query(&query)))
    }

    async fn visible_ids(&self, cx: &Cx) -> laravel::Result<Vec<Value>> {
        let page = self.resource.list(self.query(cx)).await?;
        Ok(page.rows.iter().filter_map(|row| row.get("id")).map(|id| as_int(id).map_or(id.clone(), Value::from)).collect())
    }

    async fn delete_selected(&self, cx: &mut Cx) -> laravel::Result<()> {
        let declared = self.config(cx).get("bulkActions").and_then(Value::as_array).into_iter().flatten().any(|action| action.get("action").and_then(Value::as_str) == Some("deleteSelected"));
        if !declared {
            return Ok(());
        }

        let mut refused = Vec::new();
        for id in cx.get("selectedRecordIds").as_array().cloned().unwrap_or_default() {
            let Some(number) = as_int(&id) else { continue };
            if let Some(reason) = self.resource.delete(cx.tenant_id, number).await? {
                refused.push(id);
                cx.error("delete", reason);
            }
        }
        cx.set("selectedRecordIds", refused);
        cx.dispatch(format!("refreshList-{}", self.name), json!([]));
        Ok(())
    }

    fn present_column_filter(cx: &Cx, column: &Value, value: &str) -> Value {
        let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
        let options: Vec<Value> = column
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|option| match option {
                Value::Object(row) => json!({
                    "value": scalar_string(row.get("value").unwrap_or(&Value::Null)),
                    "label": crate::i18n::translate(cx, &scalar_string(row.get("label").or(row.get("value")).unwrap_or(&Value::Null))),
                }),
                other => json!({ "value": scalar_string(other), "label": crate::i18n::translate(cx, &scalar_string(other)) }),
            })
            .collect();

        let emptiness = match value.trim() {
            "=" | "empty" => json!("empty"),
            "!=" | "!empty" | "notempty" => json!("notEmpty"),
            _ => Value::Null,
        };

        json!({
            "kind": if matches!(kind, "bool" | "boolCheck") { "bool" } else if options.is_empty() { "text" } else { "options" },
            "value": value,
            "active": !value.is_empty(),
            "emptiness": emptiness,
            "options": options,
            "placeholder": crate::i18n::translate(cx, match kind {
                "number" | "currency" => "e.g. >0 or <=10",
                "date" | "datetime" => "e.g. >=2026-01-01",
                _ => "e.g. =value or text",
            }),
        })
    }

    fn present_target(config: &Value, arguments: Map<String, Value>) -> Option<Value> {
        let text = |key: &str| config.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
        let route = text("modalRoute").filter(|route| screens::route(route).is_some());
        let component = text("modalComponent");
        if let Some(route) = route {
            return Some(json!({ "kind": "route", "route": route, "component": component, "arguments": map_value(arguments) }));
        }
        component.map(|component| json!({ "kind": "component", "component": component, "arguments": map_value(arguments) }))
    }

    fn declares_modal(config: &Value) -> bool {
        config.get("modalRoute").is_some() || config.get("modalComponent").is_some()
    }

    fn present_header_action(cx: &Cx, action: &Value, index: Option<usize>) -> Option<Value> {
        let arguments = action.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
        let target = match Self::present_target(action, arguments) {
            Some(target) => target,
            None => {
                let method = identifier(action.get("action").and_then(Value::as_str).unwrap_or_default());
                if method.is_empty() {
                    return None;
                }
                json!({ "kind": "method", "method": method, "params": [null, []] })
            }
        };

        Some(json!({
            "index": index,
            "label": crate::i18n::translate(cx, action.get("label").and_then(Value::as_str).unwrap_or_default()),
            "heroicon": action.get("heroicon").cloned().unwrap_or(Value::Null),
            "target": target,
        }))
    }

    fn present_row_actions(cx: &Cx, actions: Option<&Value>, id: &str) -> Value {
        let Some(Value::Array(actions)) = actions.filter(|actions| actions.as_array().is_some_and(|actions| !actions.is_empty())) else {
            return Value::Null;
        };

        let presented: Vec<Value> = actions
            .iter()
            .filter(|action| action.is_object())
            .filter_map(|action| {
                let target = Self::present_target(action, object(json!({ "modelId": id })));
                if Self::declares_modal(action) && target.is_none() {
                    return None;
                }
                Some(json!({
                    "label": crate::i18n::translate(cx, action.get("label").and_then(Value::as_str).unwrap_or_default()),
                    "heroicon": action.get("heroicon").cloned().unwrap_or(Value::Null),
                    "target": target.unwrap_or_else(|| json!({
                        "kind": "method",
                        "method": identifier(action.get("action").and_then(Value::as_str).unwrap_or_default()),
                        "params": [id],
                    })),
                    "confirm": action.get("confirm").and_then(Value::as_str).map(|confirm| crate::i18n::translate(cx, confirm)),
                }))
            })
            .collect();

        json!(presented)
    }

    fn present_cell(cx: &Cx, column: &Value, row: &Value, id: &str) -> Value {
        let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
        let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
        let value = data_get(row, field);
        let action = column.get("action").and_then(Value::as_str).map(identifier).filter(|action| !action.is_empty()).unwrap_or_else(|| "openListRow".to_owned());

        if field == "action" {
            return json!({ "kind": "rowActions", "actions": Self::present_row_actions(cx, column.get("actions"), id) });
        }
        if matches!(field, "selectAction" | "deleteAction" | "secondAction") {
            return json!({ "kind": field, "action": action, "label": crate::i18n::translate(cx, column.get("label").and_then(Value::as_str).unwrap_or_default()) });
        }

        let mut cell = object(json!({ "kind": kind, "action": action }));
        match kind {
            "bool" | "boolCheck" => {
                cell.insert("truthy".to_owned(), json!(truthy(&value)));
            }
            "date" | "datetime" => {
                let text = if cell_text(&value).is_empty() { String::new() } else { format_cell(cx, &value, column) };
                cell.insert("text".to_owned(), json!(text));
            }
            "number" | "currency" | "badge" | "relationBadge" | "customAttribute" => {
                cell.insert("text".to_owned(), json!(format_cell(cx, &value, column)));
            }
            "checkbox" => {
                let applicable = row.as_object().is_some_and(|row| row.contains_key(field));
                let model = format!(
                    "{}.{id}{}",
                    column.get("wireModel").and_then(Value::as_str).unwrap_or_default(),
                    column.get("wireModelField").and_then(Value::as_str).map(|field| format!(".{field}")).unwrap_or_default()
                );
                cell.insert("applicable".to_owned(), json!(applicable));
                cell.insert("model".to_owned(), json!(model));
                cell.insert("live".to_owned(), json!(column.get("live").and_then(Value::as_bool).unwrap_or(false)));
            }
            "badgeWithText" => {
                cell.insert("badgeWithText".to_owned(), badge_with_text(&value));
            }
            "relationLink" => {
                let relation_id = data_get(row, column.get("idField").and_then(Value::as_str).unwrap_or("id"));
                let param = column.get("idParam").and_then(Value::as_str).unwrap_or("modelId");
                cell.insert("text".to_owned(), json!(cell_text(&value)));
                let mut arguments = Map::new();
                arguments.insert(param.to_owned(), relation_id);
                cell.insert("target".to_owned(), Self::present_target(column, arguments).unwrap_or(Value::Null));
            }
            "preview" => {
                cell.insert("preview".to_owned(), preview(&value));
            }
            "coloredText" => {
                cell.insert("coloredText".to_owned(), colored_text(&value));
                if let Some(method) = column.get("wireClick").and_then(Value::as_str) {
                    let param = data_get(row, column.get("wireClickField").and_then(Value::as_str).unwrap_or("id"));
                    cell.insert("click".to_owned(), json!({ "method": identifier(method), "param": param }));
                }
            }
            _ => {
                cell.insert("kind".to_owned(), json!("text"));
                cell.insert("inputType".to_owned(), json!(if matches!(kind, "text" | "email" | "tel" | "url") { kind } else { "text" }));
                cell.insert("text".to_owned(), json!(cell_text(&value)));
            }
        }

        Value::Object(cell)
    }

    fn present_pagination(&self, cx: &Cx, query: &ListQuery, total: u64, count: usize) -> Value {
        let locale = format::locale(cx);
        let offset = (query.page - 1) * query.per_page;
        let last_page = total.div_ceil(query.per_page).max(1);
        let current = query.page;
        let (from, to) = if count == 0 { (Value::Null, Value::Null) } else { (json!(offset + 1), json!(offset + count as u64)) };

        let mut links = vec![json!({
            "url": (current > 1).then(|| self.page_url(cx, current - 1)),
            "label": "« Previous",
            "page": (current > 1).then_some(current - 1),
            "active": false,
        })];
        for number in pages_window(current, last_page) {
            match number {
                Some(number) => links.push(json!({ "url": self.page_url(cx, number), "label": number.to_string(), "page": number, "active": number == current })),
                None => links.push(json!({ "url": null, "label": "...", "page": null, "active": false })),
            }
        }
        links.push(json!({
            "url": (current < last_page).then(|| self.page_url(cx, current + 1)),
            "label": "Next »",
            "page": (current < last_page).then_some(current + 1),
            "active": false,
        }));

        let number = |value: &Value| format::number(value.as_f64().unwrap_or(0.0), 0, &locale);
        let summary = crate::i18n::translate(cx, ":from-:to of :total")
            .replace(":from", &number(&from))
            .replace(":total", &number(&json!(total)))
            .replace(":to", &number(&to));

        json!({
            "pageName": "page",
            "currentPage": current,
            "lastPage": last_page,
            "perPage": query.per_page,
            "total": total,
            "count": count,
            "from": from,
            "to": to,
            "onFirstPage": current <= 1,
            "hasMorePages": current < last_page,
            "summary": summary,
            "links": links,
            "perPageOptions": PER_PAGE_OPTIONS,
        })
    }

    fn present_bulk_actions(cx: &Cx, config: &Value) -> Vec<Value> {
        config
            .get("bulkActions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|action| action.is_object())
            .filter_map(|action| {
                let resource_action = action.get("resourceAction").and_then(Value::as_str).filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                let (method, params) = match resource_action {
                    Some(name) => ("runResourceBulkAction".to_owned(), json!([name])),
                    None => (identifier(action.get("action").and_then(Value::as_str).unwrap_or_default()), json!([])),
                };
                if method.is_empty() {
                    return None;
                }
                Some(json!({
                    "label": crate::i18n::translate(cx, action.get("label").and_then(Value::as_str).unwrap_or_default()),
                    "variant": action.get("style").and_then(Value::as_str).filter(|style| !style.is_empty()).unwrap_or("primary"),
                    "heroicon": action.get("heroicon").cloned().unwrap_or(Value::Null),
                    "method": method,
                    "params": params,
                    "confirm": action.get("confirm").and_then(Value::as_str).filter(|confirm| !confirm.is_empty()).map(|confirm| crate::i18n::translate(cx, confirm)),
                }))
            })
            .collect()
    }

    fn present_summary(cx: &Cx, columns: &[Value], config: &Value, summary: Option<Map<String, Value>>) -> Value {
        let Some(summary) = summary.filter(|summary| !summary.is_empty()) else {
            return Value::Null;
        };
        if config.get("showSummary").and_then(Value::as_bool) == Some(false) {
            return Value::Null;
        }

        json!(columns
            .iter()
            .map(|column| {
                let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
                let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
                let text = summary.get(field).filter(|value| !value.is_null()).map(|value| {
                    let mut column = column.clone();
                    if !matches!(kind, "currency" | "number") && format::numeric(value).is_some() {
                        column["type"] = json!("number");
                    }
                    format_cell(cx, value, &column)
                });
                json!({
                    "text": text,
                    "alignRight": column.get("align").and_then(Value::as_str) == Some("right") || matches!(kind, "currency" | "number"),
                })
            })
            .collect::<Vec<_>>())
    }

    fn present_grid_cards(cx: &Cx, columns: &[Value], rows: &[Value]) -> Vec<Value> {
        rows.iter()
            .enumerate()
            .map(|(position, row)| {
                let mut cells = Vec::new();
                let mut picture = Value::Null;
                for column in columns {
                    let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
                    if field == "action" {
                        continue;
                    }
                    if column.get("type").and_then(Value::as_str) == Some("preview") {
                        if picture.is_null() {
                            picture = preview(&data_get(row, field));
                        }
                        continue;
                    }
                    let text = format_cell(cx, &data_get(row, field), column);
                    if !text.is_empty() {
                        cells.push(json!({ "text": text, "isBadge": matches!(column.get("type").and_then(Value::as_str), Some("badge" | "relationBadge")) }));
                    }
                }
                let id = cell_text(&data_get(row, "id"));
                json!({ "key": if id.is_empty() { position.to_string() } else { id.clone() }, "position": position, "id": id, "preview": picture, "cells": cells })
            })
            .collect()
    }

    fn present_minimal(&self, cx: &Cx, columns: &[Value], rows: &[Value], total: u64) -> Value {
        let wanted: Vec<String> = cx.get("minimalColumns").as_array().into_iter().flatten().map(scalar_string).collect();
        let table: Vec<Value> = if wanted.is_empty() {
            columns.to_vec()
        } else {
            wanted.iter().filter_map(|field| columns.iter().find(|column| column.get("field").and_then(Value::as_str) == Some(field.as_str())).cloned()).collect()
        };

        let presented_rows: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(position, row)| {
                let cells: Vec<Value> = table
                    .iter()
                    .map(|column| {
                        let value = data_get(row, column.get("field").and_then(Value::as_str).unwrap_or_default());
                        let mut cell = object(json!({
                            "text": format_cell(cx, &value, column),
                            "isBadge": matches!(column.get("type").and_then(Value::as_str), Some("badge" | "relationBadge")),
                        }));
                        if column.get("type").and_then(Value::as_str) == Some("preview") {
                            cell.insert("preview".to_owned(), preview(&value));
                        }
                        Value::Object(cell)
                    })
                    .collect();
                json!({ "position": position, "cells": cells })
            })
            .collect();

        let route = cx.get("showMoreRoute").as_str().filter(|route| screens::route(route).is_some()).map(str::to_owned);
        let component = cx.get("showMoreComponent").clone();
        let has_more = total > rows.len() as u64;
        let show_more = (has_more && (route.is_some() || !component.is_null())).then(|| {
            json!({ "route": route, "component": component, "arguments": cx.get("showMoreArguments").as_object().cloned().unwrap_or_default() })
        });

        json!({
            "columns": table.iter().map(|column| json!({
                "label": crate::i18n::translate(cx, column.get("label").and_then(Value::as_str).unwrap_or_default()),
                "align": column.get("align").and_then(Value::as_str).unwrap_or("left"),
            })).collect::<Vec<_>>(),
            "rows": presented_rows,
            "showMore": show_more,
        })
    }

    async fn present_header(&self, cx: &Cx, config: &Value, total: u64, filters: &[ListFilter]) -> Value {
        let is_picker = cx.bool("returnsSelection");
        let search = config.get("disableSearch").and_then(Value::as_bool) != Some(true);
        let actions: Vec<(usize, Value)> = if is_picker {
            Vec::new()
        } else {
            config
                .get("actions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
                .filter(|(_, action)| {
                    let opens = Self::present_target(action, Map::new()).is_some();
                    opens || (!Self::declares_modal(action) && action.get("action").and_then(Value::as_str).is_some_and(|method| !method.is_empty()))
                })
                .map(|(index, action)| (index, action.clone()))
                .collect()
        };

        let present = |secondary: bool| -> Vec<Value> {
            actions
                .iter()
                .filter(|(_, action)| (action.get("style").and_then(Value::as_str) == Some("secondary")) == secondary)
                .filter_map(|(index, action)| {
                    let shortcut = action.get("shortcut").and_then(Value::as_str).map(str::to_owned).or_else(|| (*index == 0).then(|| "n".to_owned()));
                    let mut presented = Self::present_header_action(cx, action, Some(*index))?;
                    presented["shortcut"] = shortcut.map(|key| json!({ "shortcut": key, "badge": key })).unwrap_or(Value::Null);
                    Some(presented)
                })
                .collect()
        };
        let (primary, secondary) = (present(false), present(true));

        let selected = cx.get("listFilters").as_object().cloned().unwrap_or_default();
        let header_filters: Vec<Value> = filters
            .iter()
            .map(|filter| {
                let value = selected.get(&filter.column).map(scalar_string).unwrap_or_default();
                let is_date = filter.kind != "picklist";
                let label = filter.options.iter().find(|(key, _)| *key == value).map(|(_, label)| label.clone());
                json!({
                    "label": filter.label,
                    "column": filter.column,
                    "kind": if is_date { "date" } else { "picklist" },
                    "value": value,
                    "options": filter.options.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>(),
                    "valueLabel": if value.is_empty() { String::new() } else { label.clone().unwrap_or_else(|| value.clone()) },
                    "isCustomDate": is_date && !value.is_empty() && label.is_none(),
                })
            })
            .collect();

        let chips: Vec<Value> = cx
            .get("listColumnFilters")
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, value)| value.as_str().is_some_and(|text| !text.trim().is_empty()))
            .map(|(field, value)| {
                let label = Self::columns(config)
                    .iter()
                    .find(|column| column.get("field").and_then(Value::as_str) == Some(field.as_str()))
                    .and_then(|column| column.get("label").and_then(Value::as_str))
                    .map(|label| crate::i18n::translate(cx, label))
                    .unwrap_or_else(|| field.clone());
                json!({ "field": field, "label": label, "value": value })
            })
            .collect();

        let has_filters = !header_filters.is_empty() || !chips.is_empty();
        let has_collapsible = search || !secondary.is_empty();
        let views = Value::Array(Vec::new());

        json!({
            "total": total,
            "totalFormatted": format::number(total as f64, 0, &format::locale(cx)),
            "views": views,
            "search": search.then(|| json!({ "shortcut": "s", "badge": "s" })),
            "csv": cx.bool("enableCsvExport"),
            "secondary": secondary,
            "primary": primary.clone(),
            "registry": [],
            "filters": header_filters,
            "chips": chips.clone(),
            "hasClearAll": selected.values().any(|value| !value.is_null() && value.as_str() != Some("") && value != &json!(false)) || chips.len() > 1,
            "hasFilters": has_filters,
            "hasFilterRow": search || has_filters,
            "hasCollapsibleControls": has_collapsible,
            "hasControls": has_collapsible || !primary.is_empty(),
        })
    }
}

/// The page numbers of the pagination links, `None` for a gap (Laravel's
/// `UrlWindow`: all pages up to 13, else both ends and the current window).
fn pages_window(current: u64, last: u64) -> Vec<Option<u64>> {
    if last <= 13 {
        return (1..=last).map(Some).collect();
    }
    let mut pages: Vec<Option<u64>> = Vec::new();
    if current <= 7 {
        pages.extend((1..=10).map(Some));
        pages.push(None);
        pages.extend((last - 1..=last).map(Some));
    } else if current > last - 7 {
        pages.extend([Some(1), Some(2), None]);
        pages.extend((last - 9..=last).map(Some));
    } else {
        pages.extend([Some(1), Some(2), None]);
        pages.extend((current - 3..=current + 3).map(Some));
        pages.push(None);
        pages.extend((last - 1..=last).map(Some));
    }
    pages
}

impl<H: ListHooks> Screen for ListScreen<H> {
    fn writable(&self) -> Vec<&'static str> {
        let mut writable = self.hooks.writable();
        writable.extend([
            "perPage",
            "search",
            "sortField",
            "sortAsc",
            "listViewParam",
            "filter",
            "listFilters",
            "listColumnFilters",
            "selectedRecordIds",
            "minimalColumns",
            "showMoreArguments",
            "currentPage",
            "paginators",
        ]);
        writable
    }

    fn url_bindings(&self) -> Map<String, Value> {
        let mut bindings = object(json!({
            "search": { "as": "search", "keep": false, "except": "" },
            "listViewParam": { "as": "view", "keep": false, "except": null },
            "filter": { "as": "filter", "keep": false, "except": null },
            "listColumnFilters": { "as": "cf", "keep": false, "except": null },
            "currentPage": { "as": "page", "keep": false, "except": 1 },
        }));
        bindings.extend(self.hooks.url_bindings());
        bindings
    }

    fn listeners(&self, cx: &Cx) -> Vec<String> {
        let mut listeners = self.hooks.listeners(cx);
        listeners.push(format!("refreshList-{}", self.name));
        listeners
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let list_id: String = rand::rng().sample_iter(&Alphanumeric).take(16).map(char::from).collect();
        let config = self.config(cx);
        let remembered = cx.session.get::<Value>(&self.sort_key()).unwrap_or(Value::Null);
        let default_sort = config.get("defaultSort");
        let sort_field = remembered
            .get("field")
            .and_then(Value::as_str)
            .or_else(|| default_sort.and_then(|sort| sort.get("field")).and_then(Value::as_str))
            .unwrap_or("id")
            .to_owned();
        let sort_asc = remembered
            .get("asc")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| default_sort.and_then(|sort| sort.get("direction")).and_then(Value::as_str).is_some_and(|direction| direction.eq_ignore_ascii_case("asc")));

        let text = |cx: &Cx, key: &str| cx.param_string(key).unwrap_or_default();
        let flag = |cx: &Cx, key: &str| cx.param(key).is_some_and(screens::as_bool);

        let mut filters = Map::new();
        let session_filters = cx.session.get::<Map<String, Value>>(crate::detail::PRESELECT).unwrap_or_default();
        for filter in self.hooks.filters(cx).await? {
            let value = session_filters.get(&filter.column).cloned().or_else(|| filter.default.clone().map(Value::from)).unwrap_or(Value::Null);
            filters.insert(filter.column, value);
        }

        let mut state = Map::new();
        if self.options.expose_detail {
            state.insert("detailRoute".to_owned(), json!(self.options.detail_route));
            state.insert("detailComponent".to_owned(), json!(self.options.detail_component));
        }
        state.extend(self.hooks.state(cx));
        state.extend(object(json!({
            "perPage": 50,
            "search": text(cx, "search"),
            "sortField": sort_field,
            "sortAsc": sort_asc,
            "listActionMethod": cx.param_string("listActionMethod").unwrap_or_else(|| "listAction".to_owned()),
            "listView": null,
            "listViewApp": null,
            "listViewParam": cx.param_string("view"),
            "listId": list_id,
            "filter": cx.param("filter").cloned().unwrap_or(Value::Null),
            "listFilters": map_value(filters),
            "listColumnFilters": cx.param("cf").cloned().unwrap_or(json!([])),
            "context": text(cx, "context"),
            "compact": flag(cx, "compact"),
            "multiSelect": flag(cx, "multiSelect"),
            "selectedRecordIds": cx.param("selectedRecordIds").cloned().unwrap_or(json!([])),
            "showLineNumbers": flag(cx, "showLineNumbers"),
            "returnsSelection": flag(cx, "returnsSelection"),
            "minimal": flag(cx, "minimal"),
            "minimalColumns": cx.param("minimalColumns").cloned().unwrap_or(json!([])),
            "minimalLimit": cx.param_int("minimalLimit").unwrap_or(5),
            "showMoreComponent": cx.param("showMoreComponent").cloned().unwrap_or(Value::Null),
            "showMoreRoute": cx.param("showMoreRoute").cloned().unwrap_or(Value::Null),
            "showMoreArguments": cx.param("showMoreArguments").cloned().unwrap_or(json!([])),
            "enableCsvExport": flag(cx, "enableCsvExport"),
            "disableModal": flag(cx, "disableModal"),
            "currentPage": cx.param_int("page").unwrap_or(1).max(1),
            "paginators": [],
        })));
        for key in &self.options.relations {
            if let Some(value) = cx.param(key).cloned() {
                state.entry((*key).to_owned()).or_insert(value);
            }
        }
        cx.state = state;

        Ok(())
    }

    async fn updated(&self, cx: &mut Cx, root: &str) -> laravel::Result<()> {
        match root {
            "search" | "listColumnFilters" | "filter" | "listFilters" => cx.set("currentPage", 1),
            "perPage" => {
                let per_page = cx.int("perPage").unwrap_or(50).clamp(1, MAX_PER_PAGE as i64);
                cx.set("perPage", per_page);
                cx.set("currentPage", 1);
            }
            "sortField" | "sortAsc" => self.remember_sort(cx),
            _ => {}
        }

        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        if self.hooks.call(cx, method, &params).await? {
            return Ok(());
        }

        let first = params.first().cloned().unwrap_or(Value::Null);

        match method {
            "openListRow" | "listAction" | "findListAction" => {
                let method = identifier(&cx.string("listActionMethod"));
                if !matches!(method.as_str(), "listAction" | "selectAction" | "") && self.hooks.call(cx, &method, &params).await? {
                    return Ok(());
                }
                self.open_record(cx, first)
            }
            "selectAction" => self.select(cx, first),
            "sortBy" => self.sort_by(cx, scalar_string(&first)),
            "setSortDirection" => {
                cx.set("sortAsc", screens::as_bool(&first));
                self.remember_sort(cx);
            }
            "switchListView" => cx.set("listViewParam", scalar_string(&first)),
            "setColumnFilter" => {
                let mut filters = cx.get("listColumnFilters").as_object().cloned().unwrap_or_default();
                let value = params.get(1).cloned().unwrap_or(Value::Null);
                if scalar_string(&value).trim().is_empty() {
                    filters.remove(&scalar_string(&first));
                } else {
                    filters.insert(scalar_string(&first), value);
                }
                cx.set("listColumnFilters", map_value(filters));
                cx.set("currentPage", 1);
            }
            "clearColumnFilter" => {
                let mut filters = cx.get("listColumnFilters").as_object().cloned().unwrap_or_default();
                filters.remove(&scalar_string(&first));
                cx.set("listColumnFilters", map_value(filters));
                cx.set("currentPage", 1);
            }
            "storeActiveListFilters" => {
                let mut stored = cx.session.get::<Map<String, Value>>(crate::detail::PRESELECT).unwrap_or_default();
                stored.extend(cx.get("listFilters").as_object().cloned().unwrap_or_default());
                cx.session.put(crate::detail::PRESELECT, stored);
                cx.set("currentPage", 1);
            }
            "clearAllListFilters" => {
                let mut filters = Map::new();
                for filter in self.hooks.filters(cx).await? {
                    if filter.default.is_some() {
                        filters.insert(filter.column, json!(""));
                    }
                }
                let mut stored = cx.session.get::<Map<String, Value>>(crate::detail::PRESELECT).unwrap_or_default();
                for key in cx.get("listFilters").as_object().into_iter().flatten().map(|(key, _)| key.clone()).collect::<Vec<_>>() {
                    stored.remove(&key);
                }
                stored.extend(filters.clone());
                cx.session.put(crate::detail::PRESELECT, stored);
                cx.set("listFilters", map_value(filters));
                cx.set("listColumnFilters", json!([]));
                cx.set("filter", Value::Null);
                cx.set("search", "");
                cx.set("currentPage", 1);
            }
            "toggleRecordSelection" => {
                let mut selected = cx.get("selectedRecordIds").as_array().cloned().unwrap_or_default();
                let id = as_int(&first).map_or(first.clone(), Value::from);
                match selected.iter().position(|selected| scalar_string(selected) == scalar_string(&id)) {
                    Some(at) => {
                        selected.remove(at);
                    }
                    None => selected.push(id),
                }
                cx.set("selectedRecordIds", selected);
            }
            "toggleSelectAllVisible" => {
                let ids = self.visible_ids(cx).await?;
                if ids.is_empty() {
                    return Ok(());
                }
                let mut selected = cx.get("selectedRecordIds").as_array().cloned().unwrap_or_default();
                let key = |value: &Value| scalar_string(value);
                let all = ids.iter().all(|id| selected.iter().any(|selected| key(selected) == key(id)));
                if all {
                    selected.retain(|selected| !ids.iter().any(|id| key(id) == key(selected)));
                } else {
                    for id in ids {
                        if !selected.iter().any(|selected| key(selected) == key(&id)) {
                            selected.push(id);
                        }
                    }
                }
                cx.set("selectedRecordIds", selected);
            }
            "confirmRecordSelection" => {
                let ids = cx.get("selectedRecordIds").clone();
                let context = cx.get("context").clone();
                cx.dispatch("recordsSelected", json!({ "ids": ids, "context": context }));
                cx.dispatch("closeTopModal", json!([]));
            }
            "deleteSelected" => self.delete_selected(cx).await?,
            "nextPage" => {
                let page = cx.int("currentPage").unwrap_or(1) + 1;
                cx.set("currentPage", page);
            }
            "previousPage" => {
                let page = (cx.int("currentPage").unwrap_or(1) - 1).max(1);
                cx.set("currentPage", page);
            }
            "gotoPage" | "setPage" => cx.set("currentPage", as_int(&first).unwrap_or(1).max(1)),
            event if event == format!("refreshList-{}", self.name) => {}
            other => return Err(crate::error(404, format!("Unknown screen action [{other}]."))),
        }

        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let mut config = self.config(cx);
        // A column mirroring a setup collection select of the detail shows the entry names as badges.
        let collections = self.paired_detail().map(|detail| collection_fields(&crate::app_config::detail(&detail))).unwrap_or_default();
        if !collections.is_empty()
            && let Some(Value::Array(columns)) = config.get_mut("columns")
        {
            for column in columns.iter_mut().filter(|column| column.get("type").is_none() && column.get("options").is_none() && column.get("method").is_none()) {
                let field = column.get("field").and_then(Value::as_str).unwrap_or_default().to_owned();
                if let Some((_, key, display, value)) = collections.iter().find(|(name, ..)| *name == field) {
                    let options = crate::setup::select_options(cx, key, display, value.as_deref()).await?;
                    column["type"] = json!("badge");
                    column["options"] = crate::presenter::option_list(options);
                }
            }
        }
        let columns = Self::columns(&config);
        let query = self.query(cx);
        let page = self.resource.list(query.clone()).await?;
        let rows: Vec<Value> = page.rows.into_iter().map(Value::Object).collect();
        let compact = cx.bool("compact");
        let minimal = cx.bool("minimal");

        let mut list = object(json!({
            "listId": cx.get("listId"),
            "disableModal": cx.bool("disableModal"),
            "objectAccessDenied": false,
            "compact": compact,
            "tabsTopPadding": !compact && !minimal,
        }));

        if minimal {
            list.insert("mode".to_owned(), json!("minimal"));
            list.insert("minimal".to_owned(), self.present_minimal(cx, &columns, &rows, page.total));
            self.hooks.present(cx, &mut list).await?;
            return Ok(json!({ "list": list }));
        }

        let grid = config.get("displayMode").and_then(Value::as_str) == Some("grid");
        let not_sortable = self.not_sortable(&config);
        let filterable = if compact { Vec::new() } else { self.filterable(&config) };
        let column_filters = query.column_filters.clone();
        let total_weight: f64 = columns.iter().map(|column| column.get("width").and_then(Value::as_f64).unwrap_or(1.0)).sum::<f64>();
        let total_weight = if total_weight == 0.0 { 1.0 } else { total_weight };

        let presented_columns: Vec<Value> = columns
            .iter()
            .map(|column| {
                let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
                let width = column.get("width").and_then(Value::as_f64).unwrap_or(1.0) / total_weight * 100.0;
                let value = column_filters.get(field).map(scalar_string).unwrap_or_default();
                json!({
                    "field": field,
                    "label": crate::i18n::translate(cx, column.get("label").and_then(Value::as_str).unwrap_or_default()),
                    "type": column.get("type").and_then(Value::as_str).unwrap_or("text"),
                    "align": column.get("align").and_then(Value::as_str).unwrap_or("left"),
                    "widthPercent": round2(width),
                    "minWidth": column.get("minWidth").cloned().unwrap_or(Value::Null),
                    "sortable": Self::is_sortable(field, &not_sortable),
                    "translatable": column.get("translatable").and_then(Value::as_bool).unwrap_or(false),
                    "filter": if filterable.iter().any(|allowed| allowed == field) { Self::present_column_filter(cx, column, &value) } else { Value::Null },
                })
            })
            .collect();

        let presented_rows: Vec<Value> = if grid {
            Self::present_grid_cards(cx, &columns, &rows)
        } else {
            rows.iter()
                .enumerate()
                .map(|(position, row)| {
                    let id = cell_text(&data_get(row, "id"));
                    let cells: Vec<Value> = columns.iter().map(|column| Self::present_cell(cx, column, row, &id)).collect();
                    json!({ "key": if id.is_empty() { position.to_string() } else { id.clone() }, "position": position, "id": id, "cells": cells })
                })
                .collect()
        };

        let multi_select = !compact && (cx.bool("multiSelect") || cx.bool("returnsSelection") || config.get("multiSelect").and_then(Value::as_bool) == Some(true));
        let empty_action = config.get("actions").and_then(Value::as_array).and_then(|actions| actions.first()).and_then(|action| Self::present_header_action(cx, action, None));
        let filters = self.hooks.filters(cx).await?;
        let header = if compact { Value::Null } else { self.present_header(cx, &config, page.total, &filters).await };
        let summary = if grid { Value::Null } else { Self::present_summary(cx, &columns, &config, self.hooks.summary(cx, &query).await?) };

        let grid_controls = grid.then(|| {
            let classes = match config.get("gridColumns").and_then(Value::as_i64).unwrap_or(4) {
                1 => "grid-cols-1",
                2 => "grid-cols-1 sm:grid-cols-2",
                3 => "grid-cols-1 sm:grid-cols-2 lg:grid-cols-3",
                5 => "grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-5",
                6 => "grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6",
                _ => "grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4",
            };
            let mut grid_filters = Vec::new();
            let mut sort_columns = Vec::new();
            if !compact {
                for column in &columns {
                    let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
                    let label = crate::i18n::translate(cx, column.get("label").and_then(Value::as_str).unwrap_or(field));
                    if field != "action" && filterable.iter().any(|allowed| allowed == field) {
                        let value = column_filters.get(field).map(scalar_string).unwrap_or_default();
                        grid_filters.push(json!({ "field": field, "label": label, "filter": Self::present_column_filter(cx, column, &value) }));
                    }
                    if Self::is_sortable(field, &not_sortable) {
                        sort_columns.push(json!({ "field": field, "label": label }));
                    }
                }
            }
            json!({ "class": classes, "filters": grid_filters, "sortColumns": sort_columns })
        });

        list.extend(object(json!({
            "mode": if grid { "grid" } else { "table" },
            "title": crate::i18n::translate(cx, config.get("title").and_then(Value::as_str).unwrap_or_default()),
            "description": config.get("description").and_then(Value::as_str).filter(|text| !text.is_empty()).map(|text| crate::i18n::translate(cx, text)),
            "sortField": query.sort_field,
            "sortAsc": query.sort_asc,
            "columns": presented_columns,
            "rows": presented_rows,
            "rowCount": rows.len(),
            "emptyAction": empty_action,
            "multiSelect": multi_select,
            "returnsSelection": cx.bool("returnsSelection"),
            "showLineNumbers": cx.bool("showLineNumbers") || config.get("showLineNumbers").and_then(Value::as_bool) == Some(true),
            "bulkActions": if multi_select { Self::present_bulk_actions(cx, &config) } else { Vec::new() },
            "pagination": self.present_pagination(cx, &query, page.total, rows.len()),
            "summary": summary,
            "header": header,
            "grid": grid_controls,
        })));

        self.hooks.present(cx, &mut list).await?;
        Ok(json!({ "list": list }))
    }
}

fn round2(value: f64) -> Value {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 { json!(rounded as i64) } else { json!(rounded) }
}
