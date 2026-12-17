//! The person's own account (PHP `ProfileController`, `ProfileLanguageController`, `ProfileTenantsController`,
//! `ProfileDeleteController` and the `profile` middleware).

use indexmap::IndexMap;
use laravel::auth::Auth;
use laravel::db::{self, Values, col};
use laravel::http::{IntoResponse, Json, Next, Redirect, Request, Response, StatusCode, middleware};
use laravel::inertia::{self, Inertia};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::models::{NoerdTenant, NoerdUser};
use crate::validation::{Rule, ValidationErrors, line, validate};

/// PHP `ProfileMiddleware`: no administrator acting as the person; selects the profile navigation.
#[middleware]
pub async fn profile(request: Request, next: Next) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    if crate::impersonation::active(&ctx.session) {
        return Ok(refuse(&ctx, StatusCode::FORBIDDEN));
    }
    ctx.select_app(Some(crate::tenancy::PROFILE_APP));
    Ok(next.run(request).await)
}

fn refuse(ctx: &Ctx, status: StatusCode) -> Response {
    if ctx.answers_with_data() {
        return (status, Json(json!({ "message": status.canonical_reason().unwrap_or_default() }))).into_response();
    }
    crate::errors::page(status)
}

fn url(name: &str) -> String {
    crate::routes::url_with(name, &[]).unwrap_or_default()
}

/// The request body as PHP's `TrimStrings` and `ConvertEmptyStringsToNull` leave it.
fn input(request: &Request) -> Value {
    fn clean(key: &str, value: Value) -> Value {
        match value {
            Value::String(text) => {
                let text = if matches!(key, "current_password" | "password" | "password_confirmation") { text } else { text.trim().to_owned() };
                if text.is_empty() { Value::Null } else { Value::String(text) }
            }
            Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key.clone(), clean(&key, value))).collect()),
            Value::Array(list) => Value::Array(list.into_iter().map(|value| clean("", value)).collect()),
            other => other,
        }
    }
    match request.json::<Value>() {
        Ok(Value::Object(map)) => clean("", Value::Object(map)),
        _ => json!({}),
    }
}

/// Whether a rule that is not implicit runs on the value (PHP `presentOrRuleIsImplicit`, nullable).
fn validatable(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.trim().is_empty(),
        Some(_) => true,
    }
}

/// Collects the messages of one attribute in rule order, each message once (Laravel's `MessageBag`).
struct Messages<'a> {
    ctx: &'a Ctx,
    data: &'a Value,
    attribute: &'a str,
    list: Vec<String>,
}

impl<'a> Messages<'a> {
    fn new(ctx: &'a Ctx, data: &'a Value, attribute: &'a str) -> Self {
        Self { ctx, data, attribute, list: Vec::new() }
    }

    fn value(&self) -> Option<&'a Value> {
        self.data.get(self.attribute)
    }

    fn push(&mut self, message: String) {
        if !self.list.contains(&message) {
            self.list.push(message);
        }
    }

    /// Run rules the validator knows; `false` when `required` failed and the attribute stops.
    fn rules(&mut self, rules: Vec<Rule>) -> bool {
        let required = rules.contains(&Rule::Required);
        if let Err(errors) = validate(self.data, &[(self.attribute.to_owned(), rules)], &Default::default(), &Default::default(), &self.ctx.locale) {
            for message in errors.into_values().flatten() {
                self.push(message);
            }
        }
        !(required && !validatable(self.value()) && !matches!(self.value(), Some(Value::Array(_) | Value::Object(_))))
    }

    fn fail(&mut self, key: &str) {
        let message = line(&self.ctx.locale, key, self.attribute);
        self.push(message);
    }

    fn into(self, errors: &mut ValidationErrors) {
        if !self.list.is_empty() {
            errors.insert(self.attribute.to_owned(), self.list);
        }
    }
}

/// `required|string|current_password:noerd`.
async fn current_password(ctx: &Ctx, data: &Value, user: &NoerdUser, errors: &mut ValidationErrors) {
    let mut messages = Messages::new(ctx, data, "current_password");
    if messages.rules(vec![Rule::Required, Rule::String]) {
        let matches = match messages.value() {
            Some(Value::String(text)) => laravel::hash::check(text, user.password.as_str()).await,
            _ => false,
        };
        if !matches {
            messages.fail("current_password");
        }
    }
    messages.into(errors);
}

fn invalid(ctx: &Ctx, inertia: &Inertia, request: &Request, errors: ValidationErrors) -> Response {
    let data = crate::frame::expects_data(request) || request.wants_json();
    crate::frame::invalid(ctx, inertia, data, errors)
}

