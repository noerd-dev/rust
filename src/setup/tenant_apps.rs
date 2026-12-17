//! The apps of the selected tenant, their order and which the sidebar hides (PHP `TenantAppsController`).

use laravel::db::{self, col, values};
use laravel::http::{IntoResponse, Request, Response};
use laravel::inertia::{self, Inertia};
use serde_json::{Value, json};

use crate::ctx::Ctx;

const PIVOT: &str = "noerd_tenant_app";

/// `GET /noerd/setup/tenant-apps` (`noerd.tenant-apps`).
pub async fn show(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(crate::errors::abort(&request, laravel::http::StatusCode::NOT_FOUND));
    };
    let assigned: Vec<Value> = crate::models::apps_of(tenant_id)
        .await?
        .into_iter()
        .map(|row| json!({ "id": row.app.id, "title": ctx.t(&row.app.title), "icon": row.app.icon, "name": row.app.name, "hidden": row.is_hidden }))
        .collect();
    let props = json!({
        "assigned": assigned,
        "urls": {
            "hidden": crate::routes::url_with("noerd.tenant-apps.hidden", &[]),
            "order": crate::routes::url_with("noerd.tenant-apps.order", &[]),
        },
    });
    Ok(inertia::render("noerd/setup/TenantApps", props).into_response())
}

/// `POST /noerd/setup/tenant-apps/hidden` (`noerd.tenant-apps.hidden`): show or hide the app `app`.
pub async fn hidden(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(crate::errors::abort(&request, laravel::http::StatusCode::NOT_FOUND));
    };
    let input: Value = request.json().unwrap_or(Value::Null);
    let app_id = input.get("app").and_then(|id| crate::format::numeric(id)).map_or(0, |id| id as i64);
    let Some(row) = crate::models::apps_of(tenant_id).await?.into_iter().find(|row| row.app.id == app_id) else {
        return Ok(crate::errors::abort(&request, laravel::http::StatusCode::NOT_FOUND));
    };
    db::table(PIVOT)
        .filter(col("tenant_id").eq(tenant_id) & col("tenant_app_id").eq(row.app.id))
        .update(values! { is_hidden: !row.is_hidden })
        .await?;
    Ok(crate::frame::done(&inertia, &request, None, None, false))
}

/// `POST /noerd/setup/tenant-apps/order` (`noerd.tenant-apps.order`): the apps in the order `apps` names, the rest after.
pub async fn order(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(crate::errors::abort(&request, laravel::http::StatusCode::NOT_FOUND));
    };
    let current: Vec<i64> = crate::models::apps_of(tenant_id).await?.into_iter().map(|row| row.app.id).collect();
    let input: Value = request.json().unwrap_or(Value::Null);
    let sent: Vec<Value> = match input.get("apps") {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Null) | None => Vec::new(),
        Some(other) => vec![other.clone()],
    };
    let mut wanted: Vec<i64> = Vec::new();
    for id in sent.iter().filter_map(|id| crate::format::numeric(id)).map(|id| id as i64) {
        if !wanted.contains(&id) {
            wanted.push(id);
        }
    }
    let mut order: Vec<i64> = wanted.iter().copied().filter(|id| current.contains(id)).collect();
    order.extend(current.iter().copied().filter(|id| !wanted.contains(id)));
    for (position, app_id) in order.iter().enumerate() {
        db::table(PIVOT)
            .filter(col("tenant_id").eq(tenant_id) & col("tenant_app_id").eq(*app_id))
            .update(values! { sort_order: position as i64 })
            .await?;
    }
    Ok(crate::frame::done(&inertia, &request, None, None, false))
}
