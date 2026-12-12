//! The props of a list page (PHP `ListPresenter`): its YAML columns, the
//! rows of the requested page, the search, sort and column filters, the
//! views beside it and the actions above it.

use laravel::db::{self, Builder, Condition, col};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::link::{data_get, truthy};
use crate::resource::Resource;

pub const DEFAULT_PER_PAGE: u64 = 50;
pub const MAX_PER_PAGE: u64 = 200;
const PER_PAGE_OPTIONS: [u64; 5] = [10, 25, 50, 100, 200];
const ACTION_COLUMN: &str = "action";

/// What a list query asks for (PHP's validated list input).
#[derive(Clone, Debug, Default)]
pub struct ListInput {
    pub search: Option<String>,
    pub sort: Option<String>,
    pub ascending: bool,
    pub page: u64,
    pub per_page: u64,
    /// Column => value: the rows must equal it.
    pub filters: Map<String, Value>,
    /// Column => filter expression (`>3`, `=`, `text`).
    pub column_filters: Map<String, Value>,
}

/// One page of rows and the number of all matching rows.
pub struct Page {
    pub rows: Vec<Map<String, Value>>,
    pub total: u64,
    pub page: u64,
    pub per_page: u64,
}

impl Page {
    fn last_page(&self) -> u64 {
        self.total.div_ceil(self.per_page).max(1)
    }

    fn from(&self) -> Option<u64> {
        (!self.rows.is_empty()).then(|| (self.page - 1) * self.per_page + 1)
    }

    fn to(&self) -> Option<u64> {
        self.from().map(|from| from + self.rows.len() as u64 - 1)
    }
}

/// The view (`default`, `companies`) the query asks for, `default` otherwise.
fn chosen_view(ctx: &Ctx, views: &[(String, String)]) -> String {
    ctx.query_string("view").filter(|view| views.iter().any(|(key, _)| key == view)).unwrap_or_else(|| "default".to_owned())
}

/// The list YAML of the view $view.
fn config<R: Resource>(ctx: &Ctx, view: &str) -> Value {
    let component = if view == "default" { R::LIST.to_owned() } else { format!("{}--{}", R::LIST, view.rsplit("::").next().unwrap_or(view)) };
    crate::app_config::list(&component, ctx.selected_app().as_deref()).unwrap_or(Value::Null)
}

/// The columns of $config a table of $R holds: the sortable and filterable ones.
fn table_columns<R: Resource>(columns: &[Value]) -> Vec<String> {
    columns
        .iter()
        .filter_map(|column| column.get("field").and_then(Value::as_str))
        .filter(|field| *field != ACTION_COLUMN && !field.contains('.') && R::has_column(field))
        .map(str::to_owned)
        .collect()
}

