//! Setup → System settings and Setup → Apps (PHP `SystemSettingsPage`,
//! `TenantAppsPage`).

use std::sync::Arc;

use laravel::db::{self, col, values};
use serde_json::{Map, Value, json};

use crate::detail::{self, DetailHooks, DetailOptions};
use crate::models::{NoerdSettings, TenantApp};
use crate::presenter::Hooks;
use crate::resource::{ListPage, ListQuery, Resource, Saved};
use crate::screens::{self, BoxFuture, Cx, Screen, as_int, object, scalar_string};

use super::users::{FORMAT_LOCALES, USER_LANGUAGES, is_admin};

/// The currencies a tenant can keep its books in.
pub const CURRENCIES: [(&str, &str); 6] = [("EUR", "Euro (€)"), ("USD", "US Dollar ($)"), ("GBP", "British Pound (£)"), ("CHF", "Swiss Franc (CHF)"), ("JPY", "Japanese Yen (¥)"), ("PLN", "Polish Złoty (zł)")];

fn options(entries: &[(&str, &str)]) -> Vec<(String, String)> {
    entries.iter().map(|(value, label)| ((*value).to_owned(), (*label).to_owned())).collect()
}

fn theme_options() -> Vec<(String, String)> {
    ["default", "compact", "numbered", "display"].iter().filter(|name| crate::theme::get(Some(name)).name == **name).map(|name| ((*name).to_owned(), headline(name))).collect()
}

fn headline(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

async fn require_admin(cx: &Cx) -> laravel::Result<()> {
    match cx.user.as_ref() {
        Some(user) if is_admin(user).await? => Ok(()),
        _ => laravel::abort!(403),
    }
}

/// The settings of the selected tenant as one record.
struct SettingsResource;

impl Resource for SettingsResource {
    fn columns(&self) -> Vec<&'static str> {
        Vec::new()
    }

    async fn list(&self, _query: ListQuery) -> laravel::Result<ListPage> {
        Ok(ListPage { rows: Vec::new(), total: 0 })
    }

    async fn find(&self, _tenant_id: Option<i64>, _id: i64) -> laravel::Result<Option<Map<String, Value>>> {
        Ok(None)
    }

    fn blank(&self, _cx: &Cx) -> Map<String, Value> {
        Map::new()
    }

    async fn save(&self, cx: &mut Cx, _id: Option<i64>, data: Map<String, Value>) -> laravel::Result<Saved> {
        let Some(tenant_id) = cx.tenant_id else { laravel::abort!(403) };
        let text = |key: &str| data.get(key).map(scalar_string).unwrap_or_default();
        let mut errors = Map::new();
        let mut check = |key: &str, allowed: Vec<(String, String)>, cx: &Cx| {
            let value = text(key);
            let label = key.replace('_', " ");
            if value.is_empty() {
                errors.insert(format!("detailData.{key}"), json!([crate::i18n::translate(cx, "The :attribute field is required.").replace(":attribute", &label)]));
            } else if !allowed.iter().any(|(candidate, _)| *candidate == value) {
                errors.insert(format!("detailData.{key}"), json!([crate::i18n::translate(cx, "The selected :attribute is invalid.").replace(":attribute", &label)]));
            }
        };
        check("currency", options(&CURRENCIES), cx);
        check("locale", options(&FORMAT_LOCALES), cx);
        check("default_language", options(&USER_LANGUAGES), cx);
        check("detail_theme", theme_options(), cx);
        if !errors.is_empty() {
            return Ok(Saved::Invalid(errors));
        }

        let settings = NoerdSettings::for_tenant(tenant_id).await?;
        db::table("noerd_settings")
            .filter(col("id").eq(settings.id))
            .update(values! {
                currency: text("currency"),
                locale: text("locale"),
                default_language: text("default_language"),
                detail_theme: text("detail_theme"),
                detail_theme_enforced: data.get("detail_theme_enforced").is_some_and(crate::list::truthy),
                updated_at: laravel::now(),
            })
            .await?;
        Ok(Saved::Stored(settings.id))
    }

    async fn delete(&self, _tenant_id: Option<i64>, _id: i64) -> laravel::Result<Option<String>> {
        Ok(None)
    }
}

struct SystemSettings;

impl Hooks for SystemSettings {
    fn options<'a>(&'a self, _cx: &'a Cx, method: &'a str) -> BoxFuture<'a, laravel::Result<Vec<(String, String)>>> {
        Box::pin(async move {
            Ok(match method {
                "currencyOptions" => options(&CURRENCIES),
                "localeOptions" => options(&FORMAT_LOCALES),
                "languageOptions" => options(&USER_LANGUAGES),
                "themeOptions" => theme_options(),
                _ => Vec::new(),
            })
        })
    }
}

