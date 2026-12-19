//! The `list` prop of a resource's list page (PHP `ListPresenter`).

use std::sync::Arc;

use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, Builder};
use serde_json::{Map, Value, json};

use crate::cells::{self, Formatting};
use crate::ctx::Ctx;
use crate::link::{self, data_get};
use crate::resources::call::{Call, ResourceContext};
use crate::resources::layout::{self, ListGroup};
use crate::resources::{self, Operation, Resource, ResourceError, gateway};

pub const DEFAULT_PER_PAGE: i64 = 50;
pub const MAX_PER_PAGE: i64 = 200;
const PER_PAGE_OPTIONS: [i64; 5] = [10, 25, 50, 100, 200];
const ACTION_COLUMN: &str = "action";
pub const LIST_STATE: [&str; 6] = ["search", "sort", "direction", "view", "cf", "filter"];

/// How a list is shown: inside a form, as a picker, its route and fixed scope.
#[derive(Clone, Default)]
pub struct ListOptions {
    pub embedded: bool,
    pub exportable: bool,
    pub route: Option<String>,
    pub scope: Map<String, Value>,
    pub values: Map<String, Value>,
}

/// What a list request resolved to (PHP `ListPresenter::state()`).
pub struct ListState {
    pub resource: Arc<dyn Resource>,
    pub call: Call,
    pub config: Value,
    pub columns: Vec<Value>,
    pub views: Vec<(String, String)>,
    pub view: String,
    pub select: bool,
    pub select_many: bool,
    pub embedded: bool,
    pub sortable: Vec<String>,
    pub sort_field: Option<String>,
    pub sort_asc: bool,
    pub filter_types: Map<String, Value>,
    pub column_filters: Map<String, Value>,
    pub per_page: i64,
    pub header_filters: Vec<Map<String, Value>>,
    pub input: Map<String, Value>,
    pub scope: Map<String, Value>,
}

fn query_text<'a>(query: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    query.get(key).and_then(Value::as_str)
}

fn php_bool(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => matches!(text.to_lowercase().as_str(), "1" | "true" | "on" | "yes"),
        Some(Value::Number(number)) => number.as_f64() == Some(1.0),
        _ => false,
    }
}

fn is_filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        _ => true,
    }
}

/// The YAML of a list view as the screen shows it (PHP `ListPresenter::config()`).
pub async fn config(call: &Call, view: &str, query: &Map<String, Value>) -> Result<Value, ResourceError> {
    let base = call.list_config(Some(view))?.unwrap_or_else(|| json!({}));
    let mut config = call.resource.list_layout(call, base, query).await?;
    if let Some(columns) = config.get("columns").and_then(Value::as_array) {
        let kept: Vec<Value> = columns
            .iter()
            .filter(|column| column.get("field").and_then(Value::as_str).is_some_and(|field| field == ACTION_COLUMN || call.declares(field)))
            .cloned()
            .collect();
        config["columns"] = Value::Array(kept);
    }
    apply_auto_types(&mut config, &call.columns);
    strip_permissions(call, &mut config).await?;
    Ok(config)
}

/// PHP `ListColumnIntrospection::columnType()`.
pub fn column_type(column_type: &str) -> Option<&'static str> {
    let column_type = column_type.trim().to_lowercase();
    let squashed: String = column_type.chars().filter(|char| !char.is_whitespace()).collect();
    if squashed.starts_with("tinyint(1)") {
        return Some("bool");
    }
    let base = column_type.split([' ', '(']).next().unwrap_or_default();
    Some(match base {
        "tinyint" | "int" | "integer" | "bigint" | "mediumint" | "smallint" | "int2" | "int4" | "int8" | "decimal" | "numeric" | "float" | "float4" | "float8" | "double" | "real" => "number",
        "boolean" | "bool" => "bool",
        "date" => "date",
        "datetime" | "timestamp" | "timestamptz" => "datetime",
        "time" | "timetz" => "time",
        _ => return None,
    })
}

fn apply_auto_types(config: &mut Value, columns: &[resources::model::Column]) {
    let Some(listed) = config.get_mut("columns").and_then(Value::as_array_mut) else { return };
    for column in listed.iter_mut() {
        let Some(map) = column.as_object_mut() else { continue };
        if !map.contains_key("type")
            && let Some(field) = map.get("field").and_then(Value::as_str)
            && let Some(kind) = columns.iter().find(|candidate| candidate.name == field).and_then(|candidate| column_type(&candidate.column_type))
        {
            map.insert("type".into(), json!(kind));
        }
        if !map.contains_key("align") && matches!(map.get("type").and_then(Value::as_str).unwrap_or("text"), "number" | "currency") {
            map.insert("align".into(), json!("right"));
        }
    }
}

/// PHP `ListPermissions::strip()`.
async fn strip_permissions(call: &Call, config: &mut Value) -> laravel::Result<()> {
    let can_read = call.object_permitted(Operation::Get).await?;
    let can_create = call.object_permitted(Operation::Create).await?;
    let can_write = call.object_permitted(Operation::Update).await?;
    let can_delete = call.object_permitted(Operation::Delete).await?;
    let Some(map) = config.as_object_mut() else { return Ok(()) };
    if !can_read {
        map.remove("actions");
    } else if !can_create || !can_write {
        let kept: Vec<Value> = map
            .get("actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|action| {
                let is_create = action.get("route").is_some() && action.get("in").and_then(Value::as_str).unwrap_or("modal") == "modal";
                if is_create { can_create } else { can_write }
            })
            .cloned()
            .collect();
        if kept.is_empty() {
            map.remove("actions");
        } else {
            map.insert("actions".into(), Value::Array(kept));
        }
    }
    if layout::offers_bulk_delete(&Value::Object(map.clone())) && !(can_read && can_delete) {
        map.remove(layout::BULK_DELETE);
    }
    if let Some(Value::Array(actions)) = map.get_mut("bulkActions") {
        let may = can_read && can_write;
        actions.retain(|action| action.is_object() && may);
    }
    Ok(())
}