/// The props of the list of $R: `list`.
pub async fn present<R: Resource>(ctx: &Ctx) -> laravel::Result<Value> {
    let select = ctx.query_string("select").is_some_and(|value| matches!(value.as_str(), "1" | "true" | "on" | "yes"));
    let embedded = ctx.frame == Some("embed");
    let views = if select { Vec::new() } else { crate::app_config::list_views(R::LIST, ctx.selected_app().as_deref(), &[]) };
    let view = chosen_view(ctx, &views);
    let config = config::<R>(ctx, &view);
    let columns: Vec<Value> = config.get("columns").and_then(Value::as_array).into_iter().flatten().filter(|column| column.is_object()).cloned().collect();
    let sortable = table_columns::<R>(&columns);
    let filterable: Vec<String> = if embedded { Vec::new() } else { sortable.clone() };

    // Every stored column of the type orders it, shown in the list or not (PHP `Resource::sortColumns`).
    let orderable: Vec<String> = R::COLUMNS.iter().filter(|column| !matches!(**column, "tenant_id" | "custom_attributes")).map(|column| (*column).to_owned()).collect();
    let (sort_field, ascending) = sort(ctx, &config, &orderable);
    let column_filters = column_filters(ctx, &filterable);
    let per_page = per_page(ctx);
    let scope = crate::resource::scope::<R>(ctx);

    let mut input = ListInput {
        search: ctx.query_string("search").filter(|search| !search.trim().is_empty()),
        sort: sort_field.clone(),
        ascending,
        page: ctx.query_string("page").and_then(|page| page.parse::<u64>().ok()).unwrap_or(1).max(1),
        per_page,
        filters: scope.clone(),
        column_filters: column_filters.clone(),
    };
    R::querying(ctx, &mut input);

    let search_columns: Vec<String> = config.get("searchableColumns").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    let page = rows::<R>(ctx, &input, &search_columns).await?;
    let rows = R::loaded_rows(ctx, page.rows.clone()).await?;

    let actions: Vec<Value> = config.get("actions").and_then(Value::as_array).into_iter().flatten().filter(|action| action.is_object()).cloned().collect();
    let as_page = !embedded && ctx.frame.is_none() && config.get("openRecords").and_then(Value::as_str).map_or_else(crate::config::open_records, str::to_owned) == "page";
    let header_actions = header_actions(ctx, &actions, &Value::Object(scope.clone()), as_page);
    let record_route = record_route::<R>(&config);

    let total_weight: f64 = columns.iter().map(|column| column.get("width").and_then(crate::format::numeric).unwrap_or(1.0)).sum::<f64>();
    let total_weight = if total_weight == 0.0 { 1.0 } else { total_weight };
    let searchable = !truthy(config.get("disableSearch"));
    let title = config.get("title").map(crate::routes::scalar).unwrap_or_default();

    let presented_columns: Vec<Value> = columns
        .iter()
        .map(|column| {
            let field = column.get("field").map(crate::routes::scalar).unwrap_or_default();
            let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
            let width = column.get("width").and_then(crate::format::numeric).unwrap_or(1.0);
            json!({
                "field": field,
                "label": ctx.t(&column.get("label").map(crate::routes::scalar).unwrap_or_default()),
                "type": kind,
                "align": column.get("align").and_then(Value::as_str).unwrap_or("left"),
                "widthPercent": round2(width / total_weight * 100.0),
                "minWidth": column.get("minWidth").cloned().unwrap_or(Value::Null),
                "sortable": sortable.contains(&field),
                "translatable": truthy(column.get("translatable")),
                "filter": if filterable.contains(&field) {
                    column_filter(ctx, kind, column.get("options"), column_filters.get(&field).map(crate::routes::scalar).unwrap_or_default())
                } else {
                    Value::Null
                },
            })
        })
        .collect();

    let presented_rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(position, row)| {
            let id = row.get("id").map(crate::routes::scalar).unwrap_or_default();
            let link = if select {
                None
            } else {
                record_route.as_ref().and_then(|route| {
                    let mut arguments = scope.clone();
                    arguments.insert("modelId".to_owned(), json!(id));
                    crate::routes::url(route, &arguments).map(|url| json!({ "url": url, "modal": !as_page }))
                })
            };
            json!({
                "key": if id.is_empty() { position.to_string() } else { id.clone() },
                "position": position,
                "id": id,
                "link": link,
                "values": if select { Value::Object(crate::resource::read_shape(row.clone(), R::TENANT_COLUMN)) } else { Value::Null },
                "cells": columns.iter().map(|column| cell(ctx, column, row)).collect::<Vec<_>>(),
            })
        })
        .collect();

    let list_id = format!("{}{}{}", R::KEY, if embedded { "-embedded" } else { "" }, if select { "-select" } else { "" });
    let primary: Vec<Value> = header_actions.iter().filter(|action| action.get("secondary") != Some(&Value::Bool(true))).cloned().collect();
    let secondary: Vec<Value> = header_actions.iter().filter(|action| action.get("secondary") == Some(&Value::Bool(true))).cloned().collect();
    let labels: Map<String, Value> = columns.iter().map(|column| (column.get("field").map(crate::routes::scalar).unwrap_or_default(), column.get("label").cloned().unwrap_or(Value::Null))).collect();
    let chips: Vec<Value> = column_filters
        .iter()
        .map(|(field, value)| json!({ "field": field, "label": ctx.t(&labels.get(field).map(crate::routes::scalar).unwrap_or_else(|| field.clone())), "value": value }))
        .collect();
    let number = |value: u64| crate::format::number(value as f64, 0, &ctx.locale);

    Ok(json!({
        "listId": list_id,
        "mode": "table",
        "disableModal": false,
        "objectAccessDenied": false,
        "compact": false,
        "embedded": embedded,
        "select": select,
        "title": ctx.t(&title),
        "description": config.get("description").map(crate::routes::scalar).filter(|text| !text.is_empty()).map(|text| ctx.t(&text)),
        "sortField": sort_field.unwrap_or_else(|| "id".to_owned()),
        "sortAsc": ascending,
        "search": input.search.clone().unwrap_or_default(),
        "view": view,
        "columns": presented_columns,
        "rows": presented_rows,
        "rowCount": rows.len(),
        "emptyAction": header_actions.first().cloned(),
        "multiSelect": false,
        "returnsSelection": false,
        "showLineNumbers": truthy(config.get("showLineNumbers")),
        "bulkActions": [],
        "pagination": {
            "currentPage": page.page,
            "lastPage": page.last_page(),
            "perPage": page.per_page,
            "total": page.total,
            "count": rows.len(),
            "from": page.from(),
            "to": page.to(),
            "onFirstPage": page.page <= 1,
            "hasMorePages": page.page < page.last_page(),
            "summary": ctx.t_with(":from-:to of :total", &[
                ("from", number(page.from().unwrap_or(0))),
                ("to", number(page.to().unwrap_or(0))),
                ("total", number(page.total)),
            ]),
            "perPageOptions": PER_PAGE_OPTIONS,
        },
        "summary": null,
        "header": {
            "total": page.total,
            "totalFormatted": number(page.total),
            "views": if views.len() > 1 {
                views.iter().map(|(key, title)| json!({ "key": key, "title": ctx.t(title), "appLabel": "", "active": *key == view })).collect::<Vec<_>>()
            } else {
                Vec::new()
            },
            "search": if searchable { Some(crate::config::shortcut_badge(crate::config::shortcut("search_focus"), ctx.mac)) } else { None },
            "exportUrl": null,
            "secondary": secondary,
            "primary": primary,
            "filters": [],
            "chips": chips,
            "hasClearAll": chips.len() > 1,
            "hasFilters": !chips.is_empty(),
            "hasFilterRow": searchable || !chips.is_empty(),
        },
        "grid": null,
    }))
}

