//! The apps launcher and what the shell posts: opening an app, switching the
//! tenant and folding the sidebar (PHP `AppsController`,
//! `TenantSwitchController`, `ShellStateController`, `NoTenantController`).

use laravel::http::{IntoResponse, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia};
use serde_json::{Value, json};

use crate::ctx::{Ctx, HOME_APP, SELECTED_TENANT};

fn url(name: &str) -> String {
    crate::routes::url(name, &Default::default()).unwrap_or_else(|| "/".to_owned())
}

pub async fn apps(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = &ctx.user else {
        laravel::abort!(401);
    };

    let valid = match ctx.tenant_id() {
        Some(tenant_id) => user.can_access_tenant(tenant_id).await?,
        None => false,
    };
    if !valid {
        let Some(first) = user.accessible_tenant_ids().await?.first().copied() else {
            return Ok(Redirect::to(url("noerd.no-tenant")).into_response());
        };
        ctx.session.put(SELECTED_TENANT, first);
        user.select_tenant(Some(first)).await?;
    }

    ctx.select_app(Some(HOME_APP));
    let apps = crate::shell::apps(&ctx).await?;

    Ok(inertia::render("noerd/Apps", json!({ "apps": apps, "widgets": [] })).into_response())
}

pub async fn open(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let wanted = request.route("app").unwrap_or_default().to_lowercase();
    let Some(tenant_id) = ctx.tenant_id() else {
        laravel::abort!(403);
    };

    let Some(app) = crate::shell::tenant_apps(tenant_id).await?.into_iter().find(|app| app.name.to_lowercase() == wanted) else {
        laravel::abort!(403);
    };
    if app.is_hidden || !app.is_active {
        laravel::abort!(403);
    }
    let Some(target) = crate::routes::url(&app.route, &Default::default()) else {
        laravel::abort!(404);
    };

    ctx.select_app(Some(&app.name));

    Ok(Redirect::to(target).status(StatusCode::SEE_OTHER).into_response())
}

#[laravel::input]
pub struct TenantInput {
    tenant: i64,
}

pub async fn switch_tenant(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let input: TenantInput = request.parse()?;
    let Some(user) = &ctx.user else {
        laravel::abort!(401);
    };
    if !user.can_access_tenant(input.tenant).await? {
        laravel::abort!(403);
    }

    ctx.session.put(SELECTED_TENANT, input.tenant);
    user.select_tenant(Some(input.tenant)).await?;
    inertia.clear_history();

    Ok(Redirect::to(switch_target(&ctx, input.tenant).await?).status(StatusCode::SEE_OTHER).into_response())
}

/// The page the switch returns to: the page it came from, else the selected
/// app's start page in the new tenant, else the apps.
async fn switch_target(ctx: &Ctx, tenant_id: i64) -> laravel::Result<String> {
    if let Some(referer) = &ctx.referer {
        let relative = ctx.relative(referer);
        let path = relative.split(['?', '#']).next().unwrap_or_default();
        if path.trim_matches('/') != "" && path.starts_with('/') {
            return Ok(path.to_owned());
        }
    }

    if let Some(selected) = ctx.selected_app() {
        let app = crate::shell::tenant_apps(tenant_id).await?.into_iter().find(|app| app.name.eq_ignore_ascii_case(&selected));
        if let Some(app) = app.filter(crate::shell::AssignedApp::is_installed)
            && let Some(target) = crate::routes::url(&app.route, &Default::default())
        {
            return Ok(target);
        }
    }

    Ok(url("noerd.apps"))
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
