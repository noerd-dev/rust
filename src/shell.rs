//! The shell around every page of a signed-in person (PHP `ShellPresenter`, `NavigationService`,
//! `NavigationSubmenus`, `ShellState`): the apps of the tenant, the navigation of the selected app, the tenants to
//! switch to, the quick menu, the top bar, the banners and the URLs the shell posts to.

use std::future::Future;
use std::pin::Pin;

use laravel::db::{self, col};
use serde_json::{Map, Value, json};

use crate::access::Actor;
use crate::app_configs::loader;
use crate::ctx::{Ctx, HOME_APP};
use crate::link::truthy;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The number of tenants from which the switcher offers a search.
pub const TENANT_SEARCH_THRESHOLD: usize = 8;

const SIDEBAR_HIDDEN: &str = "hide_sidebar";
const APP_BAR_HIDDEN: &str = "hide_appbar";
const BLOCK_HIDDEN: &str = "navi_hidden_";

pub fn set_sidebar_visible(ctx: &Ctx, visible: bool) {
    set_visible(ctx, SIDEBAR_HIDDEN, visible);
}

pub fn set_app_bar_visible(ctx: &Ctx, visible: bool) {
    set_visible(ctx, APP_BAR_HIDDEN, visible);
}

pub fn set_block_visible(ctx: &Ctx, title: &str, visible: bool) {
    set_visible(ctx, &format!("{BLOCK_HIDDEN}{title}"), visible);
}

fn set_visible(ctx: &Ctx, key: &str, visible: bool) {
    if visible {
        ctx.session.forget(key);
    } else {
        ctx.session.put(key, true);
    }
}

fn hidden(ctx: &Ctx, key: &str) -> bool {
    ctx.session.get::<Value>(key).is_some_and(|value| truthy(Some(&value)))
}

fn actor(ctx: &Ctx) -> Option<Actor> {
    ctx.user.as_ref().map(|user| Actor { id: user.id, super_admin: user.super_admin })
}

/// Whether the person may use the app $app (PHP `AccessHelper::canAccessApp`).
pub async fn can_access_app(ctx: &Ctx, app: &str) -> laravel::Result<bool> {
    let (Some(actor), Some(tenant_id)) = (actor(ctx), ctx.tenant_id()) else {
        return Ok(false);
    };

    crate::access::can_access_app(&actor, tenant_id, app).await
}

/// Whether the tenant holds one of $apps and the person may use it (PHP `AccessHelper::canUseApp`).
pub async fn can_use_app(ctx: &Ctx, apps: &[String]) -> laravel::Result<bool> {
    let (Some(actor), Some(tenant_id)) = (actor(ctx), ctx.tenant_id()) else {
        return Ok(false);
    };
    if !ctx.can_access_tenant(tenant_id).await? {
        return Ok(false);
    }

    crate::access::can_use_app(&actor, tenant_id, apps).await
}

/// The apps of the selected tenant the person may open (PHP `ShellPresenter::apps`).
pub async fn apps(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(Vec::new());
    };

    let mut apps = Vec::new();
    for assigned in crate::models::apps_of(tenant_id).await? {
        let app = assigned.app;
        if assigned.is_hidden || !can_access_app(ctx, &app.name).await? || !app.is_installed() {
            continue;
        }

        apps.push(json!({
            "id": app.id,
            "name": app.name,
            "title": app.title,
            "icon": app.icon,
            "isActive": app.is_active,
            "url": crate::routes::url_with("noerd.apps.open", &[("app", json!(app.name))]),
        }));
    }

    Ok(apps)
}

