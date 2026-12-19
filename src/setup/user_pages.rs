//! The pages of an account beyond its form (PHP `UserPasswordController`, `UserDeleteController`): they belong to
//! the account, not to a tenant.

use indexmap::IndexMap;
use laravel::db::{self, col, values};
use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia, Props};
use serde_json::{Value, json};

use crate::ctx::Ctx;
use crate::models::{NoerdUser, Profile};

fn refuse(status: StatusCode) -> Response {
    crate::errors::page(status)
}

/// PHP `NoerdUserAdministrationService::authorizeTarget()`: the account an administrator may manage.
async fn authorize_target(ctx: &Ctx, model_id: &str) -> laravel::Result<Result<(NoerdUser, NoerdUser), Response>> {
    let Some(admin) = ctx.user.clone() else {
        return Ok(Err(refuse(StatusCode::FORBIDDEN)));
    };
    if !ctx.is_admin().await? {
        return Ok(Err(refuse(StatusCode::FORBIDDEN)));
    }
    let Some(target) = (match model_id.parse::<i64>() {
        Ok(id) => NoerdUser::find(id).await?,
        Err(_) => None,
    }) else {
        return Ok(Err(refuse(StatusCode::NOT_FOUND)));
    };
    if admin.super_admin {
        return Ok(Ok((admin, target)));
    }
    if target.super_admin {
        return Ok(Err(refuse(StatusCode::FORBIDDEN)));
    }
    let administered: Vec<i64> =
        db::table("noerd_users_tenants").filter(col("user_id").eq(admin.id) & col("profile_key").eq(Profile::Admin.key())).pluck("tenant_id").await?;
    let shares = !administered.is_empty() && db::table("noerd_users_tenants").filter(col("user_id").eq(target.id) & col("tenant_id").is_in(administered)).exists().await?;
    if !shares {
        return Ok(Err(refuse(StatusCode::FORBIDDEN)));
    }
    Ok(Ok((admin, target)))
}

/// PHP `canSetPassword()`.
async fn can_set_password(ctx: &Ctx, admin: &NoerdUser, user: &NoerdUser) -> laravel::Result<bool> {
    if !crate::config::password_login() || !ctx.is_admin().await? {
        return Ok(false);
    }
    Ok(admin.super_admin || (user.id == admin.id && !crate::impersonation::active(&ctx.session)))
}

/// PHP `canDeleteAccount()`.
fn can_delete_account(admin: &NoerdUser, user: &NoerdUser) -> bool {
    admin.super_admin && user.id != admin.id && !user.super_admin
}

async fn password_target(ctx: &Ctx, request: &Request) -> laravel::Result<Result<(NoerdUser, NoerdUser), Response>> {
    let model_id = request.route("modelId").unwrap_or_default().to_owned();
    Ok(match authorize_target(ctx, &model_id).await? {
        Ok((admin, user)) if can_set_password(ctx, &admin, &user).await? => Ok((admin, user)),
        Ok(_) => Err(refuse(StatusCode::FORBIDDEN)),
        Err(response) => Err(response),
    })
}

async fn delete_target(ctx: &Ctx, request: &Request) -> laravel::Result<Result<(NoerdUser, NoerdUser), Response>> {
    let model_id = request.route("modelId").unwrap_or_default().to_owned();
    Ok(match authorize_target(ctx, &model_id).await? {
        Ok((admin, user)) if can_delete_account(&admin, &user) => Ok((admin, user)),
        Ok(_) => Err(refuse(StatusCode::FORBIDDEN)),
        Err(response) => Err(response),
    })
}

fn person(user: &NoerdUser) -> Value {
    json!({ "name": user.name, "loginName": user.login_name() })
}

/// `GET /noerd/setup/users/{modelId}/password` (`noerd.user.password`).
pub async fn password_page(request: Request) -> laravel::Result<Response> {
    if !request.route("modelId").is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())) {
        return Ok(crate::errors::not_found(request).await);
    }
    let ctx = Ctx::from(&request).await?;
    let (_, user) = match password_target(&ctx, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    let mut props = Props::new();
    let mut account = person(&user);
    account["loginLabel"] = json!(ctx.t(if crate::config::username_login() { "Username" } else { "Email" }));
    props.insert("user", account);
    // Only a suggestion: nothing is stored until they save.
    props.insert("suggestion", inertia::optional(|| async { laravel::str::password(16) }));
    props.insert("urls", json!({ "save": crate::routes::url_with("noerd.user.password.update", &[("modelId", json!(user.id))]) }));
    Ok(inertia::render("noerd/setup/UserPassword", props).into_response())
}

