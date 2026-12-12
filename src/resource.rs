//! A resource over one table and its routes (PHP `Route::noerdResource`,
//! `ResourceController`, `ResourceForm`): the list, the detail of a new or
//! existing record, and the writes.
//!
//! A write from a frame (a modal or an embedded tab) is answered with JSON —
//! `{redirect, flash}`, or 422 `{message, errors}` — a write of a full page
//! with a redirect (PHP `Frame::answer`).

use std::future::Future;

use laravel::db::{self, Builder, Condition, col};
use laravel::http::{IntoResponse, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia, ValidationErrors};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::list::ListInput;

pub trait Resource: Sized + Send + Sync + 'static {
    /// The resource's key (`customer`).
    const KEY: &'static str;
    /// The name prefix of its routes (`customers`).
    const ROUTE: &'static str;
    /// The URI of its list (`/customers`).
    const URI: &'static str;
    const TABLE: &'static str;
    /// The columns of the table.
    const COLUMNS: &'static [&'static str];
    /// The list YAML (`customer::customers-list`).
    const LIST: &'static str;
    /// The detail YAML (`customer::customer-detail`).
    const DETAIL: &'static str;
    /// The Inertia page of the list (`customer/CustomersList`).
    const LIST_PAGE: &'static str;
    /// The Inertia page of a record (`customer/CustomerDetail`).
    const DETAIL_PAGE: &'static str;
    /// The query parameters that narrow the records (`customer_id`).
    const SCOPES: &'static [&'static str] = &[];
    /// The column holding the tenant, `None` for records the tenants share.
    const TENANT_COLUMN: Option<&'static str> = Some("tenant_id");

    fn has_column(column: &str) -> bool {
        Self::COLUMNS.contains(&column)
    }

    /// The records the person may see.
    fn query(ctx: &Ctx) -> Builder {
        let query = db::table(Self::TABLE).select([format!("{}.*", Self::TABLE)]);

        match Self::TENANT_COLUMN {
            Some(column) => query.filter(col(format!("{}.{column}", Self::TABLE)).eq(ctx.tenant_id().unwrap_or(0))),
            None => query,
        }
    }

    /// The condition a search of $term in the searchable column $column adds.
    fn search(column: &str, term: &str) -> Option<Condition> {
        Self::has_column(column).then(|| col(format!("{}.{column}", Self::TABLE)).contains(term))
    }

    /// Change what a list asks for (PHP `ResourceListing::querying`).
    fn querying(_ctx: &Ctx, _input: &mut ListInput) {}

    /// A list row from its table row.
    fn row(row: Map<String, Value>) -> Map<String, Value> {
        row
    }

    /// Change the rows of a list page (PHP `ResourceListing::loaded`).
    fn loaded_rows(_ctx: &Ctx, rows: Vec<Map<String, Value>>) -> impl Future<Output = laravel::Result<Vec<Map<String, Value>>>> + Send {
        async move { Ok(rows) }
    }

    /// The read shape of a record: its columns without the tenant, the
    /// timestamps in ATOM, its `version`.
    fn record(_ctx: &Ctx, row: Map<String, Value>) -> impl Future<Output = laravel::Result<Map<String, Value>>> + Send {
        async move { Ok(read_shape(row, Self::TENANT_COLUMN)) }
    }

    /// Change a record before it is shown (PHP `ResourceForm::loaded`).
    fn loaded(_ctx: &Ctx, record: Map<String, Value>, _model_id: Option<&str>) -> impl Future<Output = laravel::Result<Map<String, Value>>> + Send {
        async move { Ok(record) }
    }

    /// Store $data as the record $id, a new one without: its id, or why not.
    fn save(ctx: &Ctx, id: Option<i64>, data: Map<String, Value>) -> impl Future<Output = laravel::Result<Result<i64, ValidationErrors>>> + Send;

    fn delete(ctx: &Ctx, id: i64) -> impl Future<Output = laravel::Result<()>> + Send {
        let query = Self::query(ctx).filter(col(format!("{}.id", Self::TABLE)).eq(id));
        async move {
            db::table(Self::TABLE).filter(col("id").is_in(query.select(["id"]).pluck::<i64>("id").await?)).delete().await?;
            Ok(())
        }
    }
}

/// $row without the tenant column, its timestamps as ATOM, with `version`.
pub fn read_shape(mut row: Map<String, Value>, tenant_column: Option<&str>) -> Map<String, Value> {
    if let Some(column) = tenant_column {
        row.remove(column);
    }

    for key in ["created_at", "updated_at"] {
        if let Some(Value::String(text)) = row.get(key)
            && let Some(atom) = crate::table::atom(text)
        {
            row.insert(key.to_owned(), json!(atom));
        }
    }

    if let Some(Value::String(json)) = row.get("custom_attributes") {
        let parsed = serde_json::from_str::<Value>(json).unwrap_or(Value::Null);
        row.insert("custom_attributes".to_owned(), parsed);
    }
    if matches!(row.get("custom_attributes"), Some(Value::Null)) {
        row.insert("custom_attributes".to_owned(), json!([]));
    }

    let version = row.get("updated_at").cloned().unwrap_or(Value::Null);
    row.insert("version".to_owned(), version);
    row
}

