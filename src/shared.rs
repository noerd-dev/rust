//! What every noerd page shares (PHP `HandleInertiaRequests`): `app`,
//! `auth`, `tenant`, `shell` and `translations` — a frame only `errors` —
//! and the HTML document a first visit renders in.

use laravel::http::{IntoResponse, Request, Response};
use laravel::view::Html;
use laravel::inertia::{self, Props, RootPage};
use md5::{Digest, Md5};
use serde_json::{Value, json};

use crate::ctx::Ctx;

/// The shared props of a noerd page: call it from the host's `HandleInertiaRequests::share`.
pub async fn shared_props(request: &Request) -> laravel::Result<Props> {
    let mut props = Props::new();

    if request.header(crate::ctx::FRAME_HEADER).is_some() {
        return Ok(props);
    }

    let ctx = Ctx::from(request).await?;
    let locale = ctx.locale.clone();

    let currency = match (&ctx.user, ctx.tenant_id()) {
        (Some(_), Some(_)) => crate::presenters::currency_config(&ctx).await?,
        _ => Value::Null,
    };
    props.insert("app", application(&ctx.locale, ctx.mac, currency));
    props.insert("auth", json!({ "user": user(&ctx).await? }));
    props.insert("tenant", tenant(&ctx).await?);
    let shell_ctx = ctx.clone();
    props.insert("shell", inertia::lazy(async move || crate::shell::present(&shell_ctx).await));
    props.insert(
        "translations",
        inertia::lazy(async move || translations(&locale)).once_as(format!("translations.{}", ctx.locale)),
    );

    Ok(props)
}

/// The shared props of a page outside every session — a URL no route
/// answers, which noerd-php renders before it knows who asks.
pub fn anonymous(mac: bool) -> Props {
    let locale = std::env::var("APP_LOCALE").unwrap_or_else(|_| "en".to_owned());
    let mut props = Props::new();

    props.insert("app", application(&locale, mac, Value::Null));
    props.insert("auth", json!({ "user": null }));
    props.insert("tenant", Value::Null);
    props.insert("shell", Value::Null);
    let once = format!("translations.{locale}");
    props.insert("translations", inertia::lazy(async move || translations(&locale)).once_as(once));

    props
}

fn application(locale: &str, mac: bool, currency: Value) -> Value {
    let shortcut = |key: &str| crate::config::shortcut_badge(crate::config::shortcut(key), mac);

    json!({
        "name": laravel::config().app.name.clone(),
        "locale": locale,
        "branding": {
            "logo": null,
            "authBackgroundImage": null,
            "authBackgroundVideo": null,
            "authBackgroundVideoType": null,
        },
        "shortcuts": {
            "search_focus": shortcut("search_focus"),
            "new_entry": shortcut("new_entry"),
            "save": shortcut("save"),
            "delete": shortcut("delete"),
        },
        "modal": { "position": std::env::var("NOERD_MODAL_POSITION").unwrap_or_else(|_| "center".to_owned()) },
        "theme": crate::theme::installed().to_frontend(),
        "currency": currency,
    })
}

async fn user(ctx: &Ctx) -> laravel::Result<Value> {
    let Some(user) = &ctx.user else {
        return Ok(Value::Null);
    };

    Ok(json!({
        "id": user.id,
        "name": user.name,
        "email": user.email.clone().unwrap_or_default(),
        "initials": user.initials(),
        "isAdmin": ctx.is_admin().await?,
    }))
}

async fn tenant(ctx: &Ctx) -> laravel::Result<Value> {
    let (Some(_), Some(tenant_id)) = (&ctx.user, ctx.tenant_id()) else {
        return Ok(Value::Null);
    };

    let name: Option<String> = laravel::db::table("noerd_tenants").filter(laravel::db::col("id").eq(tenant_id)).value("name").await?;

    Ok(name.map_or(Value::Null, |name| json!({ "id": tenant_id, "name": name })))
}

/// The catalogue of $locale; PHP sends an empty one as a list.
fn translations(locale: &str) -> Value {
    let catalogue = crate::i18n::catalogue(locale);

    if catalogue.is_empty() { json!([]) } else { Value::Object(catalogue) }
}

/// The brand presets of noerd (PHP `noerd.brand.presets`).
const BRAND_PRESETS: [(&str, [&str; 10]); 2] = [
    ("default", ["#f9f9f9", "#fafafa", "#f5f5f5", "#000", "#fff", "#ffffff", "#374151", "#fecaca", "#374151", "#000"]),
    ("white", ["#ffffff", "#ffffff", "#f5f5f5", "#000", "#fff", "#ffffff", "#374151", "#fecaca", "#374151", "#000"]),
];

const BRAND_KEYS: [&str; 10] = [
    "brand-bg",
    "brand-navi",
    "brand-navi-hover",
    "brand-primary",
    "brand-primary-text",
    "brand-secondary",
    "brand-secondary-text",
    "brand-danger",
    "brand-danger-text",
    "brand-border",
];

/// The colors of the brand as custom properties (PHP `BrandService::stylesheet`): the preset `NOERD_BRAND`
/// (`noerd.brand.active`), each color overridable as `NOERD_BRAND_{KEY}` (`noerd.brand.overrides`).
pub fn brand_stylesheet() -> String {
    let active = std::env::var("NOERD_BRAND").unwrap_or_else(|_| "default".to_owned());
    let preset = BRAND_PRESETS.iter().find(|(name, _)| *name == active).unwrap_or(&BRAND_PRESETS[0]).1;
    let check = "url(\"data:image/svg+xml,%3csvg viewBox='0 0 16 16' fill='%23fff' xmlns='http://www.w3.org/2000/svg'%3e%3cpath d='M12.207 4.793a1 1 0 010 1.414l-5 5a1 1 0 01-1.414 0l-2-2a1 1 0 011.414-1.414L6.5 9.086l4.293-4.293a1 1 0 011.414 0z'/%3e%3c/svg%3e\")";

    let colors: Vec<String> = BRAND_KEYS
        .iter()
        .zip(preset)
        .map(|(key, color)| {
            let variable = format!("NOERD_{}", key.to_uppercase().replace('-', "_"));
            let color = std::env::var(variable).ok().filter(|value| !value.is_empty()).unwrap_or_else(|| (*color).to_owned());
            format!("--color-{key}: {color};")
        })
        .collect();

    format!(":root {{ {} --noerd-checkbox-check: {check}; }}\n", colors.join(" "))
}

/// The cache-busting version of the brand stylesheet.
pub fn brand_version() -> String {
    let digest = Md5::digest(brand_stylesheet().as_bytes());
    hex::encode(digest)[..12].to_owned()
}

pub async fn brand_css() -> Response {
    (
        [("content-type", "text/css; charset=utf-8"), ("cache-control", "immutable, max-age=31536000, public")],
        brand_stylesheet(),
    )
        .into_response()
}

/// The root view of a first visit: `resources/views/app.html` with the
/// locale, the application's name and the brand stylesheet's version.
pub fn root_view(page: &RootPage<'_>) -> laravel::Result<Html> {
    let props = &page.page().props;
    let locale = props.get("app").and_then(|app| app.get("locale")).and_then(Value::as_str).unwrap_or("en").to_owned();

    laravel::view::share("locale", locale);
    laravel::view::share("app_name", laravel::config().app.name.clone());
    laravel::view::share("brand_version", brand_version());

    page.view("app").render()
}