pub async fn state(ctx: &Ctx, resource: Arc<dyn Resource>, query: &Map<String, Value>, options: &ListOptions) -> Result<ListState, ResourceError> {
    let web = Call::new(resource.clone(), ResourceContext::screen(ctx)).await?;
    let select_many = query_text(query, "select") == Some("many");
    let select = select_many || php_bool(query.get("select"));
    let embedded = options.embedded;
    let offered = web.views();
    let views = if select { Vec::new() } else { offered.clone() };
    let view = match query_text(query, "view") {
        Some(view) if views.iter().any(|(key, _)| key == view) => view.to_owned(),
        _ => Call::default_view(&offered),
    };
    let mut config = config(&web, &view, query).await?;
    let scope: Map<String, Value> = options.scope.iter().filter(|(_, value)| is_filled(value)).map(|(key, value)| (key.clone(), value.clone())).collect();
    let declared_scopes = layout::scopes(&config);
    let mut scopes: Vec<Value> = config.get("scopes").and_then(Value::as_array).cloned().unwrap_or_default();
    for key in scope.keys() {
        if !declared_scopes.contains(key) {
            scopes.push(json!(key));
        }
    }
    if let Some(map) = config.as_object_mut() {
        map.insert("scopes".into(), Value::Array(scopes));
    }

    let call = Call::new(resource.clone(), ResourceContext::screen_list(ctx, config.clone())).await?;
    let columns: Vec<Value> = config.get("columns").and_then(Value::as_array).into_iter().flatten().filter(|column| column.is_object() && column.get("show") != Some(&Value::Bool(false))).cloned().collect();
    let sortable = call.sort_columns(None)?;
    let (sort_field, sort_asc) = match query_text(query, "sort") {
        Some(sort) if sortable.iter().any(|known| known == sort) => (Some(sort.to_owned()), query_text(query, "direction").unwrap_or("asc") != "desc"),
        _ => {
            let (field, direction) = layout::sorting_of(&config, Some(&sortable));
            (field, direction == "asc")
        }
    };
    let filter_types = if embedded { Map::new() } else { call.column_filter_types() };
    let column_filters = column_filters(query, &columns, &filter_types);
    let per_page = per_page(query);
    let header_filters = header_filters(&call, &config, query, &scope).await?;

    let mut filters = Map::new();
    for filter in header_filters.iter().filter(|filter| filter.get("applies") == Some(&Value::Bool(true))) {
        if let Some(field) = filter.get("field").and_then(Value::as_str) {
            filters.insert(field.to_owned(), filter.get("applied").cloned().unwrap_or(Value::Null));
        }
    }
    filters.extend(scope.clone());
    let mut input = Map::new();
    if let Some(search) = query_text(query, "search").filter(|search| !search.trim().is_empty()) {
        input.insert("search".into(), json!(search));
    }
    if let Some(sort) = &sort_field {
        input.insert("sort".into(), json!(sort));
    }
    input.insert("direction".into(), json!(if sort_asc { "asc" } else { "desc" }));
    let page = query.get("page").and_then(|page| crate::format::numeric(page)).map_or(1, |page| page as i64).max(1);
    input.insert("page".into(), json!(page));
    input.insert("per_page".into(), json!(per_page));
    if !filters.is_empty() {
        input.insert("filters".into(), Value::Object(filters));
    }
    if !column_filters.is_empty() {
        input.insert("column_filters".into(), Value::Object(column_filters.clone()));
    }

    Ok(ListState {
        resource,
        call,
        config,
        columns,
        views,
        view,
        select,
        select_many,
        embedded,
        sortable,
        sort_field,
        sort_asc,
        filter_types,
        column_filters,
        per_page,
        header_filters,
        input,
        scope,
    })
}

fn per_page(query: &Map<String, Value>) -> i64 {
    let per_page = query.get("per_page").and_then(|value| crate::format::numeric(value)).map_or(DEFAULT_PER_PAGE, |value| value as i64);
    if per_page < 1 { DEFAULT_PER_PAGE } else { per_page.min(MAX_PER_PAGE) }
}

fn column_filters(query: &Map<String, Value>, columns: &[Value], filter_types: &Map<String, Value>) -> Map<String, Value> {
    let shown: Vec<&str> = columns.iter().filter_map(|column| column.get("field").and_then(Value::as_str)).collect();
    let mut filters = Map::new();
    if let Some(Value::Object(given)) = query.get("cf") {
        for (field, expression) in given {
            if let Some(text) = expression.as_str()
                && !text.trim().is_empty()
                && shown.contains(&field.as_str())
                && filter_types.contains_key(field)
            {
                filters.insert(field.clone(), json!(text));
            }
        }
    }
    filters
}

/// The dropdown filters above the list (PHP `ListPresenter::headerFilters()`).
async fn header_filters(call: &Call, config: &Value, query: &Map<String, Value>, scope: &Map<String, Value>) -> Result<Vec<Map<String, Value>>, ResourceError> {
    let declared: Vec<&Value> = config.get("filters").and_then(Value::as_array).into_iter().flatten().filter(|filter| filter.is_object()).collect();
    if declared.is_empty() {
        return Ok(Vec::new());
    }
    crate::presenters::filters::present(call, &declared, query, scope).await
}

fn weight(column: &Value) -> f64 {
    match column.get("width").and_then(|width| crate::format::numeric(width)) {
        Some(width) => width,
        None if column.get("field").and_then(Value::as_str) == Some(ACTION_COLUMN) => 0.0,
        None => 1.0,
    }
}

fn round2(value: f64) -> Value {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 { json!(rounded as i64) } else { json!(rounded) }
}

fn no_titles(_field: &str, _value: &Value) -> Option<String> {
    None
}

