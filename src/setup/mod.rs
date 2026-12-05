//! The setup app: users, tenants, apps, languages, collections and the
//! system settings of a tenant — and the helpers other screens read setup
//! data with (the edited language, collection options).

pub mod collections;
pub mod languages;
pub mod profile;
pub mod system;
pub mod tenants;
pub mod users;

use laravel::db::{self, col};
use laravel::http::{Next, Request, Response, middleware};
use serde_json::Value;

use crate::models::{SetupCollection, SetupCollectionEntry, SetupLanguage};
use crate::screens::{Cx, scalar_string};

/// The name of the setup app (`tenant_apps.name`).
pub const APP: &str = "SETUP";

/// Register the setup and profile screens.
pub fn register() {
    users::register();
    tenants::register();
    languages::register();
    collections::register();
    system::register();
    profile::register();
}

/// The setup routes and the profile routes.
pub fn routes(route: &mut laravel::routing::Router) {
    route.middleware(setup).group(|route| {
        crate::screens::Screens::new(route)
            .app(APP)
            .page("noerd.setup", "/noerd/setup", "noerd::noerd-users-list")
            .page("noerd.tenant-apps", "/noerd/setup/tenant-apps", "noerd::tenant-apps-page")
            .page("noerd.users", "/noerd/setup/users", "noerd::noerd-users-list")
            .page("noerd.user.detail", "/noerd/setup/noerd-user/{modelId}", "noerd::noerd-user-page")
            .page("noerd.tenants", "/noerd/setup/tenants", "noerd::tenants-list")
            .page("noerd.tenant.detail", "/noerd/setup/tenant/{modelId}", "noerd::tenant-detail")
            .page("noerd.create-tenant", "/noerd/setup/create-tenant", "noerd::create-tenant")
            .page("noerd.setup-collections", "/noerd/setup/collections", "noerd::setup-collections-list")
            .page("noerd.setup-collection.detail", "/noerd/setup/collection/{modelId}", "noerd::setup-collection-detail")
            .page("noerd.setup-languages", "/noerd/setup/languages", "noerd::setup-languages-list")
            .page("noerd.setup-language.detail", "/noerd/setup/language/{modelId}", "noerd::setup-language-detail")
            .page("noerd.system-settings", "/noerd/setup/system-settings", "noerd::system-settings-page");
    });

    crate::screens::Screens::new(route)
        .app("PROFILE")
        .page("noerd.profile", "/noerd/user", "noerd::profile-page")
        .page("noerd.profile.language", "/noerd/user/language", "noerd::profile-language-page")
        .page("noerd.profile.tenants", "/noerd/user/tenants", "noerd::profile-tenants-page")
        .page("noerd.profile.delete", "/noerd/user/delete-account", "noerd::profile-delete-page");
}

/// Only administrators enter the setup app.
#[middleware]
pub async fn setup(request: Request, next: Next) -> laravel::Result<Response> {
    let Some(user) = request.user::<crate::models::NoerdUser>().await? else {
        laravel::abort!(403);
    };
    if !users::is_admin(&user).await? {
        laravel::abort!(403);
    }
    Ok(next.run(request).await)
}

/// The setup app as a tenant app.
pub async fn install() -> laravel::Result<crate::models::TenantApp> {
    crate::models::TenantApp::ensure(APP, "Setup", "heroicon:outline:rectangle-stack", "noerd.setup").await
}

/// The session key of the language the setup screens edit.
pub const SELECTED_LANGUAGE: &str = "selectedLanguage";

/// The tenant's default language code, `en` without one.
pub async fn default_language(tenant_id: Option<i64>) -> String {
    let Some(tenant_id) = tenant_id else {
        return "en".to_owned();
    };

    SetupLanguage::first_where(SetupLanguage::tenant_id.eq(tenant_id) & SetupLanguage::is_default.eq(true))
        .await
        .ok()
        .flatten()
        .map_or_else(|| "en".to_owned(), |language| language.code)
}

/// The language the setup screens currently edit: the switcher's choice,
/// else the tenant's default language.
pub async fn selected_language(cx: &Cx) -> String {
    match cx.session.get::<String>(SELECTED_LANGUAGE) {
        Some(code) => code,
        None => default_language(cx.tenant_id).await,
    }
}

