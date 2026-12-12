//! The shell around every page of a signed-in person (PHP `ShellPresenter`):
//! the apps of the tenant, the navigation of the selected app, the tenants to
//! switch to, the quick menu, the banners and the URLs the shell posts to.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, RwLock};

use laravel::db::{self, col};
use serde_json::{Map, Value, json};

use crate::ctx::{Ctx, HOME_APP};
use crate::link::truthy;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

type QuickMenuProps = Arc<dyn Fn(Ctx) -> BoxFuture<'static, laravel::Result<Option<Value>>> + Send + Sync>;

static QUICK_MENU: LazyLock<RwLock<Vec<(String, QuickMenuProps)>>> = LazyLock::new(Default::default);

/// Register the quick menu entry $key: its props, `None` to leave it out.
pub fn register_quick_menu<F, Fut>(key: &str, props: F)
where
    F: Fn(Ctx) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
{
    let props: QuickMenuProps = Arc::new(move |ctx| Box::pin(props(ctx)));
    QUICK_MENU.write().expect("quick menu").push((key.to_owned(), props));
}

/// The session keys of what the person folded away.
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

/// One app of the selected tenant, as its row and pivot.
#[derive(Clone, Debug)]
pub struct AssignedApp {
    pub id: i64,
    pub name: String,
    pub title: String,
    pub icon: String,
    pub route: String,
    pub is_active: bool,
    pub is_hidden: bool,
    pub sort_order: i64,
}

impl AssignedApp {
    /// The app's module is installed here: its route is registered.
    pub fn is_installed(&self) -> bool {
        !self.route.is_empty() && crate::routes::has(&self.route)
    }
}

/// The active apps assigned to the tenant $tenant_id, in their order.
pub async fn tenant_apps(tenant_id: i64) -> laravel::Result<Vec<AssignedApp>> {
    let rows = crate::table::rows(
        &db::table("tenant_apps")
            .join("tenant_app", col("tenant_app.tenant_app_id").eq(col("tenant_apps.id")))
            .select([
                "tenant_apps.id",
                "tenant_apps.name",
                "tenant_apps.title",
                "tenant_apps.icon",
                "tenant_apps.route",
                "tenant_apps.is_active",
                "tenant_app.is_hidden",
                "tenant_app.sort_order",
            ])
            .filter(col("tenant_app.tenant_id").eq(tenant_id) & col("tenant_apps.is_active").eq(true))
            .order_by("tenant_app.sort_order"),
    )
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| AssignedApp {
            id: row.get("id").and_then(Value::as_i64).unwrap_or_default(),
            name: text(&row, "name"),
            title: text(&row, "title"),
            icon: text(&row, "icon"),
            route: text(&row, "route"),
            is_active: truthy(row.get("is_active")),
            is_hidden: truthy(row.get("is_hidden")),
            sort_order: row.get("sort_order").and_then(Value::as_i64).unwrap_or_default(),
        })
        .collect())
}

fn text(row: &Map<String, Value>, key: &str) -> String {
    row.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// The apps of the selected tenant the person may open (PHP `ShellPresenter::apps`).
pub async fn apps(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(Vec::new());
    };

    Ok(tenant_apps(tenant_id)
        .await?
        .into_iter()
        .filter(|app| !app.is_hidden && app.is_installed())
        .map(|app| {
            json!({
                "id": app.id,
                "name": app.name,
                "title": app.title,
                "icon": app.icon,
                "isActive": app.is_active,
                "url": crate::routes::url_with("noerd.apps.open", &[("app", json!(app.name))]),
            })
        })
        .collect())
}

/// Whether the tenant $tenant_id uses one of $apps (PHP `AccessHelper::canUseApp`).
pub async fn uses_app(tenant_id: Option<i64>, apps: &[String]) -> laravel::Result<bool> {
    let Some(tenant_id) = tenant_id else {
        return Ok(false);
    };

    let assigned = tenant_apps(tenant_id).await?;
    Ok(apps.iter().any(|app| assigned.iter().any(|assigned| assigned.name.eq_ignore_ascii_case(app))))
}