/// PHP `back()` behind `Frame::answer`: a frame gets `{redirect: null, flash}`, a visit the flash and the redirect back.
fn back(inertia: &Inertia, request: &Request, flash: Option<(&str, String)>) -> Response {
    if crate::frame::expects_data(request) {
        let flash = flash.map(|(key, value)| json!({ key: value }));
        return Json(json!({ "redirect": null, "flash": flash })).into_response();
    }
    if let Some((key, value)) = flash {
        inertia.flash(key, Value::String(value));
    }
    Redirect::back().into_response()
}

/// The columns a save of the account writes (Eloquent `save()` with the `saving` hook of PHP `NoerdUser`): only what
/// changed, and `updated_at` with it.
async fn save_user(user: &NoerdUser, name: &str, email: Option<String>) -> laravel::Result<()> {
    let email = email.map(|email| email.trim().to_owned()).filter(|email| !email.is_empty());
    let mut username = user.username.as_deref().map(|username| username.trim().to_lowercase()).filter(|username| !username.is_empty());
    if let Some(email) = &email
        && (!crate::config::username_login() || username.is_none())
    {
        username = Some(email.to_lowercase());
    }

    let mut values = Values::new();
    let mut dirty = false;
    if name != user.name {
        values = values.set("name", name.to_owned());
        dirty = true;
    }
    if email != user.email {
        values = values.set("email", email.clone());
        if user.email_verified_at.is_some() {
            values = values.set("email_verified_at", None::<String>);
        }
        dirty = true;
    }
    if username != user.username {
        values = values.set("username", username);
        dirty = true;
    }
    if dirty {
        db::table("noerd_users").filter(col("id").eq(user.id)).update(values.set("updated_at", laravel::now())).await?;
    }
    Ok(())
}

/// `GET /noerd/user` (`noerd.profile`).
pub async fn show(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let username_login = crate::config::username_login();
    let props = json!({
        "profile": {
            "name": user.name,
            "email": user.email.clone().unwrap_or_default(),
            "username": if username_login { json!(user.username) } else { Value::Null },
            "emailRequired": !username_login,
            // PHP `NoerdUser` is no `MustVerifyEmail`.
            "mustVerifyEmail": false,
        },
        "passwordLogin": crate::config::password_login(),
        "status": ctx.session.get::<Value>("status"),
        "urls": {
            "update": url("noerd.profile.update"),
            "password": url("noerd.profile.password"),
            "verification": url("noerd.profile.verification"),
        },
    });
    Ok(inertia::render("noerd/profile/Account", props).into_response())
}

/// `PUT /noerd/user` (`noerd.profile.update`): name and e-mail address.
pub async fn update(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let data = input(&request);
    let username_login = crate::config::username_login();
    let sent_email = match data.get("email") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".to_owned(),
        _ => String::new(),
    };
    let confirms_address = crate::config::password_login()
        && !user.password.as_str().is_empty()
        && sent_email.trim().to_lowercase() != user.email.clone().unwrap_or_default().to_lowercase();

    let mut errors = ValidationErrors::new();
    let mut name = Messages::new(&ctx, &data, "name");
    name.rules(vec![Rule::Required, Rule::String, Rule::Max(255.0)]);
    name.into(&mut errors);

    if confirms_address {
        current_password(&ctx, &data, &user, &mut errors).await;
    }

    let mut email = Messages::new(&ctx, &data, "email");
    let presence = if username_login { Rule::Nullable } else { Rule::Required };
    if email.rules(vec![presence.clone(), Rule::String]) && validatable(email.value()) {
        let value = email.value().cloned().unwrap_or(Value::Null);
        if !value.as_str().is_some_and(|text| text.to_lowercase() == text) {
            email.fail("lowercase");
        }
        email.rules(vec![presence, Rule::Email, Rule::Max(255.0)]);
        let text = crate::routes::scalar(&value);
        if db::table("noerd_users").filter(col("email").eq(text.clone()) & col("id").ne(user.id)).exists().await? {
            email.fail("unique");
        }
        // PHP `FreeAsUsername`: while usernames are off the address becomes the username.
        if !username_login
            && let Value::String(address) = &value
            && db::table("noerd_users").filter(col("username").eq(address.trim().to_lowercase()) & col("id").ne(user.id)).exists().await?
        {
            email.fail("unique");
        }
    }
    email.into(&mut errors);

    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, &request, errors));
    }

    let new_name = data.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let new_email = data.get("email").and_then(Value::as_str).map(str::to_owned);
    // PHP mails the previous address that it changed (`EmailAddressChangedNotification`); noerd-rust sends no mail yet.
    save_user(&user, &new_name, new_email).await?;

    Ok(back(&inertia, &request, Some(("message", ctx.t("Saved")))))
}