/// The entries of the tenant's collection $key as `(value, label)` options.
pub async fn select_options(cx: &Cx, key: &str, display_field: &str, value_field: Option<&str>) -> laravel::Result<Vec<(String, String)>> {
    let Some(tenant_id) = cx.tenant_id else {
        return Ok(Vec::new());
    };
    let Some(collection) = SetupCollection::first_where(SetupCollection::tenant_id.eq(tenant_id) & SetupCollection::collection_key.eq(key)).await? else {
        return Ok(Vec::new());
    };

    let locale = selected_language(cx).await;
    let default = default_language(cx.tenant_id).await;
    let entries: Vec<SetupCollectionEntry> = db::table("setup_collection_entries")
        .filter(col("setup_collection_id").eq(collection.id))
        .order_by(col("sort").asc())
        .order_by(col("id").asc())
        .get()
        .await?;

    Ok(entries
        .into_iter()
        .map(|entry| {
            let data = entry.data.unwrap_or(Value::Null);
            let label = match data.get(display_field) {
                Some(Value::Object(translations)) => translations
                    .get(&locale)
                    .or_else(|| translations.get(&default))
                    .or_else(|| translations.values().next())
                    .map(scalar_string)
                    .unwrap_or_default(),
                Some(value) => scalar_string(value),
                None => String::new(),
            };
            let value = match value_field {
                Some(field) => data.get(field).map(scalar_string).unwrap_or_default(),
                None => entry.id.to_string(),
            };
            (value, label)
        })
        .collect())
}

const COUNTRIES: [(&str, &str, &str); 13] = [
    ("DE", "Deutschland", "Germany"),
    ("AT", "Österreich", "Austria"),
    ("CH", "Schweiz", "Switzerland"),
    ("NL", "Niederlande", "Netherlands"),
    ("BE", "Belgien", "Belgium"),
    ("LU", "Luxemburg", "Luxembourg"),
    ("FR", "Frankreich", "France"),
    ("IT", "Italien", "Italy"),
    ("ES", "Spanien", "Spain"),
    ("PL", "Polen", "Poland"),
    ("CZ", "Tschechien", "Czech Republic"),
    ("GB", "Vereinigtes Königreich", "United Kingdom"),
    ("US", "Vereinigte Staaten", "United States"),
];

/// What a new tenant starts with: English and German, and the countries.
pub async fn ensure_tenant_defaults(tenant_id: i64) -> laravel::Result<()> {
    use laravel::db::values;

    let now = laravel::now();
    if !db::table("setup_languages").filter(col("tenant_id").eq(tenant_id)).exists().await? {
        for (sort, (code, name)) in [("en", "English"), ("de", "Deutsch")].into_iter().enumerate() {
            db::table("setup_languages")
                .insert(values! { tenant_id: tenant_id, code: code, name: name, is_active: true, is_default: sort == 0, sort_order: sort as i64, created_at: &now, updated_at: &now })
                .await?;
        }
    }

    let collection: Option<i64> = db::table("setup_collections").filter(col("tenant_id").eq(tenant_id) & col("collection_key").eq("COUNTRIES")).value("id").await?;
    let collection = match collection {
        Some(id) => id,
        None => {
            db::table("setup_collections")
                .insert_get_id(values! { tenant_id: tenant_id, collection_key: "COUNTRIES", name: "Countries", sort: 0, created_at: &now, updated_at: &now }, "id")
                .await?
        }
    };
    let entries = crate::table::rows(&db::table("setup_collection_entries").filter(col("setup_collection_id").eq(collection))).await?;
    let data_of = |entry: &serde_json::Map<String, Value>| match entry.get("data") {
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
        Some(other) => other.clone(),
        None => Value::Null,
    };
    for (sort, (code, de, en)) in COUNTRIES.into_iter().enumerate() {
        let known = entries.iter().map(data_of).any(|data| {
            data.get("code").and_then(Value::as_str) == Some(code) || data.get("name").and_then(Value::as_object).is_some_and(|names| names.values().any(|name| name == en || name == de))
        });
        if known {
            continue;
        }
        let data = serde_json::json!({ "name": { "de": de, "en": en }, "code": code });
        db::table("setup_collection_entries")
            .insert(values! { tenant_id: tenant_id, setup_collection_id: collection, data: data, sort: sort as i64, created_at: &now, updated_at: &now })
            .await?;
    }
    Ok(())
}
