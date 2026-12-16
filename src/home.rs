//! The apps launcher and what the shell posts: opening an app, switching the
//! tenant and folding the sidebar (PHP `AppsController`,
//! `TenantSwitchController`, `ShellStateController`, `NoTenantController`).

use laravel::http::{IntoResponse, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia};
use serde_json::{Value, json};

use crate::ctx::{Ctx, HOME_APP};

fn url(name: &str) -> String {
    crate::routes::url(name, &Default::default()).unwrap_or_else(|| "/".to_owned())
}

pub async fn apps(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    if ctx.user.is_none() {
        laravel::abort!(401);
    }

    let valid = match ctx.tenant_id() {
        Some(tenant_id) => ctx.can_access_tenant(tenant_id).await?,
        None => false,
    };
    if !valid {
        let Some(first) = ctx.accessible_tenant_ids().await?.first().copied() else {
            return Ok(Redirect::to(url("noerd.no-tenant")).into_response());
        };
        ctx.select_tenant(Some(first)).await?;
    }

    ctx.select_app(Some(HOME_APP));
    let apps = crate::shell::apps(&ctx).await?;
    let widgets = crate::dashboard_widgets::present(&ctx).await?;

    Ok(inertia::render("noerd/Apps", json!({ "apps": apps, "widgets": widgets })).into_response())
}

pub async fn open(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let wanted = request.route("app").unwrap_or_default().to_lowercase();
    let Some(tenant_id) = ctx.tenant_id() else {
        laravel::abort!(403);
    };

    let Some(assigned) = crate::models::apps_of(tenant_id).await?.into_iter().find(|assigned| assigned.app.name.to_lowercase() == wanted) else {
        laravel::abort!(403);
    };
    if assigned.is_hidden || !assigned.app.is_active || !crate::shell::can_access_app(&ctx, &assigned.app.name).await? {
        laravel::abort!(403);
    }
    let route = assigned.app.route.clone().unwrap_or_default();
    if !crate::routes::has(&route) {
        laravel::abort!(404);
    }

    ctx.select_app(Some(&assigned.app.name));
    let target = crate::routes::url(&route, &Default::default()).unwrap_or_else(|| url("noerd.apps"));

    Ok(Redirect::to(target).into_response())
}

#[laravel::input]
pub struct TenantInput {
    tenant: i64,
}

pub async fn switch_tenant(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let input: TenantInput = request.parse()?;
    if !ctx.can_access_tenant(input.tenant).await? {
        laravel::abort!(403);
    }

    ctx.select_tenant(Some(input.tenant)).await?;
    inertia.clear_history();

    Ok(Redirect::to(switch_target(&ctx, input.tenant).await?).into_response())
}

/// The page the switch returns to: the noerd page it came from, else the start page of the tenant.
async fn switch_target(ctx: &Ctx, tenant_id: i64) -> laravel::Result<String> {
    if let Some(referer) = &ctx.referer {
        let relative = ctx.relative(referer);
        let path = relative.split(['?', '#']).next().unwrap_or_default();
        if path.trim_matches('/') != "" && crate::routes::owns_path(path) {
            return Ok(format!("/{}", path.trim_start_matches('/')));
        }
    }

    crate::tenancy::start_page(ctx, tenant_id).await
}

pub async fn shell_state(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let state: Value = request.json().unwrap_or(Value::Null);
    let flag = |value: &Value| match value {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => Some(number.as_i64() == Some(1)),
        Value::String(text) => match text.as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        },
        _ => None,
    };

    if let Some(visible) = state.get("sidebar").and_then(flag) {
        crate::shell::set_sidebar_visible(&ctx, visible);
    }
    if let Some(visible) = state.get("appbar").and_then(flag) {
        crate::shell::set_app_bar_visible(&ctx, visible);
    }
    if let Some(block) = state.get("block")
        && let (Some(title), Some(visible)) = (block.get("title").and_then(Value::as_str), block.get("visible").and_then(flag))
    {
        crate::shell::set_block_visible(&ctx, title, visible);
    }

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn no_tenant() -> Response {
    inertia::render("noerd/NoTenant", json!({ "logoutUrl": url("noerd.logout") })).into_response()
}