/// `PUT /noerd/user/password` (`noerd.profile.password`).
pub async fn password(auth: Auth<NoerdUser>, inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    if !crate::config::password_login() {
        return Ok(refuse(&ctx, StatusCode::NOT_FOUND));
    }
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let data = input(&request);

    let mut errors = ValidationErrors::new();
    current_password(&ctx, &data, &user, &mut errors).await;

    // `required|string|Password::defaults()|confirmed`; the password rule is `string|min:8`.
    let mut password = Messages::new(&ctx, &data, "password");
    if password.rules(vec![Rule::Required, Rule::String]) {
        password.rules(vec![Rule::String, Rule::Min(8.0)]);
        if data.get("password_confirmation") != password.value() {
            password.fail("confirmed");
        }
    }
    password.into(&mut errors);

    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, &request, errors));
    }

    // Keeps this device signed in (PHP `AuthenticateSession` stores the new hash after the request).
    auth.update_password(&laravel::hash::Password::from(data.get("password").and_then(Value::as_str).unwrap_or_default().to_owned())).await?;
    save_user(&user, &user.name, user.email.clone()).await?;

    Ok(back(&inertia, &request, Some(("message", ctx.t("Saved")))))
}

/// `POST /noerd/user/email-verification` (`noerd.profile.verification`): PHP `NoerdUser` is no `MustVerifyEmail`, so
/// there is never a link to send.
pub async fn send_verification(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    Ok(back(&inertia, &request, None))
}

/// `GET /noerd/user/language` (`noerd.profile.language`).
pub async fn language(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let language = user.stored_settings().await?.map_or_else(|| "en".to_owned(), |settings| settings.locale);
    let options: Vec<Value> = active_languages(&ctx)
        .await?
        .into_iter()
        .map(|(code, name)| json!({ "value": code, "label": name }))
        .collect();
    let locales = crate::picklists::options(crate::picklists::FORMAT_LOCALES, crate::picklists::PicklistCall::new(&ctx)).await?.unwrap_or_default();
    let props = json!({
        "language": { "value": language, "options": options },
        "locale": { "value": crate::formatting::locale(&ctx, None).await?, "options": locales },
        "urls": {
            "language": url("noerd.profile.language.update"),
            "locale": url("noerd.profile.locale.update"),
        },
    });
    Ok(inertia::render("noerd/profile/Language", props).into_response())
}

/// PHP `NoerdLanguage::active()` in the current tenant: `(code, name)`.
async fn active_languages(ctx: &Ctx) -> laravel::Result<Vec<(String, String)>> {
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(Vec::new());
    };
    let rows = crate::table::rows(
        &db::table("noerd_languages")
            .select(["code", "name"])
            .filter(col("tenant_id").eq(tenant_id) & col("is_active").eq(true))
            .order_by(col("is_default").desc())
            .order_by("sort_order"),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| (crate::routes::scalar(row.get("code").unwrap_or(&Value::Null)), crate::routes::scalar(row.get("name").unwrap_or(&Value::Null))))
        .collect())
}

/// Write one column of the settings row (PHP `$user->setting->update()`: created on first use, written when changed).
async fn update_setting(user: &NoerdUser, column: &str, value: &str) -> laravel::Result<()> {
    let settings = user.settings().await?;
    let current = match column {
        "locale" => Some(settings.locale.clone()),
        _ => settings.format_locale.clone(),
    };
    if current.as_deref() != Some(value) {
        db::table("noerd_user_settings")
            .filter(col("id").eq(settings.id))
            .update(Values::new().set(column, value.to_owned()).set("updated_at", laravel::now()))
            .await?;
    }
    Ok(())
}

/// `PUT /noerd/user/language` (`noerd.profile.language.update`).
pub async fn update_language(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let data = input(&request);
    let codes: Vec<String> = active_languages(&ctx).await?.into_iter().map(|(code, _)| code).collect();
    let mut errors = ValidationErrors::new();
    let mut locale = Messages::new(&ctx, &data, "locale");
    locale.rules(vec![Rule::Required, Rule::String, Rule::In(codes)]);
    locale.into(&mut errors);
    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, &request, errors));
    }

    let code = data.get("locale").and_then(Value::as_str).unwrap_or_default().to_owned();
    update_setting(&user, "locale", &code).await?;
    // The answer is in the language the person just chose.
    Ok(back(&inertia, &request, Some(("message", crate::i18n::translate(&code, "Saved")))))
}