/// The `list` prop (PHP `ListPresenter::present()`).
pub async fn present(ctx: &Ctx, resource: Arc<dyn Resource>, query: &Map<String, Value>, options: &ListOptions) -> Result<Value, ResourceError> {
    let state = state(ctx, resource.clone(), query, options).await?;
    let call = &state.call;
    let key = resource.key();
    let fields: Vec<String> = state.columns.iter().filter_map(|column| column.get("field").and_then(Value::as_str).map(str::to_owned)).collect();
    let (page, denied) = match gateway::rows(call, &state.input, None, &fields).await {
        Ok(page) => (page, false),
        Err(ResourceError::Forbidden(_)) => (gateway::Page::empty(state.per_page), true),
        Err(error) => return Err(error),
    };
    let rows = &page.rows;
    let scope = &state.scope;
    let route = options.route.as_deref().filter(|route| !route.is_empty());
    let open_record = state.config.get("openRecord");
    let target = match open_record {
        Some(Value::Bool(false)) => RowLink::None,
        Some(Value::Object(link)) if link.contains_key("route") || link.contains_key("url") => RowLink::Target(Value::Object(link.clone())),
        _ => record_link(&state.config, route),
    };
    let actions: Vec<Value> = if denied { Vec::new() } else { state.config.get("actions").and_then(Value::as_array).into_iter().flatten().filter(|action| action.is_object()).cloned().collect() };
    let as_page = opens_records_as_page(ctx, &state.config, state.embedded);
    let kinds = action_kinds(call);
    let recordless: Vec<ActionKind> = if denied { Vec::new() } else { kinds.iter().filter(|kind| !kind.record).cloned().collect() };
    let type_lookups = if denied { Vec::new() } else { call.offered_lookups(false).await? };
    let header_actions = header_actions(ctx, &actions, &options.values, as_page, route, scope, &recordless, &type_lookups);
    let bulk_actions = if denied || state.select { Vec::new() } else { bulk_actions(ctx, &state.config, route, scope, &options.values, &kinds) };
    let row_actions = if denied || state.select { Vec::new() } else { row_action_definitions(call, &state.columns, &kinds).await? };
    let export_url = if !denied && !state.select && options.exportable && let Some(route) = route {
        let mut arguments: Map<String, Value> = query.iter().filter(|(key, _)| LIST_STATE.contains(&key.as_str())).map(|(key, value)| (key.clone(), value.clone())).collect();
        arguments.extend(scope.clone());
        link::url(&format!("{route}.export"), &arguments)
    } else {
        None
    };
    let update = if denied || state.select { None } else { update_target(call, route).await? };
    let edits = update.as_ref().map_or_else(Map::new, |fields| editors(ctx, &state.columns, fields));
    let group = if denied { None } else { ListGroup::of(&state.config) };
    let total_weight = match state.columns.iter().map(weight).sum::<f64>() {
        weight if weight == 0.0 => 1.0,
        weight => weight,
    };
    let searchable = !link::truthy(state.config.get("disableSearch"));
    let formatting = crate::formatting::of(ctx).await?;

    let columns: Vec<Value> = state
        .columns
        .iter()
        .map(|column| {
            let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
            let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
            json!({
                "field": field,
                "label": ctx.t(&column.get("label").map(crate::routes::scalar).unwrap_or_default()),
                "type": kind,
                "align": column.get("align").and_then(Value::as_str).unwrap_or("left"),
                "widthPercent": round2(weight(column) / total_weight * 100.0),
                "sortable": state.sortable.iter().any(|known| known == field),
                "translatable": link::truthy(column.get("translatable")),
                "filter": if state.filter_types.contains_key(field) {
                    column_filter(ctx, kind, column.get("options").unwrap_or(&Value::Null), state.column_filters.get(field).and_then(Value::as_str).unwrap_or_default())
                } else {
                    Value::Null
                },
                "edit": edits.get(field).cloned().unwrap_or(Value::Null),
            })
        })
        .collect();

    let title_column = if state.select { crate::list_filter::title_column(call)? } else { None };
    let presented_rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(position, row)| {
            let id = cells::text(row.get("id").unwrap_or(&Value::Null));
            let menu = if row_actions.is_empty() { Vec::new() } else { row_actions_of(ctx, &row_actions, row, &id, route, scope) };
            let link = if state.select { Value::Null } else { opened_as(target.resolve(row, scope), as_page).unwrap_or(Value::Null) };
            let row_value = Value::Object(row.clone());
            json!({
                "key": if id.is_empty() { position.to_string() } else { id.clone() },
                "position": position,
                "id": id,
                "link": link,
                "values": if state.select { row_value.clone() } else { Value::Null },
                "title": if state.select { json!(picked_title(&formatting, &row_value, title_column.as_ref())) } else { Value::Null },
                "group": group.as_ref().map_or(Value::Null, |group| json!(ListGroup::key(data_get(&row_value, &group.field)))),
                "updateUrl": if edits.is_empty() || id.is_empty() { Value::Null } else { update_url(route, &id, scope) },
                "cells": state.columns.iter().map(|column| {
                    let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
                    if field == ACTION_COLUMN {
                        return json!({ "kind": "rowActions", "actions": menu });
                    }
                    let mut cell = cell(ctx, &formatting, column, &row_value, as_page);
                    if edits.contains_key(field) && let Some(map) = cell.as_object_mut() {
                        map.insert("value".into(), data_get(&row_value, field).cloned().unwrap_or(Value::Null));
                    }
                    cell
                }).collect::<Vec<_>>(),
            })
        })
        .collect();

    let groups = match &group {
        None => Vec::new(),
        Some(group) => groups(ctx, call, &formatting, group, &state, &columns, rows).await,
    };
    let mut summary_input = state.input.clone();
    for key in ["page", "per_page", "sort", "direction"] {
        summary_input.remove(key);
    }
    let summary = if denied { Value::Null } else { summary_row(ctx, call, &formatting, &state.config, &summary_input, &state.columns).await };

    let tools: Vec<Value> = Vec::new();
    let saved_filters = if denied || state.select || state.embedded || route.is_none() {
        Value::Null
    } else {
        crate::presenters::saved_filters::present(ctx, key, route.unwrap_or_default(), query, scope).await?
    };
    let mut header = header(ctx, &formatting, &state, &page, &header_actions, searchable, if denied { &[] } else { &state.header_filters }, export_url);
    header.insert("tools".into(), Value::Array(tools));
    header.insert("savedFilters".into(), saved_filters);

    let description = state.config.get("description").filter(|description| is_filled(description)).map_or(Value::Null, |description| json!(ctx.t(&crate::routes::scalar(description))));
    let display_mode = if state.config.get("displayMode").and_then(Value::as_str) == Some("grid") { "grid" } else { "table" };
    let grid_columns = state.config.get("gridColumns").and_then(|value| crate::format::numeric(value)).map_or(4, |value| value as i64).clamp(1, 6);

    Ok(json!({
        "listId": format!("{key}{}{}", if state.embedded { "-embedded" } else { "" }, if state.select { "-select" } else { "" }),
        "mode": "table",
        "disableModal": false,
        "objectAccessDenied": denied,
        "compact": false,
        "embedded": state.embedded,
        "select": state.select,
        "title": ctx.t(&state.config.get("title").map(crate::routes::scalar).unwrap_or_default()),
        "description": description,
        "sortField": state.sort_field.clone().unwrap_or_else(|| "id".to_owned()),
        "sortAsc": state.sort_asc,
        "search": state.input.get("search").and_then(Value::as_str).unwrap_or_default(),
        "view": state.view,
        "columns": columns,
        "rows": presented_rows,
        "groups": groups,
        "reorderUrl": match (&update, &group) {
            (Some(fields), None) => reorder_url(&state, fields, route),
            _ => Value::Null,
        },
        "rowCount": rows.len(),
        "multiSelect": !bulk_actions.is_empty() || (state.select_many && !denied),
        "returnsSelection": state.select_many && !denied,
        "showLineNumbers": link::truthy(state.config.get("showLineNumbers")),
        "displayMode": display_mode,
        "gridColumns": grid_columns,
        "bulkActions": bulk_actions,
        "pagination": pagination(ctx, &formatting, &page),
        "summary": summary,
        "header": header,
        "grid": Value::Null,
        "poll": poll_seconds(state.config.get("poll")),
    }))
}