fn round2(value: f64) -> Value {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 { json!(rounded as i64) } else { json!(rounded) }
}

fn sort(ctx: &Ctx, config: &Value, sortable: &[String]) -> (Option<String>, bool) {
    if let Some(sort) = ctx.query_string("sort").filter(|sort| sortable.contains(sort)) {
        return (Some(sort), ctx.query_string("direction").as_deref() != Some("desc"));
    }

    if let Some(field) = config.get("defaultSort").and_then(|sort| sort.get("field")).and_then(Value::as_str).filter(|field| sortable.iter().any(|known| known == field)) {
        let ascending = config.get("defaultSort").and_then(|sort| sort.get("direction")).and_then(Value::as_str) == Some("asc");
        return (Some(field.to_owned()), ascending);
    }

    (None, false)
}

fn per_page(ctx: &Ctx) -> u64 {
    match ctx.query_string("per_page").and_then(|value| value.parse::<i64>().ok()) {
        Some(per_page) if per_page >= 1 => (per_page as u64).min(MAX_PER_PAGE),
        _ => DEFAULT_PER_PAGE,
    }
}

fn column_filters(ctx: &Ctx, filterable: &[String]) -> Map<String, Value> {
    ctx.query
        .get("cf")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(field, expression)| filterable.contains(field) && expression.as_str().is_some_and(|text| !text.trim().is_empty()))
        .map(|(field, expression)| (field.clone(), expression.clone()))
        .collect()
}