/// `PUT /noerd/user/locale` (`noerd.profile.locale.update`).
pub async fn update_locale(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let data = input(&request);
    let supported: Vec<String> = crate::formatting::SUPPORTED_LOCALES.iter().map(|locale| (*locale).to_owned()).collect();
    let mut errors = ValidationErrors::new();
    let mut format_locale = Messages::new(&ctx, &data, "format_locale");
    format_locale.rules(vec![Rule::Required, Rule::String, Rule::In(supported)]);
    format_locale.into(&mut errors);
    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, &request, errors));
    }

    let value = data.get("format_locale").and_then(Value::as_str).unwrap_or_default().to_owned();
    update_setting(&user, "format_locale", &value).await?;
    Ok(back(&inertia, &request, Some(("message", ctx.t("Saved")))))
}

/// The tenants of the person's memberships with the profile they hold, in the order of PHP's `$user->tenants`.
async fn memberships(user: &NoerdUser) -> laravel::Result<Vec<Map<String, Value>>> {
    crate::table::rows(
        &db::table("noerd_tenants")
            .join("noerd_users_tenants", col("noerd_tenants.id").eq(col("noerd_users_tenants.tenant_id")))
            .select(["noerd_tenants.id", "noerd_tenants.name", "noerd_users_tenants.profile_key"])
            .filter(col("noerd_users_tenants.user_id").eq(user.id)),
    )
    .await
}

/// `GET /noerd/user/tenants` (`noerd.profile.tenants`): read only.
pub async fn tenants(request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let profiles = crate::registry::profiles().all();
    let tenants: Vec<Value> = memberships(&user)
        .await?
        .iter()
        .map(|row| {
            let key = row.get("profile_key").and_then(Value::as_str);
            let label = key
                .and_then(|key| profiles.iter().find(|(known, _)| known == key))
                .map_or_else(|| ctx.t("No profile"), |(_, label)| ctx.t(label));
            json!({
                "id": row.get("id").and_then(Value::as_i64).unwrap_or_default(),
                "name": crate::routes::scalar(row.get("name").unwrap_or(&Value::Null)),
                "profile": label,
            })
        })
        .collect();
    Ok(inertia::render("noerd/profile/Tenants", json!({ "tenants": tenants })).into_response())
}

/// `GET /noerd/user/delete-account` (`noerd.profile.delete`).
pub async fn delete_page() -> laravel::Result<Response> {
    let props = json!({
        "passwordLogin": crate::config::password_login(),
        "urls": { "destroy": url("noerd.profile.destroy") },
    });
    Ok(inertia::render("noerd/profile/Delete", props).into_response())
}

/// `DELETE /noerd/user/delete-account` (`noerd.profile.destroy`): every membership ends, then the account.
pub async fn destroy(auth: Auth<NoerdUser>, inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(user) = ctx.user.clone() else {
        return Ok(refuse(&ctx, StatusCode::UNAUTHORIZED));
    };
    let data = input(&request);
    let mut errors = ValidationErrors::new();
    let mut password = Messages::new(&ctx, &data, "password");
    password.rules(vec![Rule::Required, Rule::String]);
    password.into(&mut errors);
    if !errors.is_empty() {
        return Ok(invalid(&ctx, &inertia, &request, errors));
    }

    let sent = data.get("password").and_then(Value::as_str).unwrap_or_default();
    if !laravel::hash::check(sent, user.password.as_str()).await {
        let message = ctx.t("This password does not match our records.");
        return Ok(invalid(&ctx, &inertia, &request, IndexMap::from([("password".to_owned(), vec![message])])));
    }

    let rows = memberships(&user).await?;
    for row in rows.iter().filter(|row| row.get("profile_key").and_then(Value::as_str) == Some(crate::models::Profile::Admin.key())) {
        let Some(tenant) = NoerdTenant::find(row.get("id").and_then(Value::as_i64).unwrap_or_default()).await? else {
            continue;
        };
        if tenant.is_last_admin(&user).await? {
            let message = ctx.t_with("You are the only administrator of :tenant. Assign another administrator first.", &[("tenant", tenant.name.clone())]);
            return Ok(invalid(&ctx, &inertia, &request, IndexMap::from([("password".to_owned(), vec![message])])));
        }
    }

    auth.logout().await?;
    for row in &rows {
        if let Some(tenant) = NoerdTenant::find(row.get("id").and_then(Value::as_i64).unwrap_or_default()).await? {
            tenant.remove_member(&user).await?;
        }
    }
    db::table("noerd_user_settings").filter(col("user_id").eq(user.id)).delete().await?;
    db::table("noerd_users").filter(col("id").eq(user.id)).delete().await?;

    crate::impersonation::forget(&ctx.session);
    ctx.session.invalidate()?;
    ctx.session.regenerate_token()?;
    // A full page load, so the back button cannot bring back the pages of this person.
    inertia.clear_history();

    if crate::frame::expects_data(&request) {
        return Ok(Json(json!({ "redirect": "/", "flash": null })).into_response());
    }
    Ok(inertia.location("/").into_response())
}