/// The seconds of `poll:`, at least 5; `None` while the YAML names none.
pub fn poll_seconds(poll: Option<&Value>) -> Option<i64> {
    poll.and_then(Value::as_i64).filter(|seconds| *seconds > 0).map(|seconds| seconds.max(5))
}

/// How a picker calls the picked $row: its title column, else its name or title (PHP `ListPresenter::pickedTitle()`).
fn picked_title(formatting: &Formatting, row: &Value, title_column: Option<&Map<String, Value>>) -> Option<String> {
    let plain = |field: &str| Map::from_iter([("field".to_owned(), json!(field))]);
    title_column
        .filter(|column| column.get("field").is_some_and(Value::is_string))
        .cloned()
        .into_iter()
        .chain([plain("name"), plain("title")])
        .find_map(|mut column| {
            let value = data_get(row, column.get("field").and_then(Value::as_str).unwrap_or_default()).cloned().unwrap_or(Value::Null);
            if value.is_object() {
                column.insert("translatable".into(), json!(true));
            }
            let title = cells::format(&value, &column, formatting, &no_titles);
            Some(title.trim().to_owned()).filter(|title| !title.is_empty())
        })
}

/// The form fields the person may change from the list, by name; `None` without the permission or the form (PHP
/// `ListPresenter::updateTarget()`).
async fn update_target(call: &Call, route: Option<&str>) -> Result<Option<Map<String, Value>>, ResourceError> {
    let Some(route) = route else { return Ok(None) };
    if call.resource.detail_yaml().is_none()
        || !crate::routes::has(&format!("{route}.update"))
        || !crate::screen_access::opens(&format!("{route}.edit"))
        || !crate::resources::call::object_gate(&call.context, Operation::Update, &call.model.class).await?
    {
        return Ok(None);
    }
    let layout = call.detail_config();
    let fields = layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let writable = if link::truthy(layout.get("readOnly")) { Vec::new() } else { crate::presenters::detail::writable_fields(&fields) };
    let mut by_name = Map::new();
    layout::walk(&fields, &mut |field| {
        if let Some(name) = layout::field_name(field)
            && writable.iter().any(|known| known == name)
        {
            by_name.insert(name.to_owned(), field.clone());
        }
    });
    Ok(Some(by_name))
}

/// How an `editable: true` column is edited in its cell, read off the form field of the same name (PHP
/// `ListPresenter::editors()`).
fn editors(ctx: &Ctx, columns: &[Value], fields: &Map<String, Value>) -> Map<String, Value> {
    let mut editors = Map::new();
    for column in columns {
        let name = column.get("field").map(crate::routes::scalar).unwrap_or_default();
        let field = if column.get("editable") == Some(&Value::Bool(true)) { fields.get(&name) } else { None };
        let Some(field) = field else { continue };
        let field_type = field.get("type").map_or_else(|| "text".to_owned(), crate::routes::scalar);
        let kind = match field_type.as_str() {
            "" | "text" | "email" | "phone" | "tel" | "url" => "text",
            "number" | "currency" => "number",
            "date" => "date",
            "checkbox" => "checkbox",
            "select" | "picklist" => "select",
            _ => continue,
        };
        let rows = if kind == "select" { layout::option_rows(field) } else { None };
        let options: Vec<Value> = rows
            .as_ref()
            .map(layout::option_entries)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, option)| match option {
                Value::Object(option) => {
                    let value = option.get("value").map(crate::routes::scalar).unwrap_or_default();
                    let label = option.get("label").or(option.get("value")).map(crate::routes::scalar).unwrap_or_default();
                    json!({ "value": value, "label": ctx.t(&label) })
                }
                scalar => {
                    let text = crate::routes::scalar(&scalar);
                    json!({ "value": text, "label": ctx.t(&text) })
                }
            })
            .collect();
        let step = if kind == "number" {
            json!(field.get("step").map_or_else(|| if field_type == "currency" { "0.01".to_owned() } else { "any".to_owned() }, crate::routes::scalar))
        } else {
            Value::Null
        };
        editors.insert(name, json!({ "kind": kind, "options": options, "required": field.get("required") == Some(&Value::Bool(true)), "step": step }));
    }
    editors
}

fn update_url(route: Option<&str>, id: &str, scope: &Map<String, Value>) -> Value {
    let Some(route) = route else { return Value::Null };
    let mut arguments = Map::new();
    arguments.insert("modelId".into(), json!(id));
    arguments.extend(scope.clone());
    link::url(&format!("{route}.update"), &arguments).map_or(Value::Null, Value::String)
}

/// Where the rows are sorted by hand: only while the whole order is in view (PHP `ListPresenter::reorderUrl()`).
fn reorder_url(state: &ListState, fields: &Map<String, Value>, route: Option<&str>) -> Value {
    let Some(field) = state.config.get("reorder").and_then(Value::as_str) else { return Value::Null };
    let filters_beyond_scope = state.input.get("filters").and_then(Value::as_object).is_some_and(|filters| filters.keys().any(|key| !state.scope.contains_key(key)));
    let narrowed = state.input.contains_key("search") || state.input.contains_key("column_filters") || filters_beyond_scope;
    let Some(route) = route else { return Value::Null };
    if !fields.contains_key(field) || narrowed || state.sort_field.as_deref() != Some(field) || !state.sort_asc {
        return Value::Null;
    }
    link::url(&format!("{route}.reorder"), &state.scope).map_or(Value::Null, Value::String)
}

/// How a row opens its record.
enum RowLink {
    None,
    Route(String),
    Target(Value),
}

impl RowLink {
    fn resolve(&self, row: &Map<String, Value>, scope: &Map<String, Value>) -> Option<Value> {
        match self {
            Self::None => None,
            Self::Route(name) => {
                let id = row.get("id").filter(|id| !id.is_null())?;
                let mut arguments = Map::new();
                arguments.insert("modelId".into(), id.clone());
                arguments.extend(scope.clone());
                link::url(name, &arguments).map(|url| json!({ "url": url, "modal": true }))
            }
            Self::Target(target) => target_link(target, row),
        }
    }
}

fn record_link(config: &Value, route: Option<&str>) -> RowLink {
    let Some(route) = route else { return RowLink::None };
    let wanted = open_record_option(config, "as").unwrap_or_else(crate::config::open_records_as);
    let first = if wanted == "show" { "show" } else { "edit" };
    for page in [first, "edit", "show"] {
        let name = format!("{route}.{page}");
        if crate::routes::has(&name) && crate::screen_access::opens(&name) {
            return RowLink::Route(name);
        }
    }
    RowLink::None
}

