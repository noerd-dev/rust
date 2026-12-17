//! The REST API of every resource that opens it (PHP `ResourceApiController`, `MembershipTokens`,
//! `ActAsResourceApiUser`): `/api/resources/{plural}`, as the person behind a membership token.

use laravel::axum::Json;
use laravel::db::{self, col};
use laravel::http::{IntoResponse, Request, Response, StatusCode};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::ctx::Ctx;
use crate::models::NoerdUser;
use crate::resources::call::{API, Call, ResourceContext};
use crate::resources::definition::Operation;
use crate::resources::{self, ResourceError, gateway};

const PREFIX: &str = "noerd_";

pub const BASE: &str = "/api/resources";

fn message(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "message": message.into() }))).into_response()
}

/// PHP `MembershipTokens::find()`: the person and tenant of a membership whose token hash matches.
async fn membership(token: &str) -> laravel::Result<Option<(NoerdUser, i64)>> {
    if !token.starts_with(PREFIX) {
        return Ok(None);
    }
    let hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    let row = crate::table::first(&db::table("noerd_users_tenants").select(["user_id", "tenant_id"]).filter(col("api_token").eq(hash))).await?;
    let Some(row) = row else { return Ok(None) };
    let user_id = row.get("user_id").and_then(Value::as_i64).unwrap_or_default();
    let tenant_id = row.get("tenant_id").and_then(Value::as_i64).unwrap_or_default();
    Ok(NoerdUser::find(user_id).await?.map(|user| (user, tenant_id)))
}

/// PHP `MembershipTokens::issue()`: a new token for the membership; `None` without one.
pub async fn issue(user_id: i64, tenant_id: i64) -> laravel::Result<Option<String>> {
    let token = format!("{PREFIX}{}", laravel::str::random(48));
    let hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    let updated = db::table("noerd_users_tenants").filter(col("user_id").eq(user_id) & col("tenant_id").eq(tenant_id)).update(laravel::db::values! { api_token: hash }).await?;
    Ok((updated > 0).then_some(token))
}

/// The guard and `ActAsResourceApiUser`: the context of the caller, or the answer that turns them away.
pub(crate) async fn enter(request: &Request) -> laravel::Result<std::result::Result<Ctx, Response>> {
    let Some((user, tenant_id)) = (match request.bearer_token() {
        Some(token) => membership(token).await?,
        None => None,
    }) else {
        return Ok(Err(message(StatusCode::UNAUTHORIZED, "Unauthenticated.")));
    };
    let ctx = Ctx::for_api(request, user, tenant_id).await?;
    if tenant_id == 0 || !ctx.can_access_tenant(tenant_id).await? {
        return Ok(Err(message(StatusCode::FORBIDDEN, ctx.t("Select a tenant in the application first."))));
    }
    Ok(Ok(ctx))
}

