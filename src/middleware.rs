//! The middleware of the noerd pages (PHP `NoerdAuthenticate`, `NoerdRedirectIfAuthenticated`,
//! `EnsureTenantMembership`, `FollowTenantSelection`).

use laravel::http::{IntoResponse, Next, Redirect, Request, Response, StatusCode, middleware};
use serde_json::json;

use crate::ctx::{Ctx, FRAME_HEADER, INTENDED_URL};
use crate::models::NoerdUser;

/// The header the client names the tenant its page was rendered in.
pub const TENANT_HEADER: &str = "x-noerd-tenant";

/// Send guests to the login page, remembering where they were going. A frame, and an Inertia write, get a 401: the
/// client keeps the page and what was entered on it.
#[middleware]
pub async fn noerd_authenticate(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        return Ok(next.run(request).await);
    }

    let safe = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    if frame_of(&request).is_some() || (request.header("x-inertia").is_some() && !safe) {
        laravel::abort!(401);
    }
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok((StatusCode::UNAUTHORIZED, laravel::http::Json(json!({ "message": "Unauthenticated." }))).into_response());
    }

    let login = crate::routes::url("noerd.login", &Default::default()).unwrap_or_else(|| "/noerd/login".to_owned());
    if request.method().as_str() == "GET" {
        request.session()?.put(INTENDED_URL, request.full_url());
    }

    Ok(Redirect::to(login).into_response())
}

/// Send signed-in people away from the guest pages.
#[middleware]
pub async fn redirect_if_noerd_authenticated(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        let home = crate::routes::url("noerd.apps", &Default::default()).unwrap_or_else(|| "/noerd/apps".to_owned());
        return Ok(Redirect::to(home).into_response());
    }

    Ok(next.run(request).await)
}

/// A selected tenant the person may no longer work in gives way to their first.
#[middleware]
pub async fn ensure_tenant_membership(request: Request, next: Next) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;

    if let (Some(_), Some(selected)) = (&ctx.user, ctx.tenant_id())
        && !ctx.can_access_tenant(selected).await?
    {
        let first = ctx.accessible_tenant_ids().await?.first().copied();
        ctx.select_tenant(first).await?;
        ctx.select_app(None);
    }

    Ok(next.run(request).await)
}

/// A page rendered in another tenant than the selected one: a visit goes to the start page of the selected tenant,
/// a write is refused (PHP `FollowTenantSelection`).
#[middleware]
pub async fn follow_tenant_selection(request: Request, next: Next) -> laravel::Result<Response> {
    let sent = request.header(TENANT_HEADER).map(str::to_owned).filter(|sent| !sent.is_empty());
    let ctx = Ctx::from(&request).await?;
    let current = ctx.tenant_id();

    let (Some(sent), Some(current)) = (sent, current) else {
        return Ok(next.run(request).await);
    };
    if sent.parse::<i64>().ok() == Some(current) {
        return Ok(next.run(request).await);
    }

    let visit = request.header("x-inertia").is_some();
    let safe = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    if !visit && safe {
        return Ok(next.run(request).await);
    }

    let company: Option<String> = laravel::db::table("noerd_tenants").filter(laravel::db::col("id").eq(current)).value("name").await?;
    let company = company.unwrap_or_default();
    let message = if safe {
        ctx.t_with("You now work in :company.", &[("company", company)])
    } else {
        ctx.t_with("You switched to :company in the meantime — nothing was saved.", &[("company", company)])
    };
    let location = crate::tenancy::start_page(&ctx, current).await?;
    laravel::inertia::flash("error", message.clone())?;

    if visit || (!request.wants_json() && frame_of(&request).is_none()) {
        return Ok(laravel::inertia::location(&location)?.into_response());
    }

    Ok((StatusCode::CONFLICT, laravel::http::Json(json!({ "message": message, "conflict": true, "location": location }))).into_response())
}

/// `modal` or `embed` when the request renders a frame (PHP `Frame::kind`).
pub fn frame_of(request: &Request) -> Option<&'static str> {
    match request.header(FRAME_HEADER) {
        Some("modal") => Some("modal"),
        Some("embed") => Some("embed"),
        _ => None,
    }
}