/// The shell of a full page.
pub async fn present(ctx: &Ctx) -> laravel::Result<Value> {
    let Some(user) = &ctx.user else {
        return Ok(Value::Null);
    };

    let is_admin = ctx.is_admin().await?;
    let blocks = blocks(ctx).await?;
    let impersonating = ctx.impersonating();

    Ok(json!({
        "showSidebar": !hidden(ctx, SIDEBAR_HIDDEN),
        "appBarEnabled": !crate::config::hide_app_bar(),
        "showAppbar": !crate::config::hide_app_bar() && !hidden(ctx, APP_BAR_HIDDEN),
        "navigationWidth": crate::config::navigation_width(),
        "appsWidth": crate::config::apps_width(),
        "homeApp": HOME_APP,
        "selectedApp": ctx.selected_app(),
        "apps": apps(ctx).await?,
        "navigation": if blocks.is_empty() { Value::Null } else { navigation(ctx, &blocks).await? },
        "user": {
            "initials": user.initials(),
            "isAdmin": is_admin,
            "profileUrl": if impersonating { None } else { crate::routes::url("noerd.profile", &Map::new()) },
            "setupUrl": if is_admin { crate::routes::url("noerd.setup", &Map::new()) } else { None },
        },
        "tenants": if shows_switcher(ctx, is_admin).await? { tenants(ctx, is_admin).await? } else { Value::Null },
        "quickMenu": quick_menu(ctx).await?,
        "topBar": crate::registry::shell::top_bar_entries(ctx).await?,
        "banners": {
            "environment": environment_banner(ctx),
            "impersonation": if impersonating {
                json!({ "userName": user.name, "stopUrl": crate::routes::url("noerd.impersonation.stop", &Map::new()) })
            } else {
                Value::Null
            },
        },
        "urls": {
            "home": crate::routes::url("noerd.apps", &Map::new()),
            "logout": crate::routes::url("noerd.logout", &Map::new()),
            "state": crate::routes::url("noerd.shell.state", &Map::new()),
            "tenant": crate::routes::url("noerd.tenant.switch", &Map::new()),
        },
    }))
}

/// Whether the installation holds several tenants or may get more (PHP `Tenancy::multiple`).
pub async fn multiple_tenants() -> laravel::Result<bool> {
    if crate::config::tenants_multiple() {
        return Ok(true);
    }

    Ok(db::table("noerd_tenants").count().await? > 1)
}

/// Whether the person may create tenants (PHP `Tenancy::mayCreateTenant`).
pub fn may_create_tenant(is_admin: bool) -> bool {
    crate::config::tenants_multiple() && is_admin
}

async fn shows_switcher(ctx: &Ctx, is_admin: bool) -> laravel::Result<bool> {
    if !multiple_tenants().await? {
        return Ok(false);
    }

    Ok(ctx.accessible_tenant_ids().await?.len() > 1 || (may_create_tenant(is_admin) && crate::registry::shell::has_tenant_creation()))
}

async fn tenants(ctx: &Ctx, is_admin: bool) -> laravel::Result<Value> {
    let Some(user) = &ctx.user else {
        return Ok(Value::Null);
    };

    let ids = ctx.accessible_tenant_ids().await?;
    let rows = if ids.is_empty() {
        Vec::new()
    } else {
        crate::table::rows(&db::table("noerd_tenants").select(["id", "name"]).filter(col("id").is_in(&ids)).order_by("id")).await?
    };
    let selected = ctx.tenant_id();
    let items: Vec<Value> = rows.iter().map(|row| json!({ "id": row.get("id"), "name": row.get("name") })).collect();
    let current = rows
        .iter()
        .find(|row| row.get("id").and_then(Value::as_i64) == selected)
        .and_then(|row| row.get("name").and_then(Value::as_str))
        .map_or_else(|| ctx.t("Tenant"), str::to_owned);
    let create_url = if may_create_tenant(is_admin) { crate::registry::shell::tenant_creation_url(ctx, user).await } else { None };

    Ok(json!({
        "items": items,
        "selectedId": selected,
        "currentName": current,
        "showSearch": rows.len() >= TENANT_SEARCH_THRESHOLD,
        "createUrl": create_url,
    }))
}