fn input(request: &Request) -> Map<String, Value> {
    match request.json::<Value>() {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// PHP `ResourceApiController::run()`: the resource of `{plural}` on the API channel, the errors as JSON.
async fn run<F>(request: Request, work: F) -> laravel::Result<Response>
where
    F: AsyncFnOnce(&Call, &Ctx, &Request) -> resources::Result<Response>,
{
    let ctx = match enter(&request).await? {
        Ok(ctx) => ctx,
        Err(response) => return Ok(response),
    };
    let plural = request.route("plural").unwrap_or_default().to_owned();
    let Some(resource) = resources::by_plural(&plural) else {
        return Ok(message(StatusCode::NOT_FOUND, "Not found."));
    };
    let call = Call::new(resource, ResourceContext::api(&ctx)).await?;
    if !call.opens_channel(API) {
        return Ok(message(StatusCode::NOT_FOUND, "Not found."));
    }
    let label = call.definition.label.clone();
    crate::tenancy::run(call.tenant_id(), async {
        Ok(match work(&call, &ctx, &request).await {
            Ok(response) => response,
            Err(ResourceError::Validation(errors)) => invalid(&ctx, errors),
            Err(ResourceError::Refused(reason)) => message(StatusCode::UNPROCESSABLE_ENTITY, reason),
            Err(ResourceError::Unknown(reason)) => message(StatusCode::NOT_FOUND, reason),
            Err(ResourceError::Conflict(reason)) => message(StatusCode::CONFLICT, reason),
            Err(ResourceError::Forbidden(_)) => message(StatusCode::FORBIDDEN, ctx.t("This action is unauthorized.")),
            Err(ResourceError::NotFound) => message(StatusCode::NOT_FOUND, ctx.t_with("The :record does not exist.", &[("record", ctx.t(&label))])),
            Err(ResourceError::Other(error)) => return Err(error),
        })
    })
    .await
}

/// A failed validation as JSON (PHP `ValidationException`): the first message, how many more, and all by field.
pub(crate) fn invalid(ctx: &Ctx, errors: indexmap::IndexMap<String, Vec<String>>) -> Response {
    let messages: Vec<&String> = errors.values().flatten().collect();
    let mut text = messages.first().map(|message| (*message).clone()).unwrap_or_default();
    if messages.len() > 1 {
        let more = messages.len() - 1;
        let key = if more == 1 { "(and :count more error)" } else { "(and :count more errors)" };
        text = format!("{text} {}", ctx.t_with(key, &[("count", more.to_string())]));
    }
    (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": text, "errors": errors }))).into_response()
}

fn id_of(request: &Request) -> Map<String, Value> {
    gateway::id_identifier(request.route("id").unwrap_or_default())
}

/// PHP `ResourceGateway::written()`: the read shape, or only the id where the channel reads no record.
async fn written(call: &Call, record: &resources::Record) -> resources::Result<Value> {
    if gateway::offers_on(call, Operation::Get) {
        gateway::authorize(call, Operation::Get).await?;
        return Ok(Value::Object(gateway::shape(call, record).await?));
    }
    Ok(json!({ "id": record.get("id").cloned().unwrap_or(Value::Null) }))
}

fn with_answer(call: &Call, mut body: Map<String, Value>) -> Value {
    if let Some(answer) = call.take_answer() {
        body.insert("answer".into(), json!({ "message": answer, "lines": [], "link": Value::Null }));
    }
    Value::Object(body)
}

/// `GET /api/resources/{plural}`.
pub async fn index(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, ctx: &Ctx, _request: &Request| {
        let mut input = Map::new();
        for key in ["search", "view", "sort", "direction", "page", "per_page", "filters", "column_filters"] {
            if let Some(value) = ctx.query.get(key) {
                input.insert(key.to_owned(), value.clone());
            }
        }
        let columns: Option<Vec<String>> = ctx
            .query_string("columns")
            .filter(|columns| !columns.is_empty())
            .map(|columns| columns.split(',').filter(|column| !column.is_empty()).map(str::to_owned).collect());
        let page = gateway::rows(call, &input, columns.as_deref(), &[]).await?;
        let last_page = page.last_page();
        Ok(Json(json!({
            "data": page.rows,
            "meta": { "total": page.total, "page": page.page, "per_page": page.per_page, "last_page": last_page },
        }))
        .into_response())
    })
    .await
}

/// `GET /api/resources/{plural}/{id}`.
pub async fn show(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, _ctx: &Ctx, request: &Request| {
        let record = gateway::read(call, &id_of(request)).await?;
        Ok(Json(json!({ "data": record })).into_response())
    })
    .await
}

/// `POST /api/resources/{plural}`.
pub async fn store(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, _ctx: &Ctx, request: &Request| {
        let record = gateway::create(call, &input(request)).await?;
        let mut body = Map::new();
        body.insert("data".into(), written(call, &record).await?);
        Ok((StatusCode::CREATED, Json(with_answer(call, body))).into_response())
    })
    .await
}

/// `PUT|PATCH /api/resources/{plural}/{id}`.
pub async fn update(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, _ctx: &Ctx, request: &Request| {
        let mut data = input(request);
        data.remove("id");
        let record = gateway::update(call, &id_of(request), &data).await?;
        let mut body = Map::new();
        body.insert("data".into(), written(call, &record).await?);
        Ok(Json(with_answer(call, body)).into_response())
    })
    .await
}

/// `DELETE /api/resources/{plural}/{id}`.
pub async fn destroy(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, _ctx: &Ctx, request: &Request| {
        gateway::delete(call, &id_of(request)).await?;
        Ok(StatusCode::NO_CONTENT.into_response())
    })
    .await
}

