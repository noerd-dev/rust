//! Signing in and out, and resetting a forgotten password
//! (PHP `LoginController`, `LogoutController`, `ForgotPasswordController`,
//! `ResetPasswordController`).

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::{IntoResponse, Redirect, Request, Response};
use laravel::inertia::{self, Inertia, ValidationErrors};
use laravel::rate_limit::{self, Limit};
use serde_json::json;

use crate::ctx::{Ctx, INTENDED_URL};
use crate::models::NoerdUser;

/// The session key of the administrator acting as someone else.
pub const IMPERSONATOR: &str = "noerd.impersonator_id";

pub fn impersonating(ctx: &Ctx) -> bool {
    ctx.session.has(IMPERSONATOR)
}

fn url(name: &str) -> String {
    crate::routes::url(name, &Default::default()).unwrap_or_else(|| "/".to_owned())
}

fn lang(locale: &str, key: &str) -> String {
    crate::i18n::translate(locale, key)
}

pub async fn login_page(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let t = |key: &str| ctx.t(key);
    let password_login = crate::config::password_login();
    let username_login = crate::config::username_login();

    let description = match (password_login, username_login) {
        (false, _) => t("Choose how you want to log in"),
        (true, true) => t("Enter your username and your password below to log in"),
        (true, false) => t("Enter your email and password below to log in"),
    };

    Ok(inertia::render(
        "noerd/auth/Login",
        json!({
            "title": t("Log in to your account"),
            "description": description,
            "loginLabel": if username_login { t("Username") } else { t("Email address") },
            "passwordLogin": password_login,
            "usernameLogin": username_login,
            "forgotPasswordUrl": if password_login { crate::routes::url("noerd.password.request", &Default::default()) } else { None },
            "status": ctx.session.get::<String>("status"),
        }),
    )
    .into_response())
}

#[laravel::input]
pub struct LoginInput {
    #[serde(default)]
    login: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    remember: bool,
}

pub async fn login(auth: Auth<NoerdUser>, inertia: Inertia, request: Request) -> laravel::Result<Response> {
    if !crate::config::password_login() {
        laravel::abort!(404);
    }

    let input: LoginInput = request.parse()?;
    let login = input.login.unwrap_or_default().trim().to_owned();
    let password = input.password.unwrap_or_default();
    let username_login = crate::config::username_login();

    let mut errors = ValidationErrors::new();
    if login.is_empty() {
        errors.add("login", "The login field is required.");
    } else if !username_login && !looks_like_email(&login) {
        errors.add("login", "The login field must be a valid email address.");
    }
    if password.is_empty() {
        errors.add("password", "The password field is required.");
    }
    if !errors.is_empty() {
        return Ok(inertia.back_with_errors(errors).into_response());
    }

    let key = format!("{}|{}", login.to_lowercase(), request.ip());
    let ip_key = format!("noerd-login|{}", request.ip());

    for (key, max) in [(&key, 5), (&ip_key, 20)] {
        if let Err(throttled) = rate_limit::check(key, Limit::per_minute(max)).await? {
            let seconds = throttled.headers().get("retry-after").and_then(|value| value.to_str().ok()).unwrap_or("60").to_owned();
            let message = crate::i18n::replace("Too many login attempts. Please try again in :seconds seconds.", &[("seconds", seconds)]);
            return Ok(inertia.back_with_errors(ValidationErrors::new().with("login", message)).into_response());
        }
    }

    let Some(user) = auth.validate(&login, &Password::from(password)).await? else {
        rate_limit::hit(&key, Limit::per_minute(5)).await?;
        rate_limit::hit(&ip_key, Limit::per_minute(20)).await?;
        return Ok(inertia.back_with_errors(ValidationErrors::new().with("login", "These credentials do not match our records.")).into_response());
    };

    rate_limit::clear(&key).await?;
    auth.login(&user).remember(input.remember).await?;

    let session = request.session()?;
    let selected = user.settings().await?.selected_tenant_id;
    if let Some(tenant_id) = selected
        && user.can_access_tenant(tenant_id).await?
    {
        session.put(crate::ctx::SELECTED_TENANT, tenant_id);
    }

    let target = match session.pull::<String>(INTENDED_URL) {
        Some(intended) => intended,
        None => landing_page(&user).await?,
    };

    Ok(Redirect::to(target).into_response())
}

