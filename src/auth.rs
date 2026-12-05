//! Signing in: the login screen.

use laravel::hash::Password;
use serde_json::{Value, json};

use crate::screens::{self, Cx, Screen, object};
use crate::tenancy::INTENDED_URL;

pub fn register() {
    screens::register("noerd::auth.login", Login);
}

struct Login;

impl Screen for Login {
    fn layout(&self) -> &'static str {
        "auth"
    }

    fn writable(&self) -> Vec<&'static str> {
        vec!["login", "password", "remember"]
    }

    fn sensitive(&self) -> Vec<&'static str> {
        vec!["password"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "login": "", "password": "", "remember": false }));
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({
            "title": crate::i18n::translate(cx, "Log in to your account"),
            "description": crate::i18n::translate(cx, "Enter your email and password below to log in"),
            "loginLabel": crate::i18n::translate(cx, "Email address"),
            "status": cx.session.get::<String>("status"),
            "loginComponents": [],
            "passwordLogin": true,
            "usernameLogin": false,
            "forgotPasswordUrl": cx.url("/noerd/forgot-password"),
        }))
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method != "authenticate" {
            return Ok(());
        }

        let login = cx.string("login").trim().to_owned();
        let password = Password::from(cx.string("password"));

        if login.is_empty() {
            cx.error("login", crate::i18n::translate(cx, "The email address field is required."));
        }
        if password.as_str().is_empty() {
            cx.error("password", crate::i18n::translate(cx, "The password field is required."));
        }
        if cx.has_errors() {
            return Ok(());
        }

        let auth = cx.auth.clone().ok_or_else(|| crate::error(500, "The login needs a session guard."))?;

        let Some(user) = auth.validate(&login, &password).await? else {
            cx.error("login", crate::i18n::translate(cx, "These credentials do not match our records."));
            return Ok(());
        };

        auth.login(&user).remember(cx.bool("remember")).await?;

        let settings = user.settings().await?;
        cx.session.put(crate::i18n::LOCALE, &settings.locale);
        if let Some(tenant_id) = settings.selected_tenant_id {
            cx.session.put(crate::tenancy::SELECTED_TENANT, tenant_id);
        }

        let intended = cx.session.pull::<String>(INTENDED_URL);
        cx.redirect(intended.unwrap_or_else(|| cx.url(crate::HOME_PATH)));

        Ok(())
    }
}