/// `GET /api/resources/{plural}/schema` (PHP `ResourceDescriber::schema()`).
pub async fn schema(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, ctx: &Ctx, _request: &Request| {
        if !call.reaches(None).await? {
            return Err(ResourceError::Forbidden(String::new()));
        }
        let layout = call.layout(&Value::Null);
        let reactive = call.resource.reactions();
        let mut fields = Vec::new();
        for field in call.input_fields(&layout, false, true) {
            let mut described = field.describe();
            let name = field.name.clone();
            let shown = layout.fields.get(&name).cloned().unwrap_or(Value::Null);
            if let Some(map) = described.as_object_mut() {
                if reactive.contains(&name.as_str()) {
                    map.insert("reactive".into(), json!(true));
                }
                if layout.required.contains(&name) {
                    map.insert("required".into(), json!(true));
                }
                if layout.readonly.contains(&name) {
                    map.insert("read_only".into(), json!(true));
                }
                if let Some(default) = layout.defaults.get(&name) {
                    map.insert("default".into(), default.clone());
                }
                if offers_options(&field, &shown) {
                    map.insert("has_options".into(), json!(true));
                } else {
                    let inline = inline_options(ctx, &shown);
                    if !inline.is_empty() && field.values.is_empty() {
                        map.insert("values".into(), Value::Array(inline.iter().map(|option| option["value"].clone()).collect()));
                    }
                }
                if let Some(label) = layout.labels.get(&name) {
                    map.insert("label".into(), label.clone());
                }
            }
            fields.push(described);
        }
        let mut operations = Vec::new();
        for operation in call.definition.operations.clone() {
            if call.offers(operation).await? && call.permits(operation).await? {
                operations.push(operation.as_str());
            }
        }
        let mut views = Map::new();
        for (key, title) in call.views() {
            let list = call.list(Some(&key))?;
            views.insert(key.clone(), json!({ "title": title, "search": list.search_columns, "columns": gateway::list_columns(call, Some(&key))? }));
        }
        let mut actions = Vec::new();
        for action in call.actions() {
            if !call.permitted_for(action.permission).await? {
                continue;
            }
            actions.push(json!({
                "name": action.name,
                "description": action.description,
                "needs_record": action.needs_record,
                "kind": if action.opens_dialog() { "dialog" } else { "direct" },
                "confirm": action.confirm.map(|confirm| ctx.t(confirm)),
                "fields": [],
            }));
        }
        let list = call.list(None)?;
        Ok(Json(json!({ "data": {
            "type": call.key(),
            "plural": call.definition.plural,
            "label": call.definition.label,
            "about": call.definition.about,
            "operations": operations,
            "fields": fields,
            "search": list.search_columns,
            "views": if views.is_empty() { json!([]) } else { Value::Object(views) },
            "sort": call.sort_columns(None)?,
            "filters": call.list_filters().iter().map(resources::field::Field::describe).collect::<Vec<_>>(),
            "actions": actions,
        } }))
        .into_response())
    })
    .await
}

fn offers_options(field: &resources::field::Field, shown: &Value) -> bool {
    field.reference.is_some() || field.has_options() || crate::resources::layout::picklist(shown).is_some_and(crate::picklists::has)
}

fn inline_options(ctx: &Ctx, shown: &Value) -> Vec<Value> {
    let Some(rows) = crate::resources::layout::option_rows(shown) else { return Vec::new() };
    let mut options = Vec::new();
    for option in rows.as_array().cloned().unwrap_or_default() {
        let (value, label) = match &option {
            Value::Object(map) => (map.get("value").cloned().unwrap_or(Value::Null), map.get("label").cloned()),
            other => (other.clone(), None),
        };
        if value.is_null() || value.is_array() || value.is_object() {
            continue;
        }
        let label = label.map(|label| crate::routes::scalar(&label)).unwrap_or_else(|| crate::routes::scalar(&value));
        options.push(json!({ "value": value, "label": ctx.t(&label) }));
    }
    options
}

/// `GET /api/resources/{plural}/options/{field}` (PHP `ResourceDescriber::options()`).
pub async fn options(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, ctx: &Ctx, request: &Request| {
        if !(call.permits(Operation::Get).await? || call.permits(Operation::Create).await?) {
            return Err(ResourceError::Forbidden(String::new()));
        }
        let name = request.route("field").unwrap_or_default().to_owned();
        let search = ctx.query_string("search").filter(|search| !search.is_empty());
        let layout = call.layout(&Value::Null);
        let Some(field) = call.input_fields(&layout, false, true).into_iter().find(|field| field.name == name) else {
            return Err(ResourceError::Unknown(format!("The resource [{}] has no field [{name}].", call.key())));
        };
        let shown = layout.fields.get(&name).cloned().unwrap_or(Value::Null);
        if let Some(target) = &field.reference {
            let Some(resource) = resources::get(target) else { return Ok(Json(json!({ "data": [] })).into_response()) };
            let target_call = Call::new(resource, ResourceContext::api(ctx)).await?;
            let mut input = Map::new();
            input.insert("search".into(), json!(search));
            input.insert("per_page".into(), json!(gateway::MAX_PER_PAGE));
            gateway::authorize(&target_call, Operation::List).await?;
            let page = gateway::page(&target_call, &input, None).await?;
            let rows: Vec<Value> = page.rows.iter().map(|record| json!({ "value": record.get("id"), "label": title_of(record) })).collect();
            return Ok(Json(json!({ "data": rows })).into_response());
        }
        let declared = match crate::resources::layout::picklist(&shown) {
            Some(picklist) => crate::picklists::options(picklist, crate::picklists::PicklistCall { search: search.clone(), ..crate::picklists::PicklistCall::new(ctx) }).await?.map(|rows| crate::picklists::normalize(&Value::Array(rows))),
            None => field.options_for(ctx).await?,
        };
        let data = match declared {
            Some(rows) => Value::Array(rows),
            None if !field.values.is_empty() => Value::Array(field.values.iter().map(|value| json!({ "value": value, "label": ctx.t(value) })).collect()),
            None => Value::Array(inline_options(ctx, &shown)),
        };
        Ok(Json(json!({ "data": data })).into_response())
    })
    .await
}

