//! The language translatable fields are edited in, for this session (PHP `LanguageSwitchController` behind the
//! `setup` middleware).

use laravel::db::{self, col};
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use serde_json::{Value, json};

use crate::ctx::Ctx;

pub async fn select(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(Redirect::to(&crate::routes::url_with("noerd.no-tenant", &[]).unwrap_or_default()).into_response());
    };
    if !ctx.is_admin().await? {
        return Ok(crate::errors::page(StatusCode::FORBIDDEN));
    }
    if ctx.selected_app().is_none() {
        ctx.select_app(Some(crate::tenancy::SETUP_APP));
    }

    let input: Value = request.json().unwrap_or(Value::Null);
    let code = input.get("code").map(crate::routes::scalar).unwrap_or_default();
    let active: Vec<String> = db::table("noerd_languages").filter(col("tenant_id").eq(tenant_id) & col("is_active").eq(true)).pluck("code").await?;
    if active.contains(&code) {
        ctx.session.put(crate::formatting::SELECTED_LANGUAGE, code);
    }

    if request.wants_json() {
        return Ok(Json(json!({ "language": crate::formatting::selected_language_code(&ctx).await? })).into_response());
    }
    Ok(Redirect::back().into_response())
}