fn column_filter(ctx: &Ctx, kind: &str, options: Option<&Value>, value: String) -> Value {
    let is_bool = matches!(kind, "bool" | "boolCheck");
    let options: Vec<Value> = options.and_then(Value::as_array).cloned().unwrap_or_default();
    let emptiness = match value.trim() {
        "=" => json!(true),
        "!=" | "<>" => json!(false),
        _ => Value::Null,
    };

    json!({
        "kind": if is_bool { "bool" } else if options.is_empty() { "text" } else { "options" },
        "value": value,
        "active": !value.is_empty(),
        "emptiness": emptiness,
        "options": options.iter().map(|option| {
            let value = option.get("value").map_or_else(|| crate::routes::scalar(option), crate::routes::scalar);
            let label = option.get("label").or_else(|| option.get("value")).map_or_else(|| crate::routes::scalar(option), crate::routes::scalar);
            json!({ "value": value, "label": ctx.t(&label) })
        }).collect::<Vec<_>>(),
        "placeholder": match kind {
            "number" | "currency" => ctx.t("e.g. >0 or <=10"),
            "date" | "datetime" => ctx.t("e.g. >=2026-01-01"),
            _ => ctx.t("e.g. =value or text"),
        },
    })
}

fn header_actions(ctx: &Ctx, actions: &[Value], values: &Value, as_page: bool) -> Vec<Value> {
    actions
        .iter()
        .enumerate()
        .filter_map(|(index, action)| {
            let mut link = crate::link::from_yaml(action, values, "")?;
            if as_page && action.get("modalRoute").is_some() {
                link["modal"] = json!(false);
            }
            let shortcut = match action.get("shortcut").and_then(Value::as_str) {
                Some(shortcut) => Some(shortcut.to_owned()),
                None if index == 0 => Some(crate::config::shortcut("new_entry").to_owned()),
                None => None,
            };
            Some(json!({
                "index": index,
                "label": ctx.t(&action.get("label").map(crate::routes::scalar).unwrap_or_default()),
                "heroicon": action.get("heroicon").cloned().unwrap_or(Value::Null),
                "link": link,
                "secondary": action.get("style").and_then(Value::as_str) == Some("secondary"),
                "shortcut": shortcut.filter(|shortcut| !shortcut.is_empty()).map(|shortcut| crate::config::shortcut_badge(&shortcut, ctx.mac)),
            }))
        })
        .collect()
}

/// The route a row opens: `{route}.edit` (or `.show`).
fn record_route<R: Resource>(config: &Value) -> Option<String> {
    let wanted = config.get("openRecordsAs").and_then(Value::as_str).map_or_else(crate::config::open_records_as, str::to_owned);
    let order = if wanted == "show" { ["show", "edit"] } else { ["edit", "show"] };

    order.iter().map(|page| format!("{}.{page}", R::ROUTE)).find(|name| crate::routes::has(name))
}