fn open_record_option(config: &Value, key: &str) -> Option<String> {
    config.get("openRecord").and_then(|open| open.get(key)).and_then(Value::as_str).map(str::to_owned)
}

/// The link of `openRecord:` naming a route or URL (PHP `ListPresenter::targetLink()`).
pub fn target_link(target: &Value, row: &Map<String, Value>) -> Option<Value> {
    let values = Value::Object(row.clone());
    if target.get("url").and_then(Value::as_str).is_some() {
        let mut entry = target.clone();
        if entry.get("in").is_none() {
            entry["in"] = json!("modal");
        }
        let resolved = link::from_yaml(&entry, &values, "modal")?;
        return Some(json!({ "url": resolved["url"], "modal": resolved["modal"] }));
    }
    target.get("route").and_then(Value::as_str)?;
    let arguments = target.get("arguments").cloned().unwrap_or(Value::Null);
    if !arguments_resolve(&arguments, &values) {
        return None;
    }
    let mut entry = Map::new();
    for key in ["route", "in", "arguments"] {
        if let Some(value) = target.get(key) {
            entry.insert(key.into(), value.clone());
        }
    }
    let resolved = link::from_yaml(&Value::Object(entry), &values, "modal")?;
    resolved.get("url").and_then(Value::as_str)?;
    Some(json!({ "url": resolved["url"], "modal": resolved.get("modal").and_then(Value::as_bool).unwrap_or(false) }))
}

/// Whether every `$path` argument names a value.
fn arguments_resolve(arguments: &Value, values: &Value) -> bool {
    let resolved = link::arguments(arguments, values);
    arguments.as_object().into_iter().flatten().all(|(name, raw)| !raw.as_str().is_some_and(|raw| raw.starts_with('$')) || resolved.get(name).is_some_and(|value| !value.is_null() && value != &json!("")))
}

fn opens_records_as_page(ctx: &Ctx, config: &Value, embedded: bool) -> bool {
    if embedded || ctx.frame.is_some() {
        return false;
    }
    open_record_option(config, "in").unwrap_or_else(crate::config::open_records) == "page"
}

fn opened_as(link: Option<Value>, as_page: bool) -> Option<Value> {
    match link {
        Some(mut link) if as_page => {
            link["modal"] = json!(false);
            Some(link)
        }
        other => other,
    }
}

#[derive(Clone, Debug)]
struct ActionKind {
    name: String,
    dialog: bool,
    confirm: Option<String>,
    record: bool,
}

fn action_kinds(call: &Call) -> Vec<ActionKind> {
    call.actions()
        .into_iter()
        .map(|action| ActionKind { name: action.name.to_owned(), dialog: action.opens_dialog(), confirm: action.confirm.map(str::to_owned), record: action.needs_record })
        .collect()
}

fn confirm_of(ctx: &Ctx, entry: &Value, kind: Option<&ActionKind>) -> Value {
    let confirm = match kind {
        None => entry.get("confirm").map(crate::routes::scalar),
        Some(kind) if kind.dialog => None,
        Some(kind) => kind.confirm.clone(),
    };
    match confirm.filter(|confirm| !confirm.is_empty() && confirm != "0") {
        Some(confirm) => json!(ctx.t(&confirm)),
        None => Value::Null,
    }
}

fn with_scope(mut arguments: Map<String, Value>, scope: &Map<String, Value>) -> Map<String, Value> {
    arguments.extend(scope.clone());
    arguments
}

