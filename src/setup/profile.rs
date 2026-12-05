//! The profile of the signed-in user: name and e-mail, password, interface
//! language and number format, tenant memberships, deleting the account
//! (PHP `ProfilePage` and the `Profile\*` forms, `DeleteAccountModal`).

use laravel::db::{self, col, values};
use laravel::hash::{self, Password};
use serde_json::{Map, Value, json};

use crate::models::{NoerdUser, SetupLanguage};
use crate::screens::{self, Cx, Screen, object};

use super::users::{FORMAT_LOCALES, PROFILES};

fn user(cx: &Cx) -> laravel::Result<NoerdUser> {
    cx.user.clone().ok_or_else(|| crate::error(403, "Not signed in."))
}

fn forbid_impersonation(cx: &Cx) -> laravel::Result<()> {
    if crate::impersonation::active(cx) { Err(crate::error(403, "Not while signed in as another user.")) } else { Ok(()) }
}

/// A page made of child forms: its title and `(prop, screen)`.
struct FormsPage(&'static str, &'static [(&'static str, &'static str)]);

impl Screen for FormsPage {
    fn title(&self, cx: &Cx) -> Option<String> {
        Some(crate::i18n::translate(cx, self.0))
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = Map::new();
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let mut props = Map::new();
        for (prop, screen) in self.1 {
            props.insert((*prop).to_owned(), cx.child(prop, screen, Map::new()).await?);
        }
        Ok(Value::Object(props))
    }
}

struct ProfileInformation;