/// Where a person lands after signing in (PHP `LandingPage::path`): the apps,
/// or straight into the only app of a person who is no administrator.
async fn landing_page(user: &NoerdUser) -> laravel::Result<String> {
    let home = url("noerd.apps");

    if user.super_admin {
        return Ok(home);
    }

    let Some(tenant_id) = user.accessible_tenant_ids().await?.first().copied() else {
        return Ok(home);
    };

    if user.is_admin_of(tenant_id).await? {
        return Ok(home);
    }

    let apps: Vec<_> = crate::shell::tenant_apps(tenant_id).await?.into_iter().filter(|app| !app.is_hidden && app.is_installed()).collect();

    match apps.as_slice() {
        [only] => Ok(crate::routes::url(&only.route, &Default::default()).unwrap_or(home)),
        _ => Ok(home),
    }
}

fn looks_like_email(text: &str) -> bool {
    match text.split_once('@') {
        Some((local, domain)) => !local.is_empty() && !domain.is_empty() && !domain.starts_with('.') && !text.contains(' '),
        None => false,
    }
}

pub async fn logout(auth: Auth<NoerdUser>, inertia: Inertia) -> laravel::Result<Response> {
    auth.logout().await?;
    inertia.clear_history();

    Ok(Redirect::to(url("noerd.login")).into_response())
}

pub async fn forgot_password_page(request: Request) -> laravel::Result<Response> {
    if !crate::config::password_login() {
        laravel::abort!(404);
    }

    let ctx = Ctx::from(&request).await?;

    Ok(inertia::render(
        "noerd/auth/ForgotPassword",
        json!({
            "title": ctx.t("Forgot password"),
            "description": ctx.t("Enter your email to receive a password reset link"),
            "loginUrl": url("noerd.login"),
            "status": ctx.session.get::<String>("status"),
        }),
    )
    .into_response())
}

#[laravel::input]
pub struct ForgotInput {
    #[serde(default)]
    email: Option<String>,
}

pub async fn forgot_password(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    if !crate::config::password_login() {
        laravel::abort!(404);
    }

    let input: ForgotInput = request.parse()?;
    let email = input.email.unwrap_or_default();

    if email.trim().is_empty() {
        return Ok(inertia.back_with_errors(ValidationErrors::new().with("email", "The email field is required.")).into_response());
    }
    if !looks_like_email(email.trim()) {
        return Ok(inertia.back_with_errors(ValidationErrors::new().with("email", "The email field must be a valid email address.")).into_response());
    }

    let ctx = Ctx::from(&request).await?;
    let status = lang(&ctx.locale, "A reset link will be sent if the account exists.");

    Ok(Redirect::to(ctx.referer.clone().unwrap_or_else(|| url("noerd.password.request"))).with("status", status).into_response())
}

pub async fn reset_password_page(request: Request) -> laravel::Result<Response> {
    if !crate::config::password_login() {
        laravel::abort!(404);
    }

    let ctx = Ctx::from(&request).await?;
    let token = request.route("token").unwrap_or_default().to_owned();

    Ok(inertia::render(
        "noerd/auth/ResetPassword",
        json!({
            "title": ctx.t("Reset password"),
            "description": ctx.t("Enter your new password below"),
            "token": token,
            "email": ctx.query_string("email").unwrap_or_default(),
            "updateUrl": url("noerd.password.update"),
        }),
    )
    .into_response())
}

pub async fn reset_password(inertia: Inertia) -> laravel::Result<Response> {
    if !crate::config::password_login() {
        laravel::abort!(404);
    }

    Ok(inertia.back_with_errors(ValidationErrors::new().with("email", "This password reset token is invalid.")).into_response())
}