fn bulk_actions(ctx: &Ctx, config: &Value, route: Option<&str>, scope: &Map<String, Value>, values: &Map<String, Value>, kinds: &[ActionKind]) -> Vec<Value> {
    let mut presented = Vec::new();
    if layout::offers_bulk_delete(config)
        && let Some(route) = route
        && let Some(url) = link::url(&format!("{route}.bulk"), &with_scope(Map::from_iter([("action".to_owned(), json!(layout::DELETE_SELECTED))]), scope))
    {
        presented.push(json!({
            "name": layout::DELETE_SELECTED,
            "label": ctx.t("Delete"),
            "icon": "trash",
            "variant": "danger",
            "confirm": ctx.t("Delete the selected entries?"),
            "url": url,
            "modal": false,
        }));
    }
    for action in config.get("bulkActions").and_then(Value::as_array).into_iter().flatten().filter(|action| action.is_object()) {
        let page = action.get("route").and_then(Value::as_str);
        let name = page.map(str::to_owned).or_else(|| layout::step_name(action).map(str::to_owned));
        let kind = if page.is_none() { name.as_ref().and_then(|name| kinds.iter().find(|kind| kind.name == *name)) } else { None };
        let dialog = kind.is_some_and(|kind| kind.dialog);
        let url = match (page, &name, route) {
            (Some(_), _, _) => link::from_yaml(action, &Value::Object(values.clone()), "modal").and_then(|link| link.get("url").and_then(Value::as_str).map(str::to_owned)),
            (None, Some(name), Some(route)) if dialog => link::url(&format!("{route}.type-dialog"), &with_scope(Map::from_iter([("dialog".to_owned(), json!(name))]), scope)),
            (None, Some(name), Some(route)) => link::url(&format!("{route}.bulk"), &with_scope(Map::from_iter([("action".to_owned(), json!(name))]), scope)),
            _ => None,
        };
        let Some(url) = url else { continue };
        let style = action.get("style").and_then(Value::as_str);
        presented.push(json!({
            "name": name.unwrap_or_default(),
            "label": ctx.t(&action.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "icon": action.get("icon").and_then(Value::as_str),
            "variant": if matches!(style, Some("danger" | "primary")) { style.unwrap_or_default() } else { "secondary" },
            "confirm": confirm_of(ctx, action, kind),
            "url": url,
            "modal": page.is_some() || dialog,
        }));
    }
    presented
}

struct RowAction {
    entry: Value,
    kind: Option<ActionKind>,
    lookups: Vec<String>,
}

async fn row_action_definitions(call: &Call, columns: &[Value], kinds: &[ActionKind]) -> Result<Vec<RowAction>, ResourceError> {
    let mut declared: Vec<Value> = Vec::new();
    for column in columns {
        if column.get("field").and_then(Value::as_str) == Some(ACTION_COLUMN)
            && let Some(actions) = column.get("actions").and_then(Value::as_array)
        {
            declared = actions.iter().filter(|action| action.is_object()).cloned().collect();
        }
    }
    if declared.is_empty() {
        return Ok(Vec::new());
    }
    let lookups = call.offered_lookups(true).await?;
    Ok(declared
        .into_iter()
        .filter(|action| match action.get("lookup").and_then(Value::as_str) {
            Some(lookup) => lookups.iter().any(|offered| offered == lookup),
            None => layout::step_name(action).is_none_or(|name| kinds.iter().any(|kind| kind.name == name)),
        })
        .map(|entry| {
            let kind = layout::step_name(&entry).and_then(|name| kinds.iter().find(|kind| kind.name == name)).cloned();
            RowAction { entry, kind, lookups: lookups.clone() }
        })
        .collect())
}

fn row_actions_of(ctx: &Ctx, definitions: &[RowAction], row: &Map<String, Value>, id: &str, route: Option<&str>, scope: &Map<String, Value>) -> Vec<Value> {
    let mut presented = Vec::new();
    let values = Value::Object(row.clone());
    for definition in definitions {
        let action = &definition.entry;
        let step = layout::step_name(action);
        let mut link_value = None;
        let mut url = None;
        let with_id = |extra: (&str, &str)| {
            let mut arguments = Map::new();
            arguments.insert("modelId".into(), json!(id));
            arguments.insert(extra.0.into(), json!(extra.1));
            with_scope(arguments, scope)
        };
        if action.get("lookup").is_some() {
            link_value = if id.is_empty() { None } else { link::of_lookup(action, &definition.lookups, route, Some(id), &values, scope) };
        } else if let (Some(step), true) = (step, definition.kind.as_ref().is_some_and(|kind| kind.dialog)) {
            link_value = match route {
                Some(route) if !id.is_empty() => link::url(&format!("{route}.dialog"), &with_id(("dialog", step))).map(|url| json!({ "url": url, "modal": true, "newTab": false })),
                _ => None,
            };
        } else if let Some(step) = step {
            url = match route {
                Some(route) if !id.is_empty() => link::url(&format!("{route}.action"), &with_id(("action", step))),
                _ => None,
            };
        } else {
            let mut with_model = row.clone();
            with_model.insert("modelId".into(), json!(id));
            link_value = link::from_yaml(action, &Value::Object(with_model), "modal");
        }
        if link_value.is_none() && url.is_none() {
            continue;
        }
        presented.push(json!({
            "label": ctx.t(&action.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "icon": action.get("icon").and_then(Value::as_str),
            "confirm": confirm_of(ctx, action, definition.kind.as_ref()),
            "link": link_value,
            "url": url,
        }));
    }
    presented
}

#[allow(clippy::too_many_arguments)]
fn header_actions(ctx: &Ctx, actions: &[Value], values: &Map<String, Value>, as_page: bool, route: Option<&str>, scope: &Map<String, Value>, recordless: &[ActionKind], lookups: &[String]) -> Vec<Value> {
    let mut presented = Vec::new();
    let values = Value::Object(values.clone());
    for (index, action) in actions.iter().enumerate() {
        let name = layout::step_name(action);
        let has_route = action.get("route").is_some();
        // None: a link; Some(None): a step nobody offers; Some(Some(kind)): an offered step.
        let kind: Option<Option<&ActionKind>> = match name {
            Some(name) if !has_route => Some(recordless.iter().find(|kind| kind.name == name)),
            _ => None,
        };
        let arguments = link::arguments(action.get("arguments").unwrap_or(&Value::Null), &values);
        let url = match (kind, route) {
            (Some(Some(kind)), Some(route)) if !kind.dialog => {
                let mut arguments = arguments.clone();
                arguments.insert("action".into(), json!(kind.name));
                link::url(&format!("{route}.bulk"), &with_scope(arguments, scope))
            }
            _ => None,
        };
        let mut link_value = if action.get("lookup").is_some() {
            link::of_lookup(action, lookups, route, None, &values, &json_map(scope))
        } else {
            match (kind, route) {
                (None, _) => link::from_yaml(action, &values, "modal"),
                (Some(Some(kind)), Some(route)) if kind.dialog => {
                    let mut arguments = arguments.clone();
                    arguments.insert("dialog".into(), json!(kind.name));
                    link::url(&format!("{route}.type-dialog"), &with_scope(arguments, scope)).map(|url| json!({ "url": url, "modal": true, "newTab": false }))
                }
                _ => None,
            }
        };
        if has_route && action.get("in").is_none() {
            link_value = opened_as(link_value, as_page);
        }
        if link_value.is_none() && url.is_none() {
            continue;
        }
        let shortcut = match action.get("shortcut") {
            Some(Value::String(shortcut)) => Some(shortcut.clone()),
            Some(_) => None,
            None if index == 0 => Some(crate::config::shortcut("new_entry").to_owned()),
            None => None,
        };
        let shortcut_key = format!("action_{}", action.get("route").map(crate::routes::scalar).unwrap_or_else(|| index.to_string()));
        presented.push(json!({
            "index": index,
            "label": ctx.t(&action.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "icon": action.get("icon").cloned().unwrap_or(Value::Null),
            "link": link_value,
            "url": url,
            "confirm": match kind { Some(kind) => confirm_of(ctx, action, kind), None => Value::Null },
            "secondary": action.get("style").and_then(Value::as_str) == Some("secondary"),
            "shortcut": shortcut.filter(|shortcut| !shortcut.is_empty()).map_or(Value::Null, |shortcut| shortcut_of(ctx, &shortcut_key, &shortcut)),
        }));
    }
    presented
}

fn json_map(map: &Map<String, Value>) -> Map<String, Value> {
    map.clone()
}

/// PHP `ListPresenter::shortcut()`: the configured shortcut of $key, else $default.
fn shortcut_of(ctx: &Ctx, key: &str, default: &str) -> Value {
    let configured = crate::config::shortcut(key);
    let shortcut = if configured.is_empty() { default } else { configured };
    crate::config::shortcut_badge(shortcut, ctx.mac)
}

fn column_filter(ctx: &Ctx, kind: &str, options: &Value, value: &str) -> Value {
    let is_bool = matches!(kind, "bool" | "boolCheck");
    let entries = layout::option_entries(options);
    let presented: Vec<Value> = entries
        .iter()
        .map(|(key, option)| {
            let (value, label) = match option {
                Value::Object(_) => (
                    option.get("value").map(crate::routes::scalar).unwrap_or_default(),
                    option.get("label").or_else(|| option.get("value")).map(crate::routes::scalar).unwrap_or_default(),
                ),
                other => (key.clone(), crate::routes::scalar(other)),
            };
            json!({ "value": value, "label": ctx.t(&label) })
        })
        .collect();
    json!({
        "kind": if is_bool { "bool" } else if !entries.is_empty() { "options" } else { "text" },
        "value": value,
        "active": !value.is_empty(),
        "emptiness": crate::column_filter::emptiness(value),
        "options": presented,
        "placeholder": match kind {
            "number" | "currency" => ctx.t("e.g. >0 or <=10"),
            "date" | "datetime" => ctx.t("e.g. >=2026-01-01"),
            _ => ctx.t("e.g. =value or text"),
        },
    })
}

/// A cell of a row (PHP `ListPresenter::cell()`).
fn cell(ctx: &Ctx, formatting: &Formatting, column: &Value, row: &Value, as_page: bool) -> Value {
    let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
    let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
    let value = data_get(row, field).filter(|value| !value.is_null()).cloned().unwrap_or_else(|| json!(""));
    let mut format = column.as_object().cloned().unwrap_or_default();
    format.insert("field".into(), json!(field));
    format.insert("type".into(), json!(kind));
    let text = |value: &Value| cells::format(value, &format, formatting, &no_titles);
    let mut cell = match kind {
        "relationLink" => json!({ "kind": kind, "text": cells::text(&value), "link": cell_link(column, row, as_page) }),
        "bool" | "boolCheck" => json!({ "kind": kind, "truthy": cells::truthy(&value) }),
        "date" | "datetime" => json!({ "kind": kind, "text": if php_truthy(&value) { text(&value) } else { String::new() } }),
        "badge" => json!({ "kind": kind, "text": text(&value), "color": cells::badge_color(&value, column.get("options").filter(|options| options.is_array() || options.is_object()).unwrap_or(&json!([]))) }),
        "number" | "currency" | "relationBadge" | "customAttribute" => json!({ "kind": kind, "text": text(&value) }),
        "badgeWithText" => json!({ "kind": kind, "badgeWithText": cells::badge_with_text(&value) }),
        "coloredText" => json!({ "kind": kind, "coloredText": cells::colored_text(&value) }),
        "preview" => json!({ "kind": kind, "preview": cells::preview(&value) }),
        _ => json!({ "kind": "text", "inputType": if matches!(kind, "text" | "email" | "tel" | "url") { kind } else { "text" }, "text": text(&value) }),
    };
    if let Some(empty) = column.get("empty").and_then(Value::as_str)
        && cell.get("text").is_some()
        && matches!(&value, Value::String(text) if text.is_empty() || text == "0")
            | matches!(&value, Value::Number(number) if number.as_f64() == Some(0.0))
            | matches!(&value, Value::Bool(false))
    {
        cell["text"] = json!(ctx.t(empty));
    }
    cell
}

fn php_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::String(text) => !text.is_empty() && text != "0",
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn cell_link(column: &Value, row: &Value, as_page: bool) -> Value {
    let arguments = column.get("arguments").filter(|arguments| arguments.is_object()).cloned().unwrap_or_else(|| json!({}));
    if !arguments_resolve(&arguments, row) {
        return Value::Null;
    }
    let mut entry = column.clone();
    entry["arguments"] = arguments;
    let resolved = link::from_yaml(&entry, row, "modal");
    let resolved = if column.get("in").is_some() { resolved } else { opened_as(resolved, as_page) };
    resolved.unwrap_or(Value::Null)
}

fn header(ctx: &Ctx, formatting: &Formatting, state: &ListState, page: &gateway::Page, actions: &[Value], searchable: bool, header_filters: &[Map<String, Value>], export_url: Option<String>) -> Map<String, Value> {
    let mut chips = Vec::new();
    for (field, expression) in &state.column_filters {
        let label = state.columns.iter().find(|column| column.get("field").and_then(Value::as_str) == Some(field)).and_then(|column| column.get("label")).map(crate::routes::scalar).unwrap_or_else(|| field.clone());
        chips.push(json!({ "field": field, "label": ctx.t(&label), "value": expression }));
    }
    let primary: Vec<Value> = actions.iter().filter(|action| action.get("secondary") != Some(&Value::Bool(true))).cloned().collect();
    let secondary: Vec<Value> = actions.iter().filter(|action| action.get("secondary") == Some(&Value::Bool(true))).cloned().collect();
    let views: Vec<Value> = if state.views.len() > 1 {
        state.views.iter().map(|(key, title)| json!({ "key": key, "title": ctx.t(title), "appLabel": "", "active": *key == state.view })).collect()
    } else {
        Vec::new()
    };
    let filters: Vec<Value> = header_filters
        .iter()
        .map(|filter| {
            let mut filter = filter.clone();
            filter.remove("applies");
            filter.remove("applied");
            Value::Object(filter)
        })
        .collect();
    let chosen = header_filters.iter().filter(|filter| filter.get("value").is_some_and(|value| value != &json!(""))).count();
    let mut header = Map::new();
    header.insert("total".into(), json!(page.total));
    header.insert("totalFormatted".into(), json!(cells::number(page.total as f64, 0, &formatting.locale)));
    header.insert("views".into(), Value::Array(views));
    header.insert("search".into(), if searchable { shortcut_of(ctx, "search_focus", "s") } else { Value::Null });
    header.insert("exportUrl".into(), export_url.map_or(Value::Null, Value::String));
    header.insert("secondary".into(), Value::Array(secondary));
    header.insert("primary".into(), Value::Array(primary));
    header.insert("filters".into(), Value::Array(filters));
    header.insert("hasClearAll".into(), json!(chips.len() + chosen > 1));
    header.insert("hasFilters".into(), json!(!chips.is_empty() || !header_filters.is_empty()));
    header.insert("hasFilterRow".into(), json!(searchable || !chips.is_empty() || !header_filters.is_empty()));
    header.insert("chips".into(), Value::Array(chips));
    // PHP's key order.
    let order = ["total", "totalFormatted", "views", "search", "exportUrl", "secondary", "primary", "filters", "chips", "hasClearAll", "hasFilters", "hasFilterRow"];
    order.iter().filter_map(|key| header.get(*key).map(|value| ((*key).to_owned(), value.clone()))).collect()
}

fn pagination(ctx: &Ctx, formatting: &Formatting, page: &gateway::Page) -> Value {
    let number = |value: i64| cells::number(value as f64, 0, &formatting.locale);
    json!({
        "currentPage": page.page,
        "lastPage": page.last_page(),
        "perPage": page.per_page,
        "total": page.total,
        "count": page.rows.len(),
        "from": page.first_item(),
        "to": page.last_item(),
        "onFirstPage": page.page <= 1,
        "hasMorePages": page.has_more_pages(),
        "summary": ctx.t_with(":from-:to of :total", &[
            ("from", number(page.first_item().unwrap_or(0))),
            ("to", number(page.last_item().unwrap_or(0))),
            ("total", number(page.total)),
        ]),
        "perPageOptions": PER_PAGE_OPTIONS,
    })
}

fn is_identifier(field: &str) -> bool {
    let mut chars = field.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_') && chars.all(|char| char.is_ascii_alphanumeric() || char == '_')
}

/// The groups of the rows on the page, with their count and sums over the whole filtered list.
async fn groups(ctx: &Ctx, call: &Call, formatting: &Formatting, group: &ListGroup, state: &ListState, columns: &[Value], rows: &[resources::Record]) -> Vec<Value> {
    let mut input = state.input.clone();
    for key in ["page", "per_page", "sort", "direction"] {
        input.remove(key);
    }
    let figures = match gateway::filtered(call, &input) {
        Ok(query) => group_figures(query, group).await.unwrap_or_default(),
        Err(_) => Map::new(),
    };
    let heading_field = group.heading.clone().unwrap_or_else(|| group.field.clone());
    let declared = state.config.get("columns").and_then(Value::as_array).cloned().unwrap_or_default();
    let column = declared.iter().find(|column| column.get("field").and_then(Value::as_str) == Some(&heading_field)).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut presented: Vec<Value> = Vec::new();
    for row in rows {
        let row_value = Value::Object(row.clone());
        let key = ListGroup::key(data_get(&row_value, &group.field));
        if presented.iter().any(|known| known["key"] == json!(key)) {
            continue;
        }
        let label = data_get(&row_value, &heading_field).cloned().unwrap_or(Value::Null);
        let text = match &label {
            Value::Bool(flag) => ctx.t(if *flag { "Yes" } else { "No" }),
            Value::Null => String::new(),
            Value::String(text) if text.is_empty() => String::new(),
            other => {
                let mut format = Map::new();
                format.insert("type".into(), json!("text"));
                format.extend(column.clone());
                format.insert("field".into(), json!(group.field));
                cells::format(other, &format, formatting, &no_titles)
            }
        };
        let figure = figures.get(&key);
        presented.push(json!({
            "key": key,
            "label": if text.is_empty() { ctx.t("Without assignment") } else { text },
            "count": figure.and_then(|figure| figure.get("count")).cloned().unwrap_or(Value::Null),
            "summary": match figure.and_then(|figure| figure.get("sums")).and_then(Value::as_object) {
                Some(sums) if !group.sum.is_empty() => summary(formatting, columns_raw(state), sums),
                _ => Value::Null,
            },
        }));
    }
    let _ = columns;
    presented
}

fn columns_raw(state: &ListState) -> &[Value] {
    &state.columns
}

async fn group_figures(query: Builder, group: &ListGroup) -> laravel::Result<Map<String, Value>> {
    if !is_identifier(&group.field) || group.sum.iter().any(|field| !is_identifier(field)) {
        return Ok(Map::new());
    }
    let mut select = vec![db::raw!(AssertSqlSafe(format!("`{}`", group.field))).alias(group.field.clone()), db::raw!("count(*)").alias("noerd_count")];
    for (index, field) in group.sum.iter().enumerate() {
        select.push(db::raw!(AssertSqlSafe(format!("sum(`{field}`)"))).alias(format!("noerd_sum_{index}")));
    }
    let grouped = db::table(db::sub(query.unordered(), "grouped")).select(select).group_by([group.field.clone()]);
    let mut figures = Map::new();
    for row in crate::table::rows(&grouped).await? {
        let mut sums = Map::new();
        for (index, field) in group.sum.iter().enumerate() {
            let sum = row.get(&format!("noerd_sum_{index}")).and_then(|value| crate::format::numeric(value)).unwrap_or_default();
            sums.insert(field.clone(), round2(sum));
        }
        let key = ListGroup::key(row.get(&group.field));
        figures.insert(key, json!({ "count": row.get("noerd_count").and_then(|count| crate::format::numeric(count)).unwrap_or_default() as i64, "sums": sums }));
    }
    Ok(figures)
}

/// The row below the list (PHP `ListPresenter::summaryRow()`).
async fn summary_row(ctx: &Ctx, call: &Call, formatting: &Formatting, config: &Value, input: &Map<String, Value>, columns: &[Value]) -> Value {
    let Some(yaml) = config.get("summary").filter(|summary| summary.is_object()) else {
        return Value::Null;
    };
    let fields: Vec<String> = yaml.get("sum").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|field| is_identifier(field)).map(str::to_owned).collect();
    let Ok(query) = gateway::filtered(call, input) else {
        return Value::Null;
    };
    let mut values = Map::new();
    for field in fields {
        let sum = if call.has_column(&field) {
            sum_of(query.clone().unordered(), &call.model.qualify(&field)).await
        } else {
            sum_of(db::table(db::sub(query.clone().unordered(), "summed")), &field).await
        };
        match sum {
            Ok(sum) => {
                values.insert(field, round2(sum));
            }
            Err(_) => return Value::Null,
        }
    }
    if let Some(label) = yaml.get("label").and_then(Value::as_str) {
        for column in columns {
            let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
            if !field.is_empty() && field != ACTION_COLUMN && !values.contains_key(field) {
                values.insert(field.to_owned(), json!(ctx.t(label)));
                break;
            }
        }
    }
    summary(formatting, columns, &values)
}

async fn sum_of(query: Builder, column: &str) -> laravel::Result<f64> {
    let select = format!("coalesce(sum({}), 0)", column.split('.').map(|part| format!("`{part}`")).collect::<Vec<_>>().join("."));
    let row = crate::table::first(&query.select([db::raw!(AssertSqlSafe(select)).alias("noerd_sum")])).await?;
    Ok(row.and_then(|row| row.get("noerd_sum").and_then(|sum| crate::format::numeric(sum))).unwrap_or_default())
}

fn summary(formatting: &Formatting, columns: &[Value], values: &Map<String, Value>) -> Value {
    Value::Array(
        columns
            .iter()
            .map(|column| {
                let field = column.get("field").and_then(Value::as_str).unwrap_or_default();
                let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
                let text = match values.get(field).filter(|value| !field.is_empty() && !value.is_null()) {
                    Some(value) if matches!(kind, "number" | "currency" | "date" | "datetime") => {
                        let mut format = column.as_object().cloned().unwrap_or_default();
                        format.insert("field".into(), json!(field));
                        format.insert("type".into(), json!(kind));
                        json!(cells::format(value, &format, formatting, &no_titles))
                    }
                    Some(value) => json!(cells::text(value)),
                    None => Value::Null,
                };
                json!({ "text": text, "alignRight": column.get("align").and_then(Value::as_str) == Some("right") || matches!(kind, "number" | "currency") })
            })
            .collect(),
    )
}