/// `PUT /noerd/setup/users/{modelId}/password` (`noerd.user.password.update`).
pub async fn update_password(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    if !request.route("modelId").is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())) {
        return Ok(crate::errors::not_found(request).await);
    }
    let ctx = Ctx::from(&request).await?;
    let (_, user) = match password_target(&ctx, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    let input: Value = request.json().unwrap_or(Value::Null);
    let password = input.get("password").cloned().unwrap_or(Value::Null);
    let mut messages: Vec<String> = Vec::new();
    match &password {
        Value::Null => messages.push(crate::validation::line(&ctx.locale, "required", "password")),
        Value::String(text) if text.is_empty() => messages.push(crate::validation::line(&ctx.locale, "required", "password")),
        Value::String(text) => {
            if input.get("password_confirmation") != Some(&password) {
                messages.push(crate::validation::line(&ctx.locale, "confirmed", "password"));
            }
            if text.chars().count() < 8 {
                let rules = vec![("password".to_owned(), vec![crate::validation::Rule::Min(8.0)])];
                if let Err(errors) = crate::validation::validate(&input, &rules, &Default::default(), &Default::default(), &ctx.locale) {
                    messages.extend(errors.into_values().flatten());
                }
            }
        }
        _ => {
            messages.push(crate::validation::line(&ctx.locale, "string", "password"));
            if input.get("password_confirmation") != Some(&password) {
                messages.push(crate::validation::line(&ctx.locale, "confirmed", "password"));
            }
        }
    }
    if !messages.is_empty() {
        let data = crate::frame::expects_data(&request) || request.wants_json();
        return Ok(crate::frame::invalid(&ctx, &inertia, data, IndexMap::from([("password".to_owned(), messages)])));
    }

    let hash = laravel::hash::make(password.as_str().unwrap_or_default()).await?.into_string();
    db::table("noerd_users")
        .filter(col("id").eq(user.id))
        .update(values! { password: hash, remember_token: laravel::str::random(60), updated_at: laravel::now() })
        .await?;
    Ok(crate::frame::done(&inertia, &request, Some(ctx.t("Password saved")), None, false))
}

/// `GET /noerd/setup/users/{modelId}/delete` (`noerd.user.delete`).
pub async fn delete_page(request: Request) -> laravel::Result<Response> {
    if !request.route("modelId").is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())) {
        return Ok(crate::errors::not_found(request).await);
    }
    let ctx = Ctx::from(&request).await?;
    let (_, user) = match delete_target(&ctx, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    // A project with one tenant names none: the account simply loses its access.
    let tenants = if crate::tenancy::multiple() {
        let names: Vec<String> = db::table("noerd_tenants")
            .filter(col("id").is_in(db::table("noerd_users_tenants").select(["tenant_id"]).filter(col("user_id").eq(user.id))))
            .order_by("name")
            .pluck("name")
            .await?;
        json!(names)
    } else {
        Value::Null
    };
    let props = json!({
        "user": person(&user),
        "tenants": tenants,
        "urls": { "destroy": crate::routes::url_with("noerd.user.delete.destroy", &[("modelId", json!(user.id))]) },
    });
    Ok(inertia::render("noerd/setup/UserDelete", props).into_response())
}

/// `DELETE /noerd/setup/users/{modelId}/delete` (`noerd.user.delete.destroy`): every membership ends, then the account.
pub async fn destroy(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    if !request.route("modelId").is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())) {
        return Ok(crate::errors::not_found(request).await);
    }
    let ctx = Ctx::from(&request).await?;
    let (_, user) = match delete_target(&ctx, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    let tenant_ids: Vec<i64> = db::table("noerd_users_tenants").filter(col("user_id").eq(user.id)).pluck("tenant_id").await?;
    for tenant_id in tenant_ids {
        if let Some(tenant) = crate::models::NoerdTenant::find(tenant_id).await? {
            tenant.remove_member(&user).await?;
        }
    }
    db::table("noerd_users").filter(col("id").eq(user.id)).delete().await?;
    let index = crate::routes::url_with("noerd.users.index", &[]);
    Ok(crate::frame::done(&inertia, &request, Some(ctx.t("Account deleted")), index, true))
}

/// `GET /noerd/setup` (`noerd.setup`): the users.
pub async fn to_users() -> Response {
    laravel::http::Redirect::to(&crate::routes::url_with("noerd.users.index", &[]).unwrap_or_else(|| "/noerd/setup/users".to_owned())).into_response()
}