/// The shell of a full page.
pub async fn present(ctx: &Ctx) -> laravel::Result<Value> {
    let Some(user) = &ctx.user else {
        return Ok(Value::Null);
    };

    let is_admin = ctx.is_admin().await?;
    let blocks = block_menus(ctx);
    let impersonating = crate::auth::impersonating(ctx);

    Ok(json!({
        "showSidebar": !hidden(ctx, SIDEBAR_HIDDEN),
        "appBarEnabled": !crate::config::hide_app_bar(),
        "showAppbar": !crate::config::hide_app_bar() && !hidden(ctx, APP_BAR_HIDDEN),
        "navigationWidth": crate::config::navigation_width(),
        "appsWidth": crate::config::apps_width(),
        "homeApp": HOME_APP,
        "selectedApp": ctx.selected_app(),
        "appVersion": crate::config::app_version(),
        "apps": apps(ctx).await?,
        "navigation": if blocks.is_empty() { Value::Null } else { navigation(ctx, &blocks) },
        "user": {
            "initials": user.initials(),
            "isAdmin": is_admin,
            "profileUrl": if impersonating { None } else { crate::routes::url("noerd.profile", &Map::new()) },
            "setupUrl": if is_admin { crate::routes::url("noerd.setup", &Map::new()) } else { None },
        },
        "tenants": if shows_switcher(ctx, is_admin).await? { tenants(ctx, is_admin).await? } else { Value::Null },
        "quickMenu": quick_menu(ctx).await?,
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

/// Whether the person may create tenants (PHP `Tenancy::mayCreateTenant`).
pub fn may_create_tenant(is_admin: bool) -> bool {
    crate::config::tenants_multiple() && is_admin && crate::config::new_tenant()
}

async fn shows_switcher(ctx: &Ctx, is_admin: bool) -> laravel::Result<bool> {
    let Some(user) = &ctx.user else {
        return Ok(false);
    };

    Ok(crate::config::tenants_multiple() && (user.accessible_tenant_ids().await?.len() > 1 || may_create_tenant(is_admin)))
}

async fn tenants(ctx: &Ctx, is_admin: bool) -> laravel::Result<Value> {
    let Some(user) = &ctx.user else {
        return Ok(Value::Null);
    };

    let ids = user.accessible_tenant_ids().await?;
    let rows = if ids.is_empty() {
        Vec::new()
    } else {
        crate::table::rows(&db::table("tenants").select(["id", "name"]).filter(col("id").is_in(&ids)).order_by("id")).await?
    };
    let selected = ctx.tenant_id();
    let items: Vec<Value> = rows.iter().map(|row| json!({ "id": row.get("id"), "name": row.get("name") })).collect();
    let current = rows
        .iter()
        .find(|row| row.get("id").and_then(Value::as_i64) == selected)
        .and_then(|row| row.get("name").and_then(Value::as_str))
        .map_or_else(|| ctx.t("Tenant"), str::to_owned);

    Ok(json!({
        "items": items,
        "selectedId": selected,
        "currentName": current,
        "showSearch": rows.len() >= 8,
        "createUrl": if may_create_tenant(is_admin) { crate::routes::url("noerd.create-tenant", &Map::new()) } else { None },
    }))
}

async fn quick_menu(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
    let Some(config) = crate::app_config::quick_menu() else {
        return Ok(Vec::new());
    };

    let registered: Vec<(String, QuickMenuProps)> = QUICK_MENU.read().expect("quick menu").clone();
    let mut buttons = Vec::new();

    for button in config.get("buttons").and_then(Value::as_array).into_iter().flatten() {
        let Some(key) = button.get("key").or_else(|| button.get("component")).and_then(Value::as_str) else {
            continue;
        };
        let Some((_, props)) = registered.iter().find(|(known, _)| known == key) else {
            continue;
        };

        let mut apps: Vec<String> = button.get("app").and_then(Value::as_str).map(str::to_owned).into_iter().collect();
        apps.extend(button.get("apps").and_then(Value::as_array).into_iter().flatten().map(crate::routes::scalar));

        if !apps.is_empty() && !uses_app(ctx.tenant_id(), &apps).await? {
            continue;
        }

        if let Some(props) = props(ctx.clone()).await? {
            buttons.push(json!({ "key": key, "props": props }));
        }
    }

    Ok(buttons)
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

/// The block menus of the selected app's navigation: dynamic blocks filled,
/// entries without a target dropped, each block's folded state read.
pub fn block_menus(ctx: &Ctx) -> Vec<Value> {
    let Some(app) = ctx.selected_app() else {
        return Vec::new();
    };
    let Some(navigation) = crate::app_config::navigation(&app) else {
        return Vec::new();
    };
    let Some(blocks) = navigation.get(0).and_then(|app| app.get("blockMenus")).and_then(Value::as_array) else {
        return Vec::new();
    };

    blocks
        .iter()
        .map(|block| {
            let mut block = block.clone();
            let Some(map) = block.as_object_mut() else {
                return block;
            };

            if let Some(dynamic) = map.remove("dynamic").and_then(|value| value.as_str().map(str::to_owned)) {
                map.insert("navigations".to_owned(), Value::Array(dynamic_entries(&dynamic)));
            }

            let entries: Vec<Value> = map.get("navigations").and_then(Value::as_array).into_iter().flatten().filter(|entry| shows_entry(ctx, entry)).cloned().collect();
            map.insert("navigations".to_owned(), Value::Array(entries));

            let title = map.get("title").map(crate::routes::scalar).unwrap_or_default();
            map.insert("show".to_owned(), Value::Bool(!hidden(ctx, &format!("{BLOCK_HIDDEN}{title}"))));

            block
        })
        .collect()
}

fn dynamic_entries(kind: &str) -> Vec<Value> {
    if kind != "setup-collections" || !crate::routes::has("noerd.setup-collections.index") {
        return Vec::new();
    }

    crate::app_config::collections()
        .into_iter()
        .map(|(file, config)| {
            json!({
                "title": config.get("titleList").cloned().unwrap_or(Value::Null),
                "link": crate::routes::url_with("noerd.setup-collections.index", &[("key", json!(file))]),
                "heroicon": "archive-box",
            })
        })
        .collect()
}

fn shows_entry(ctx: &Ctx, entry: &Value) -> bool {
    if let Some(key) = entry.get("config").and_then(Value::as_str)
        && !crate::config::enabled(key)
    {
        return false;
    }

    if truthy(entry.get("superAdmin")) && !ctx.is_super_admin() {
        return false;
    }

    if entry.get("link").is_some() || entry.get("modalComponent").is_some() {
        return true;
    }

    let has_route = |key: &str| entry.get(key).and_then(Value::as_str).is_some_and(|name| !name.is_empty() && crate::routes::has(name));
    has_route("modalRoute") || has_route("route")
}

fn navigation(ctx: &Ctx, blocks: &[Value]) -> Value {
    let presented: Vec<Value> = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| block.is_object())
        .map(|(index, block)| {
            let title = block.get("title").map(crate::routes::scalar).unwrap_or_default();
            let entries: Vec<Value> = block.get("navigations").and_then(Value::as_array).into_iter().flatten().filter(|entry| entry.is_object()).map(|entry| entry_of(ctx, entry)).collect();
            let no_entries = block.get("navigations").and_then(Value::as_array).is_none_or(Vec::is_empty);

            json!({
                "key": index.to_string(),
                "title": ctx.t(&title),
                "rawTitle": title,
                "heroicon": block.get("heroicon").and_then(Value::as_str),
                "style": if block.get("style").and_then(Value::as_str) == Some("buttons") { "buttons" } else { "list" },
                "isSubmenu": is_submenu(block),
                "expanded": truthy(block.get("show")),
                "entries": entries,
                "entry": if no_entries && block.get("route").is_some() { entry_of(ctx, block) } else { Value::Null },
            })
        })
        .collect();

    let open = blocks.iter().position(|block| is_submenu(block) && block.get("navigations").and_then(Value::as_array).into_iter().flatten().any(|entry| is_active(ctx, entry)));

    json!({ "blocks": presented, "openSubmenu": open.map(|index| index.to_string()) })
}

fn is_submenu(block: &Value) -> bool {
    block.get("submenu") == Some(&Value::Bool(true)) && block.get("navigations").and_then(Value::as_array).is_some_and(|entries| !entries.is_empty())
}

/// One YAML navigation entry (PHP `ShellPresenter::entry`).
pub fn entry_of(ctx: &Ctx, entry: &Value) -> Value {
    let link = crate::link::from_yaml(entry, &Value::Null, "");
    let modal = link.as_ref().and_then(|link| link.get("modal")).and_then(Value::as_bool).unwrap_or(false);
    let create = if link.is_some() && !modal && entry.get("link").is_none() { crate::link::from_yaml(entry, &Value::Null, "new") } else { None };
    let key = ["route", "modalRoute", "link", "title"].iter().find_map(|key| entry.get(*key)).map(crate::routes::scalar).unwrap_or_default();
    let title = entry.get("title").map(crate::routes::scalar).unwrap_or_default();

    json!({
        "key": key,
        "title": ctx.t(&title),
        "heroicon": entry.get("heroicon").and_then(Value::as_str),
        "external": entry.get("external").is_some(),
        "isActive": is_active(ctx, entry),
        "link": link,
        "create": create,
    })
}

fn is_active(ctx: &Ctx, entry: &Value) -> bool {
    if let Some(link) = entry.get("link").and_then(Value::as_str) {
        let wanted = link.trim_start_matches('/');
        let wanted = wanted.split('?').next().unwrap_or(wanted);
        return ctx.path.trim_start_matches('/') == wanted;
    }

    entry.get("route").and_then(Value::as_str).is_some_and(|route| !route.is_empty() && crate::routes::is(ctx.route.as_deref(), route))
}