/// The scope of a request: the query parameters of $R's scopes, as integers.
pub fn scope<R: Resource>(ctx: &Ctx) -> Map<String, Value> {
    R::SCOPES
        .iter()
        .filter_map(|name| {
            let value = ctx.query_string(name)?;
            let value = value.parse::<i64>().map_or(Value::String(value), Value::from);
            Some(((*name).to_owned(), value))
        })
        .collect()
}

/// Register the routes of $R (PHP `Route::noerdResource`).
pub fn routes<R: Resource>(router: &mut laravel::routing::Router) {
    let name = |action: &str| format!("{}.{action}", R::ROUTE);
    let uri = |suffix: &str| format!("{}{suffix}", R::URI);

    crate::routes::name(&name("index"), "GET", &uri(""));
    router.get(&uri(""), index::<R>);
    crate::routes::name(&name("create"), "GET", &uri("/create"));
    router.get(&uri("/create"), create::<R>);
    crate::routes::name(&name("store"), "POST", &uri(""));
    router.post(&uri(""), store::<R>);
    crate::routes::name(&name("show"), "GET", &uri("/{modelId}"));
    router.get(&uri("/{modelId}"), show::<R>);
    crate::routes::name(&name("update"), "PUT", &uri("/{modelId}"));
    router.put(&uri("/{modelId}"), update::<R>);
    router.patch(&uri("/{modelId}"), update::<R>);
    crate::routes::name(&name("destroy"), "DELETE", &uri("/{modelId}"));
    router.delete(&uri("/{modelId}"), destroy::<R>);
    crate::routes::name(&name("edit"), "GET", &uri("/{modelId}/edit"));
    router.get(&uri("/{modelId}/edit"), edit::<R>);
}

pub async fn index<R: Resource>(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let list = crate::list::present::<R>(&ctx).await?;

    Ok(inertia::render(R::LIST_PAGE, json!({ "list": list })).into_response())
}

pub async fn create<R: Resource>(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let detail = detail::<R>(&ctx, None, false).await?;

    Ok(inertia::render(R::DETAIL_PAGE, json!({ "detail": detail })).into_response())
}

pub async fn show<R: Resource>(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let id = model_id(&request)?;
    let detail = detail::<R>(&ctx, Some(id), true).await?;

    Ok(inertia::render(R::DETAIL_PAGE, json!({ "detail": detail })).into_response())
}

pub async fn edit<R: Resource>(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let id = model_id(&request)?;
    let detail = detail::<R>(&ctx, Some(id), false).await?;

    Ok(inertia::render(R::DETAIL_PAGE, json!({ "detail": detail })).into_response())
}

fn model_id(request: &Request) -> laravel::Result<i64> {
    match request.route("modelId").and_then(|id| id.parse::<i64>().ok()) {
        Some(id) => Ok(id),
        None => laravel::abort!(404),
    }
}

/// The record $id of $R as the person may see it.
pub async fn find<R: Resource>(ctx: &Ctx, id: i64) -> laravel::Result<Option<Map<String, Value>>> {
    crate::table::first(&R::query(ctx).filter(col(format!("{}.id", R::TABLE)).eq(id))).await
}

/// The props of the detail of $R: `detail`.
pub async fn detail<R: Resource>(ctx: &Ctx, id: Option<i64>, read_only: bool) -> laravel::Result<Value> {
    let scope = scope::<R>(ctx);
    let model_id = id.map(|id| id.to_string());

    let record = match id {
        None => scope.clone(),
        Some(id) => {
            let Some(row) = find::<R>(ctx, id).await? else {
                laravel::abort!(404);
            };
            R::record(ctx, row).await?
        }
    };
    let record = R::loaded(ctx, record, model_id.as_deref()).await?;

    let layout = crate::app_config::detail(R::DETAIL, ctx.selected_app().as_deref()).unwrap_or(Value::Null);
    let mut arguments = scope.clone();
    if let Some(id) = &model_id {
        arguments.insert("modelId".to_owned(), json!(id));
    }
    let route = |action: &str, arguments: &Map<String, Value>| crate::routes::url(&format!("{}.{action}", R::ROUTE), arguments);
    let urls = json!({
        "save": match (read_only, &model_id) {
            (true, _) => None,
            (false, None) => route("store", &scope),
            (false, Some(_)) => route("update", &arguments),
        },
        "destroy": if read_only || model_id.is_none() { None } else { route("destroy", &arguments) },
        "index": route("index", &scope),
    });

    crate::detail::present(ctx, R::KEY, &layout, record, model_id.as_deref(), urls, read_only).await
}