/// The title of a record a reference option shows: its name, else its title, else its id.
fn title_of(record: &resources::Record) -> String {
    ["name", "title", "label"]
        .iter()
        .find_map(|column| record.get(*column).filter(|value| !value.is_null()).map(crate::routes::scalar).filter(|title| !title.is_empty()))
        .unwrap_or_else(|| format!("#{}", record.get("id").map(crate::routes::scalar).unwrap_or_default()))
}

/// `POST /api/resources/{plural}/preview/{field}`.
pub async fn preview(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, _ctx: &Ctx, request: &Request| {
        let mut values = input(request);
        let id = values.remove("id").filter(|id| !id.is_null()).map(|id| crate::routes::scalar(&id));
        let changed = request.route("field").unwrap_or_default().to_owned();
        let record = match &id {
            Some(id) => Some(gateway::get(call, &gateway::id_identifier(id)).await?),
            None => None,
        };
        let preview = gateway::preview(call, values, &changed, record.as_ref()).await?;
        Ok(Json(json!({ "data": Value::Object(preview) })).into_response())
    })
    .await
}

/// `POST /api/resources/{plural}[/{id}]/{actions|dialogs}/{name}` (PHP `ResourceApiController::act()`): a dialog
/// this port runs on no machine channel yet answers as unknown.
pub async fn act(auth: laravel::auth::Auth<crate::models::NoerdUser>, request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, ctx: &Ctx, request: &Request| {
        let dialog = request.route("dialog").is_some();
        let name = request.route("action").or_else(|| request.route("dialog")).unwrap_or_default().to_owned();
        let Some(action) = call.actions().into_iter().find(|action| action.name == name && action.runs_on(API)) else {
            return Err(ResourceError::Unknown(format!("The resource [{}] has no action [{name}].", call.key())));
        };
        if action.opens_dialog() != dialog {
            return Ok(crate::errors::abort(request, StatusCode::NOT_FOUND));
        }
        if action.opens_dialog() {
            return Err(ResourceError::Unknown(format!("The resource [{}] has no action [{name}].", call.key())));
        }
        if !call.reaches(None).await? || !call.permitted_for(action.permission).await? {
            return Err(ResourceError::Forbidden(ctx.t("This action is unauthorized.")));
        }
        let record = match (action.needs_record, request.route("id")) {
            (true, Some(id)) => Some(gateway::find(call, &gateway::id_identifier(id)).await?),
            (true, None) => return Err(ResourceError::NotFound),
            (false, _) => None,
        };
        let input = Map::new();
        let step = resources::Step { auth: &auth, request, input: &input };
        let answer = call.resource.run_action(call, &name, record.as_ref(), &step).await?;
        let data = match (&answer.message, &answer.url, &record) {
            (None, None, Some(record)) => {
                let fresh = gateway::find(call, &gateway::id_identifier(&crate::routes::scalar(record.get("id").unwrap_or(&Value::Null)))).await.unwrap_or_else(|_| record.clone());
                written(call, &fresh).await?
            }
            _ => {
                let mut answered = Map::new();
                if let Some(message) = answer.message {
                    answered.insert("message".into(), json!(message));
                }
                if let Some(url) = answer.url {
                    answered.insert("url".into(), json!(url));
                }
                if answered.is_empty() { json!([]) } else { Value::Object(answered) }
            }
        };
        Ok(Json(json!({ "data": data })).into_response())
    })
    .await
}

/// `GET /api/resources/{plural}[/{id}]/lookups/{lookup}`: likewise for lookups.
pub async fn look_up(request: Request) -> laravel::Result<Response> {
    run(request, async |call: &Call, _ctx: &Ctx, request: &Request| {
        let name = request.route("lookup").unwrap_or_default().to_owned();
        if !call.lookups().iter().any(|lookup| lookup.name == name) {
            return Err(ResourceError::Unknown(format!("The resource [{}] offers no lookup [{name}].", call.key())));
        }
        Err(ResourceError::NotFound)
    })
    .await
}