impl Screen for ProfileInformation {
    fn writable(&self) -> Vec<&'static str> {
        vec!["name", "email"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let user = user(cx)?;
        cx.state = object(json!({ "name": user.name, "email": user.email.clone().unwrap_or_default() }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        forbid_impersonation(cx)?;
        let user = user(cx)?;
        match method {
            "updateProfileInformation" => {
                let name = cx.string("name").trim().to_owned();
                let email = cx.string("email").trim().to_owned();
                if name.is_empty() {
                    cx.error_t("name", "The name field is required.");
                } else if name.chars().count() > 255 {
                    cx.error_t("name", "The name field must not be greater than 255 characters.");
                }
                if email.is_empty() {
                    if user.username.is_none() {
                        cx.error_t("email", "The email field is required.");
                    }
                } else if !email.contains('@') || email != email.to_lowercase() {
                    cx.error_t("email", "The email field must be a valid email address.");
                } else if db::table("noerd_users").filter(col("email").eq(email.as_str()) & col("id").ne(user.id)).exists().await? {
                    cx.error_t("email", "The email has already been taken.");
                }
                if cx.has_errors() {
                    return Ok(());
                }
                let email = (!email.is_empty()).then_some(email);
                let changed = email != user.email;
                db::table("noerd_users").filter(col("id").eq(user.id)).update(values! { name: name.as_str(), email: email.clone(), updated_at: laravel::now() }).await?;
                if changed {
                    db::table("noerd_users").filter(col("id").eq(user.id)).update(values! { email_verified_at: None::<laravel::time::Timestamp> }).await?;
                }
                cx.dispatch("profile-updated", json!({ "name": name }));
            }
            "sendVerification" => {
                cx.session.flash("status", "verification-link-sent");
            }
            _ => {}
        }
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let user = user(cx)?;
        Ok(json!({
            "username": user.username,
            "emailRequired": user.username.is_none(),
            "mustVerifyEmail": false,
            "verificationLinkSent": cx.session.get::<String>("status").as_deref() == Some("verification-link-sent"),
        }))
    }
}

struct UpdatePassword;

impl Screen for UpdatePassword {
    fn writable(&self) -> Vec<&'static str> {
        vec!["current_password", "password", "password_confirmation"]
    }

    fn sensitive(&self) -> Vec<&'static str> {
        vec!["current_password", "password", "password_confirmation"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "current_password": "", "password": "", "password_confirmation": "" }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method != "updatePassword" {
            return Ok(());
        }
        forbid_impersonation(cx)?;
        let user = user(cx)?;
        let current = cx.string("current_password");
        let password = cx.string("password");

        if current.is_empty() {
            cx.error_t("current_password", "The current password field is required.");
        } else if !hash::check(&Password::from(current.clone()), &user.password).await {
            cx.error_t("current_password", "The password is incorrect.");
        }
        if password.is_empty() {
            cx.error_t("password", "The password field is required.");
        } else if password.chars().count() < 8 {
            cx.error_t("password", "The password field must be at least 8 characters.");
        } else if password != cx.string("password_confirmation") {
            cx.error_t("password", "The password field confirmation does not match.");
        }

        if !cx.has_errors() {
            let hashed = hash::make(&Password::from(password)).await?;
            db::table("noerd_users").filter(col("id").eq(user.id)).update(values! { password: hashed, updated_at: laravel::now() }).await?;
            cx.dispatch("password-updated", json!([]));
        }
        cx.set("current_password", "");
        cx.set("password", "");
        cx.set("password_confirmation", "");
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

async fn active_languages(cx: &Cx) -> laravel::Result<Vec<(String, String)>> {
    let mut query = SetupLanguage::query().filter(SetupLanguage::is_active.eq(true));
    if let Some(tenant_id) = cx.tenant_id {
        query = query.filter(SetupLanguage::tenant_id.eq(tenant_id));
    }
    let languages = query.order_by(SetupLanguage::is_default.desc()).order_by(SetupLanguage::sort_order.asc()).get().await?;
    let mut options: Vec<(String, String)> = languages.into_iter().map(|language| (language.code, language.name)).collect();
    if options.is_empty() {
        options = super::users::USER_LANGUAGES.iter().map(|(code, name)| ((*code).to_owned(), (*name).to_owned())).collect();
    }
    Ok(options)
}

struct UpdateLanguage;

impl Screen for UpdateLanguage {
    fn writable(&self) -> Vec<&'static str> {
        vec!["locale", "languages"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let settings = user(cx)?.settings().await?;
        let languages: Vec<Value> = active_languages(cx).await?.into_iter().map(|(value, label)| json!({ "value": value, "label": label })).collect();
        cx.state = object(json!({ "locale": settings.locale, "languages": languages }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method != "updateLanguage" {
            return Ok(());
        }
        forbid_impersonation(cx)?;
        let locale = cx.string("locale");
        if !active_languages(cx).await?.iter().any(|(code, _)| *code == locale) {
            cx.error("locale", crate::i18n::translate(cx, "The selected locale is invalid."));
            return Ok(());
        }
        let user = user(cx)?;
        user.settings().await?;
        db::table("noerd_user_settings").filter(col("user_id").eq(user.id)).update(values! { locale: locale.as_str(), updated_at: laravel::now() }).await?;
        cx.session.put(crate::i18n::LOCALE, &locale);
        cx.dispatch("language-updated", json!([]));
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

struct UpdateLocale;

impl Screen for UpdateLocale {
    fn writable(&self) -> Vec<&'static str> {
        vec!["formatLocale", "locales"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let settings = user(cx)?.settings().await?;
        let locales: Vec<Value> = FORMAT_LOCALES.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect();
        cx.state = object(json!({ "formatLocale": settings.format_locale.unwrap_or_else(|| "de-DE".to_owned()), "locales": locales }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method != "updateLocale" {
            return Ok(());
        }
        forbid_impersonation(cx)?;
        let locale = cx.string("formatLocale");
        if !FORMAT_LOCALES.iter().any(|(code, _)| *code == locale) {
            cx.error("formatLocale", crate::i18n::translate(cx, "The selected format locale is invalid."));
            return Ok(());
        }
        let user = user(cx)?;
        user.settings().await?;
        db::table("noerd_user_settings").filter(col("user_id").eq(user.id)).update(values! { format_locale: locale.as_str(), updated_at: laravel::now() }).await?;
        cx.dispatch("locale-updated", json!([]));
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

struct TenantAccess;

impl Screen for TenantAccess {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = Map::new();
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let user = user(cx)?;
        let rows = crate::table::rows(
            &db::table("tenants")
                .join("users_tenants", col("users_tenants.tenant_id").eq(col("tenants.id")))
                .filter(col("users_tenants.user_id").eq(user.id))
                .select([col("tenants.id"), col("tenants.name"), col("users_tenants.profile_key")])
                .order_by(col("tenants.id").asc()),
        )
        .await?;
        let tenants: Vec<Value> = rows
            .into_iter()
            .map(|row| {
                let key = row.get("profile_key").and_then(Value::as_str).map(str::to_owned);
                let label = key.as_deref().and_then(|key| PROFILES.iter().find(|(profile, _)| *profile == key)).map(|(_, label)| crate::i18n::translate(cx, label));
                json!({ "id": row.get("id"), "name": row.get("name"), "profile_name": label.unwrap_or_else(|| crate::i18n::translate(cx, "No profile")), "profile_key": key })
            })
            .collect();
        Ok(json!({ "tenants": tenants }))
    }
}

struct DeleteUserForm;

impl Screen for DeleteUserForm {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = Map::new();
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method == "openConfirmation" {
            crate::modal::dispatch(cx, None, Some("noerd::delete-account-modal"), json!([]));
        }
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

struct DeleteAccountModal;

impl Screen for DeleteAccountModal {
    fn writable(&self) -> Vec<&'static str> {
        vec!["password"]
    }

    fn sensitive(&self) -> Vec<&'static str> {
        vec!["password"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "password": "" }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method != "deleteUser" {
            return Ok(());
        }
        forbid_impersonation(cx)?;
        let password = cx.string("password");
        if password.is_empty() {
            cx.error("password", crate::i18n::translate(cx, "The password field is required."));
            return Ok(());
        }
        let user = user(cx)?;
        if !hash::check(&Password::from(password), &user.password).await {
            cx.error("password", crate::i18n::translate(cx, "This password does not match our records."));
            return Ok(());
        }
        let administered: Vec<i64> = db::table("users_tenants").filter(col("user_id").eq(user.id) & col("profile_key").eq("ADMIN")).pluck("tenant_id").await?;
        for tenant_id in administered {
            let admins = db::table("users_tenants").filter(col("tenant_id").eq(tenant_id) & col("profile_key").eq("ADMIN")).count().await?;
            if admins <= 1 {
                let name: Option<String> = db::table("tenants").filter(col("id").eq(tenant_id)).value("name").await?;
                let message = crate::i18n::translate(cx, "You are the only administrator of :tenant. Assign another administrator first.").replace(":tenant", &name.unwrap_or_default());
                cx.error("password", message);
                return Ok(());
            }
        }

        if let Some(auth) = cx.auth.clone() {
            auth.logout().await?;
        }
        db::table("users_tenants").filter(col("user_id").eq(user.id)).delete().await?;
        db::table("noerd_user_settings").filter(col("user_id").eq(user.id)).delete().await?;
        db::table("noerd_users").filter(col("id").eq(user.id)).delete().await?;
        cx.redirect(cx.url("/"));
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

pub fn register() {
    screens::register("noerd::profile-page", FormsPage("Profile and Password", &[("profileInformation", "noerd::profile.update-profile-information-form"), ("password", "noerd::profile.update-password-form")]));
    screens::register("noerd::profile-language-page", FormsPage("Language and Locale", &[("language", "noerd::profile.update-language-form"), ("locale", "noerd::profile.update-locale-form")]));
    screens::register("noerd::profile-tenants-page", FormsPage("Tenant Access", &[("tenantAccess", "noerd::profile.tenant-access-display-form")]));
    screens::register("noerd::profile-delete-page", FormsPage("Delete Account", &[("deleteUser", "noerd::profile.delete-user-form")]));
    screens::register("noerd::profile.update-profile-information-form", ProfileInformation);
    screens::register("noerd::profile.update-password-form", UpdatePassword);
    screens::register("noerd::profile.update-language-form", UpdateLanguage);
    screens::register("noerd::profile.update-locale-form", UpdateLocale);
    screens::register("noerd::profile.tenant-access-display-form", TenantAccess);
    screens::register("noerd::profile.delete-user-form", DeleteUserForm);
    screens::register("noerd::delete-account-modal", DeleteAccountModal);
}