async fn quick_menu(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
    let mut buttons = Vec::new();

    for button in quick_menu_buttons() {
        let Some(key) = button.get("key").and_then(Value::as_str) else {
            continue;
        };
        if !crate::registry::shell::has_quick_menu(key) {
            continue;
        }

        let mut apps: Vec<String> = button.get("app").map(crate::routes::scalar).into_iter().collect();
        apps.extend(button.get("apps").and_then(Value::as_array).into_iter().flatten().map(crate::routes::scalar));

        if let Some(policy) = button.get("policy").map(crate::routes::scalar)
            && !crate::access::passes_gate(ctx, &policy).await?
        {
            continue;
        }
        if !apps.is_empty() && !can_use_app(ctx, &apps).await? {
            continue;
        }

        if let Some(props) = crate::registry::shell::quick_menu_props(ctx, key).await? {
            buttons.push(json!({ "key": key, "props": props }));
        }
    }

    Ok(buttons)
}

/// The buttons of `app-configs/quick-menu.yml` (PHP `QuickMenuConfig::buttons`).
pub fn quick_menu_buttons() -> Vec<Value> {
    loader::root_file("quick-menu")
        .get("buttons")
        .and_then(Value::as_array)
        .map(|buttons| buttons.iter().filter(|button| button.is_object()).cloned().collect())
        .unwrap_or_default()
}

fn environment_banner(ctx: &Ctx) -> Value {
    let environment = laravel::config().app.env.to_string();
    let label = match environment.as_str() {
        "local" => "Local",
        "development" => "Development",
        "staging" => "Staging",
        _ => return Value::Null,
    };

    json!({ "environment": environment, "label": ctx.t(label) })
}

/// The navigation of the selected app: `source:` blocks expanded, entries without a target dropped, each block's
/// folded state read (PHP `NavigationService`).
pub async fn blocks(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
    let Some(app) = ctx.selected_app().map(|app| app.to_lowercase()) else {
        return Ok(Vec::new());
    };
    let Some(blocks) = loader::navigation_blocks(&app) else {
        return Ok(Vec::new());
    };

    let mut processed = Vec::new();
    for block in blocks.into_iter().filter(Value::is_object) {
        let mut block = block;
        let Some(map) = block.as_object_mut() else {
            continue;
        };

        if let Some(source) = map.get("source").and_then(Value::as_str).map(str::to_owned)
            && let Some(items) = crate::registry::dynamic_navigation(ctx, &source).await?
        {
            let entries = only_named(items, map.get("only"));
            if entries.is_empty() {
                continue;
            }
            map.insert("entries".into(), Value::Array(entries));
        }

        map.remove("source");
        map.remove("only");

        let entries = match map.get("entries") {
            Some(Value::Array(entries)) => entries.clone(),
            _ => Vec::new(),
        };
        let mut kept = Vec::new();
        for entry in entries {
            if shows_entry(ctx, &entry).await? {
                kept.push(entry);
            }
        }
        map.insert("entries".into(), Value::Array(kept));

        let title = map.get("title").map(crate::routes::scalar).unwrap_or_default();
        map.insert("show".into(), Value::Bool(!hidden(ctx, &format!("{BLOCK_HIDDEN}{title}"))));

        processed.push(block);
    }

    Ok(processed)
}

fn only_named(items: Vec<Value>, only: Option<&Value>) -> Vec<Value> {
    let Some(only) = only.filter(|only| !only.is_null()) else {
        return items;
    };
    let names: Vec<String> = match only {
        Value::Array(names) => names.iter().map(crate::routes::scalar).collect(),
        other => vec![crate::routes::scalar(other)],
    };

    names
        .iter()
        .filter_map(|name| items.iter().rev().find(|item| item.get("key").map(crate::routes::scalar).as_deref() == Some(name)).cloned())
        .collect()
}

/// A stale entry of an uninstalled module's route must not take the sidebar down.
async fn shows_entry(ctx: &Ctx, entry: &Value) -> laravel::Result<bool> {
    if !entry.is_object() {
        return Ok(true);
    }

    if let Some(feature) = entry.get("showIfFeature").map(crate::routes::scalar)
        && !crate::config::enabled(&feature)
    {
        return Ok(false);
    }
    if entry.get("access").and_then(Value::as_str) == Some("superAdmin") && !ctx.is_super_admin() {
        return Ok(false);
    }
    if entry.get("url").is_some() {
        return Ok(true);
    }

    let route = entry.get("route").and_then(Value::as_str).unwrap_or_default();
    Ok(!route.is_empty()
        && crate::routes::has(route)
        && crate::screen_access::opens(route)
        && crate::screen_access::allows_route(ctx, route).await?)
}