/// The values the request sends for the writable fields of $R's detail.
fn input<R: Resource>(ctx: &Ctx, body: &Value) -> Map<String, Value> {
    let layout = crate::app_config::detail(R::DETAIL, ctx.selected_app().as_deref()).unwrap_or(Value::Null);
    let sent = body.get("record").cloned().unwrap_or(Value::Null);
    let mut data = Map::new();

    for name in crate::detail::writable_fields(&layout) {
        if let Some(value) = crate::link::data_get(&sent, &name) {
            crate::link::data_set(&mut data, &name, value.clone());
        }
    }

    data
}

/// Check $data against the field rules of $R's detail (`required`, `email`).
pub fn validate<R: Resource>(ctx: &Ctx, data: &Map<String, Value>) -> ValidationErrors {
    let layout = crate::app_config::detail(R::DETAIL, ctx.selected_app().as_deref()).unwrap_or(Value::Null);
    crate::detail::validate(ctx, &layout, data)
}

pub async fn store<R: Resource>(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let body = body(&request);
    let mut data = input::<R>(&ctx, &body);
    data.extend(scope::<R>(&ctx));

    let errors = validate::<R>(&ctx, &data);
    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, errors));
    }

    match R::save(&ctx, None, data).await? {
        Ok(id) => {
            let mut arguments = scope::<R>(&ctx);
            arguments.insert("modelId".to_owned(), json!(id));
            let target = crate::routes::url(&format!("{}.edit", R::ROUTE), &arguments).unwrap_or_else(|| R::URI.to_owned());
            Ok(written(&ctx, &inertia, target, ctx.t("Saved")))
        }
        Err(errors) => Ok(invalid(&ctx, &inertia, errors)),
    }
}

pub async fn update<R: Resource>(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let id = model_id(&request)?;
    if find::<R>(&ctx, id).await?.is_none() {
        laravel::abort!(404);
    }

    let body = body(&request);
    let data = input::<R>(&ctx, &body);
    let errors = validate::<R>(&ctx, &data);
    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, errors));
    }

    match R::save(&ctx, Some(id), data).await? {
        Ok(id) => {
            let mut arguments = scope::<R>(&ctx);
            arguments.insert("modelId".to_owned(), json!(id));
            let target = crate::routes::url(&format!("{}.edit", R::ROUTE), &arguments).unwrap_or_else(|| R::URI.to_owned());
            Ok(written(&ctx, &inertia, target, ctx.t("Saved")))
        }
        Err(errors) => Ok(invalid(&ctx, &inertia, errors)),
    }
}

pub async fn destroy<R: Resource>(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let id = model_id(&request)?;
    if find::<R>(&ctx, id).await?.is_none() {
        laravel::abort!(404);
    }

    R::delete(&ctx, id).await?;
    let target = crate::routes::url(&format!("{}.index", R::ROUTE), &scope::<R>(&ctx)).unwrap_or_else(|| R::URI.to_owned());

    Ok(written(&ctx, &inertia, target, ctx.t("Deleted")))
}

/// The JSON body of a write, an empty object without one.
pub fn body(request: &Request) -> Value {
    request.json::<Value>().unwrap_or_else(|_| json!({}))
}

/// The answer to a successful write: JSON for a frame, a redirect otherwise.
pub fn written(ctx: &Ctx, inertia: &Inertia, target: String, message: String) -> Response {
    if ctx.answers_with_data() {
        return laravel::http::Json(json!({ "redirect": target, "flash": { "message": message } })).into_response();
    }

    inertia.flash("message", message);
    Redirect::to(target).status(StatusCode::SEE_OTHER).into_response()
}

/// The answer to a refused write: 422 JSON for a frame, back with the errors otherwise.
pub fn invalid(ctx: &Ctx, inertia: &Inertia, errors: ValidationErrors) -> Response {
    if ctx.answers_with_data() {
        let all: Vec<(String, Vec<String>)> = errors.iter().map(|(field, messages)| (field.to_owned(), messages.to_vec())).collect();
        let first = all.first().and_then(|(_, messages)| messages.first()).cloned().unwrap_or_default();
        let others = all.iter().map(|(_, messages)| messages.len()).sum::<usize>().saturating_sub(1);
        let message = match others {
            0 => first,
            1 => format!("{first} (and 1 more error)"),
            more => format!("{first} (and {more} more errors)"),
        };
        let errors: Map<String, Value> = all.into_iter().map(|(field, messages)| (field, json!(messages))).collect();

        return (StatusCode::UNPROCESSABLE_ENTITY, laravel::http::Json(json!({ "message": message, "errors": errors }))).into_response();
    }

    inertia.back_with_errors(errors).into_response()
}