impl DetailHooks for SystemSettings {
    fn state(&self, _cx: &Cx) -> Map<String, Value> {
        object(json!({ "settingsModels": { "detailData": "Noerd\\Models\\NoerdSettings" } }))
    }

    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            require_admin(cx).await?;
            let Some(tenant_id) = cx.tenant_id else { return Ok(()) };
            let settings = NoerdSettings::for_tenant(tenant_id).await?;
            let locale = settings.locale.clone().filter(|locale| FORMAT_LOCALES.iter().any(|(code, _)| code == locale)).unwrap_or_else(|| "de-DE".to_owned());
            cx.set(
                "detailData",
                json!({
                    "tenant_id": tenant_id,
                    "currency": settings.currency,
                    "locale": locale,
                    "default_language": settings.default_language.clone().unwrap_or_else(|| "en".to_owned()),
                    "detail_theme": settings.detail_theme.clone().filter(|theme| !theme.is_empty()).unwrap_or_else(|| "default".to_owned()),
                    "detail_theme_enforced": settings.detail_theme_enforced,
                }),
            );
            Ok(())
        })
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, _params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            if method != "store" {
                return Ok(false);
            }
            require_admin(cx).await?;
            let data = cx.get("detailData").as_object().cloned().unwrap_or_default();
            match SettingsResource.save(cx, None, data).await? {
                Saved::Stored(_) => cx.set("showSuccessIndicator", true),
                Saved::Invalid(errors) => {
                    for (field, messages) in errors {
                        for message in messages.as_array().into_iter().flatten() {
                            cx.error(&field, scalar_string(message));
                        }
                    }
                }
            }
            Ok(true)
        })
    }
}

/// `noerd::tenant-apps-page`: which apps a tenant uses, their order and visibility.
struct TenantApps;

impl TenantApps {
    async fn load(cx: &mut Cx) -> laravel::Result<()> {
        let Some(tenant_id) = cx.tenant_id else { return Ok(()) };
        let pivots = crate::table::rows(&db::table("tenant_app").filter(col("tenant_id").eq(tenant_id)).order_by(col("sort_order").asc()).order_by(col("tenant_app_id").asc())).await?;
        let mut assigned = Vec::new();
        let mut assigned_ids = Vec::new();
        for pivot in pivots {
            let id = pivot.get("tenant_app_id").and_then(as_int).unwrap_or_default();
            let Some(app) = TenantApp::find(id).await? else { continue };
            assigned_ids.push(app.id);
            assigned.push(json!({ "id": app.id, "title": app.title, "icon": app.icon, "name": app.name, "is_hidden": pivot.get("is_hidden").is_some_and(crate::list::truthy) }));
        }
        let available: Vec<Value> = if Self::can_assign(cx) {
            TenantApp::query()
                .filter(TenantApp::is_active.eq(true))
                .order_by(TenantApp::title.asc())
                .get()
                .await?
                .into_iter()
                .filter(|app| !assigned_ids.contains(&app.id))
                .map(|app| json!({ "id": app.id, "title": app.title, "icon": app.icon, "name": app.name }))
                .collect()
        } else {
            Vec::new()
        };
        cx.set("assignedApps", assigned);
        cx.set("availableApps", available);
        Ok(())
    }

    fn can_assign(cx: &Cx) -> bool {
        cx.user.as_ref().is_some_and(|user| user.super_admin)
    }
}

impl Screen for TenantApps {
    fn writable(&self) -> Vec<&'static str> {
        vec!["assignedApps", "availableApps"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        require_admin(cx).await?;
        cx.state = object(json!({ "assignedApps": [], "availableApps": [] }));
        Self::load(cx).await
    }

    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        require_admin(cx).await?;
        let Some(tenant_id) = cx.tenant_id else { return Ok(()) };
        let app_id = params.first().and_then(as_int).unwrap_or_default();
        let now = laravel::now();
        let pivot = db::table("tenant_app").filter(col("tenant_id").eq(tenant_id));

        match method {
            "toggleApp" => {
                if !Self::can_assign(cx) {
                    laravel::abort!(403);
                }
                if pivot.clone().filter(col("tenant_app_id").eq(app_id)).exists().await? {
                    pivot.filter(col("tenant_app_id").eq(app_id)).delete().await?;
                } else {
                    db::table("tenant_app")
                        .insert_or_ignore(values! { tenant_app_id: app_id, tenant_id: tenant_id, is_hidden: false, sort_order: 0, created_at: &now, updated_at: &now })
                        .await?;
                    if let Some(app) = TenantApp::find(app_id).await? {
                        crate::tenancy::app_assigned(tenant_id, &app.name).await?;
                    }
                }
            }
            "toggleHidden" => {
                let hidden: Option<bool> = pivot.clone().filter(col("tenant_app_id").eq(app_id)).value("is_hidden").await?;
                if let Some(hidden) = hidden {
                    pivot.filter(col("tenant_app_id").eq(app_id)).update(values! { is_hidden: !hidden, updated_at: &now }).await?;
                }
            }
            "appSort" => {
                let position = params.get(1).and_then(as_int).unwrap_or_default();
                let ids: Vec<i64> = pivot.clone().order_by(col("sort_order").asc()).order_by(col("tenant_app_id").asc()).pluck("tenant_app_id").await?;
                let mut slot = 0;
                for id in ids {
                    if slot == position {
                        slot += 1;
                    }
                    let order = if id == app_id { position } else {
                        let current = slot;
                        slot += 1;
                        current
                    };
                    pivot.clone().filter(col("tenant_app_id").eq(id)).update(values! { sort_order: order, updated_at: &now }).await?;
                }
            }
            _ => return Ok(()),
        }
        Self::load(cx).await
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({ "canAssignApps": Self::can_assign(cx) }))
    }
}

pub fn register() {
    detail::register_shared(
        "noerd::system-settings-page",
        Some(Arc::new(SettingsResource)),
        DetailOptions::default(),
        SystemSettings,
    );
    screens::register("noerd::tenant-apps-page", TenantApps);
}