async fn navigation(ctx: &Ctx, blocks: &[Value]) -> laravel::Result<Value> {
    let mut presented = Vec::new();

    for (index, block) in blocks.iter().enumerate() {
        if !block.is_object() {
            continue;
        }
        let title = block.get("title").map(crate::routes::scalar).unwrap_or_default();
        let mut entries = Vec::new();
        for entry in block.get("entries").and_then(Value::as_array).into_iter().flatten().filter(|entry| entry.is_object()) {
            entries.push(entry_of(ctx, entry).await?);
        }
        let no_entries = block.get("entries").and_then(Value::as_array).is_none_or(Vec::is_empty);

        presented.push(json!({
            "key": index.to_string(),
            "title": ctx.t(&title),
            "rawTitle": title,
            "icon": block.get("icon").and_then(Value::as_str),
            "style": if block.get("displayMode").and_then(Value::as_str) == Some("buttons") { "buttons" } else { "list" },
            "isSubmenu": is_submenu(block),
            "expanded": truthy(block.get("show")),
            "entries": entries,
            "entry": if no_entries && block.get("route").is_some() { entry_of(ctx, block).await? } else { Value::Null },
        }));
    }

    let open = blocks
        .iter()
        .position(|block| is_submenu(block) && block.get("entries").and_then(Value::as_array).into_iter().flatten().any(|entry| entry.is_object() && is_active(ctx, entry)));

    Ok(json!({ "blocks": presented, "openSubmenu": open.map(|index| index.to_string()) }))
}

fn is_submenu(block: &Value) -> bool {
    block.get("submenu") == Some(&Value::Bool(true)) && block.get("entries").and_then(Value::as_array).is_some_and(|entries| !entries.is_empty())
}

/// One YAML navigation entry (PHP `ShellPresenter::entry`).
pub async fn entry_of(ctx: &Ctx, entry: &Value) -> laravel::Result<Value> {
    let link = crate::link::from_yaml(entry, &Value::Null, "page");
    let modal = link.as_ref().and_then(|link| link.get("modal")).and_then(Value::as_bool).unwrap_or(false);
    let create = match (&link, entry.get("route"), entry.get("newRoute")) {
        (Some(_), Some(_), Some(new_route)) if !modal => crate::link::from_yaml(
            &json!({ "route": new_route, "arguments": entry.get("arguments").cloned().unwrap_or(json!([])) }),
            &Value::Null,
            "modal",
        ),
        _ => None,
    };
    let key = ["route", "url", "title"].iter().find_map(|key| entry.get(*key).filter(|value| !value.is_null())).map(crate::routes::scalar).unwrap_or_default();
    let title = entry.get("title").map(crate::routes::scalar).unwrap_or_default();
    let new_tab = link.as_ref().and_then(|link| link.get("newTab")).and_then(Value::as_bool).unwrap_or(false);
    let count = match (&link, entry.get("count")) {
        (Some(_), Some(count)) => crate::counts::of_shell(ctx, count).await?,
        _ => Value::Null,
    };

    Ok(json!({
        "key": key,
        "title": ctx.t(&title),
        "icon": entry.get("icon").and_then(Value::as_str),
        "external": entry.get("url").is_some() && link.is_some() && new_tab,
        "isActive": is_active(ctx, entry),
        "link": link,
        "create": create,
        "count": count,
    }))
}

/// Whether the request is on the entry's page (PHP `NavigationSubmenus::isActiveEntry`).
pub fn is_active(ctx: &Ctx, entry: &Value) -> bool {
    if let Some(url) = entry.get("url").and_then(Value::as_str) {
        return ctx.path.trim_start_matches('/') == url.trim_start_matches('/');
    }

    entry.get("route").and_then(Value::as_str).is_some_and(|route| !route.is_empty() && crate::routes::is(ctx.route.as_deref(), route))
}