fn cell(ctx: &Ctx, column: &Value, row: &Map<String, Value>) -> Value {
    let field = column.get("field").map(crate::routes::scalar).unwrap_or_default();
    let kind = column.get("type").and_then(Value::as_str).unwrap_or("text");
    let row = Value::Object(row.clone());
    let value = data_get(&row, &field).cloned().unwrap_or(Value::Null);

    match kind {
        "bool" | "boolCheck" => json!({ "kind": kind, "truthy": truthy(Some(&value)) }),
        "date" => json!({ "kind": kind, "text": if truthy(Some(&value)) { crate::format::date(&value, &ctx.locale) } else { String::new() } }),
        "datetime" => json!({ "kind": kind, "text": if truthy(Some(&value)) { crate::format::date_time(&value, &ctx.locale) } else { String::new() } }),
        "number" => json!({ "kind": kind, "text": crate::format::numeric(&value).map(|number| crate::format::number(number, 2, &ctx.locale)).unwrap_or_default() }),
        "currency" => json!({ "kind": kind, "text": crate::format::numeric(&value).map(|number| crate::format::currency(number, "EUR", &ctx.locale)).unwrap_or_default() }),
        "badge" | "relationBadge" | "customAttribute" => json!({ "kind": kind, "text": text(&value) }),
        _ => json!({
            "kind": "text",
            "inputType": if matches!(kind, "text" | "email" | "tel" | "url") { kind } else { "text" },
            "text": text(&value),
        }),
    }
}

/// A value as the text of a cell (PHP `ListCellFormatter::text`).
pub fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "1" } else { "" }.to_owned(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

/// The rows of the page $input asks for.
pub async fn rows<R: Resource>(ctx: &Ctx, input: &ListInput, search_columns: &[String]) -> laravel::Result<Page> {
    let mut query = R::query(ctx);

    if let Some(search) = input.search.as_deref().map(str::trim).filter(|search| !search.is_empty()) {
        let conditions: Vec<Condition> = search_columns.iter().filter_map(|column| R::search(column, search)).collect();
        if !conditions.is_empty() {
            query = query.filter(db::any(conditions));
        }
    }

    for (column, value) in &input.filters {
        if R::has_column(column) {
            query = query.filter(col(qualified::<R>(column)).eq(crate::routes::scalar(value)));
        }
    }

    for (field, expression) in &input.column_filters {
        if let Some(condition) = column_filter_condition(&qualified::<R>(field), &crate::routes::scalar(expression)) {
            query = query.filter(condition);
        }
    }

    let total = query.count().await?;

    let query = match &input.sort {
        Some(sort) => {
            let column = col(qualified::<R>(sort));
            query.order_by(if input.ascending { column.asc() } else { column.desc() }).order_by(qualified::<R>("id"))
        }
        None => query.order_by(col(qualified::<R>("id")).desc()),
    };

    let rows = crate::table::rows(&query.for_page(input.page, input.per_page)).await?;
    let rows = rows.into_iter().map(|row| R::row(row)).collect();

    Ok(Page { rows, total, page: input.page, per_page: input.per_page })
}

fn qualified<R: Resource>(column: &str) -> String {
    format!("{}.{column}", R::TABLE)
}

/// A column filter expression as a condition (PHP `ColumnFilterParser::applyText`).
fn column_filter_condition(column: &str, raw: &str) -> Option<Condition> {
    match raw.trim() {
        "" => return None,
        "=" => return Some(col(column).is_null() | col(column).eq("")),
        "!=" | "<>" => return Some(col(column).is_not_null() & col(column).ne("")),
        _ => {}
    }

    let trimmed = raw.trim_start();
    for (operator, length) in [(">=", 2), ("<=", 2), ("!=", 2), ("<>", 2), ("=", 1), (">", 1), ("<", 1)] {
        if let Some(rest) = trimmed.strip_prefix(operator) {
            let value = rest.trim().to_owned();
            if value.is_empty() {
                return None;
            }
            let _ = length;
            return Some(match operator {
                ">=" => col(column).ge(value),
                "<=" => col(column).le(value),
                "!=" | "<>" => col(column).ne(value),
                "=" => col(column).eq(value),
                ">" => col(column).gt(value),
                _ => col(column).lt(value),
            });
        }
    }

    Some(col(column).contains(raw.trim()))
}

/// The query of $R a list starts from, for a module's own search hook.
pub fn base<R: Resource>(ctx: &Ctx) -> Builder {
    R::query(ctx)
}
