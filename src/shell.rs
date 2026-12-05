//! The shell around every app page: sidebar, app bar, navigation, top bar
//! and the banners, each a screen of its own.

use serde_json::{Map, Value, json};

use crate::app_config;
use crate::models::{NoerdUser, Tenant};
use crate::screens::{self, Cx, Screen, object};
use crate::tenancy::SELECTED_APP;

pub const NAVIGATION_WIDTH: &str = "280px";
pub const APPS_WIDTH: &str = "80px";

const SHOW_SIDEBAR: &str = "noerd.shell.show_sidebar";
const SHOW_APPBAR: &str = "noerd.shell.show_appbar";
const NAVIGATION_WIDTH_KEY: &str = "noerd.shell.navigation_width";

pub fn register() {
    screens::register("noerd::layout.environment-banner", EnvironmentBanner);
    screens::register("noerd::layout.impersonation-banner", ImpersonationBanner);
    screens::register("noerd::layout.banner", Banner);
    screens::register("noerd::layout.sidebar", Sidebar);
    screens::register("noerd::layout.app-bar", AppBar);
    screens::register("noerd::layout.sidebar-navigation", SidebarNavigation);
    screens::register("noerd::layout.top-bar", TopBar);
    screens::register("noerd::layout.quick-menu", QuickMenu);
    screens::register("noerd::layout.dashboard-widgets", DashboardWidgets);
    screens::register("noerd::noerd-apps", NoerdApps);
}

/// The `shell` part of the shared `noerd` prop.
pub async fn shell(cx: &Cx) -> laravel::Result<Value> {
    let authenticated = cx.user.is_some();
    let has_navigation = authenticated && selected_app(cx).is_some();

    let environment_banner = cx.child("environmentBanner", "noerd::layout.environment-banner", Map::new()).await?;

    if !authenticated {
        return Ok(json!({
            "showSidebar": true,
            "showAppbar": true,
            "navigationWidth": NAVIGATION_WIDTH,
            "appsWidth": APPS_WIDTH,
            "hasNavigation": false,
            "environmentBanner": environment_banner,
            "impersonationBanner": null,
            "banner": null,
            "sidebar": null,
            "topBar": null,
        }));
    }

    Ok(json!({
        "showSidebar": cx.session.get::<bool>(SHOW_SIDEBAR).unwrap_or(true),
        "showAppbar": cx.session.get::<bool>(SHOW_APPBAR).unwrap_or(true),
        "navigationWidth": navigation_width(cx),
        "appsWidth": APPS_WIDTH,
        "hasNavigation": has_navigation,
        "environmentBanner": environment_banner,
        "impersonationBanner": cx.child("impersonationBanner", "noerd::layout.impersonation-banner", Map::new()).await?,
        "banner": cx.child("banner", "noerd::layout.banner", Map::new()).await?,
        // The app is a mount argument of the sidebar and its parts: another app renders them anew.
        "sidebar": cx.child("sidebar", "noerd::layout.sidebar", app_argument(cx)).await?,
        "topBar": cx.child("topBar", "noerd::layout.top-bar", Map::new()).await?,
    }))
}

/// Select the app $name and visit its start page.
async fn open_app(cx: &mut Cx, name: String) -> laravel::Result<()> {
    let Some(app) = crate::models::TenantApp::first_where(crate::models::TenantApp::name.eq(&name)).await? else {
        return Ok(());
    };

    cx.session.put(SELECTED_APP, &app.name);

    let path = screens::route_url(&app.route, &Map::new()).unwrap_or_else(|| crate::HOME_PATH.to_owned());
    cx.redirect(cx.url(&path));

    Ok(())
}

fn navigation_width(cx: &Cx) -> String {
    cx.session
        .get::<String>(NAVIGATION_WIDTH_KEY)
        .unwrap_or_else(|| NAVIGATION_WIDTH.to_owned())
}

fn app_argument(cx: &Cx) -> Map<String, Value> {
    Map::from_iter([("app".to_owned(), json!(selected_app(cx)))])
}

pub fn selected_app(cx: &Cx) -> Option<String> {
    cx.session.get::<String>(SELECTED_APP)
}

async fn tenant_apps(cx: &Cx) -> laravel::Result<Vec<Value>> {
    let Some(tenant_id) = cx.tenant_id else {
        return Ok(Vec::new());
    };
    let Some(tenant) = Tenant::find(tenant_id).await? else {
        return Ok(Vec::new());
    };

    Ok(tenant
        .apps()
        .await?
        .into_iter()
        .map(|app| {
            json!({
                "id": app.id,
                "name": app.name,
                "title": app.title,
                "icon": app.icon,
                "isActive": app.is_active,
            })
        })
        .collect())
}

async fn is_admin(cx: &Cx) -> laravel::Result<bool> {
    match (&cx.user, cx.tenant_id) {
        (Some(user), Some(tenant_id)) => user.is_admin_of(tenant_id).await,
        (Some(user), None) => Ok(user.super_admin),
        _ => Ok(false),
    }
}

struct EnvironmentBanner;

impl Screen for EnvironmentBanner {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let environment = laravel::config().app.env.as_str().to_owned();
        let local = !matches!(environment.as_str(), "production" | "prod");

        if local && std::env::var("NOERD_ENVIRONMENT_BANNER").is_ok_and(|flag| flag == "true") {
            cx.state = object(json!({ "environment": environment, "label": environment.to_uppercase(), "bgClass": "bg-amber-500" }));
        } else {
            cx.state = object(json!({ "environment": null, "label": "", "bgClass": "" }));
        }

        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

struct ImpersonationBanner;

impl Screen for ImpersonationBanner {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let active = crate::impersonation::active(cx);
        let name = if active { cx.user.as_ref().map(|user| user.name.clone()).unwrap_or_default() } else { String::new() };
        cx.state = object(json!({ "isImpersonating": active, "userName": name }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method == "stopImpersonating" {
            crate::impersonation::stop(cx).await?;
            cx.redirect(cx.url("/noerd/setup/users"));
        }
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

struct Banner;

impl Screen for Banner {
    fn writable(&self) -> Vec<&'static str> {
        vec!["dismissedBanners"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "banners": [], "dismissedBanners": [] }));
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({ "activeBanner": null }))
    }
}

struct Sidebar;

impl Screen for Sidebar {
    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        match method {
            "openHome" => cx.redirect(cx.url(crate::HOME_PATH)),
            "toggleAppbar" => {
                let shown = cx.session.get::<bool>(SHOW_APPBAR).unwrap_or(true);
                cx.session.put(SHOW_APPBAR, !shown);
            }
            "saveSidebarWidth" => {
                if let Some(width) = params.first().and_then(Value::as_str) {
                    cx.session.put(NAVIGATION_WIDTH_KEY, width);
                }
            }
            _ => {}
        }

        Ok(())
    }

    async fn mount(&self, _cx: &mut Cx) -> laravel::Result<()> {
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({
            "hasNavigation": selected_app(cx).is_some(),
            "navigationWidth": navigation_width(cx),
            "appBar": cx.child("appBar", "noerd::layout.app-bar", app_argument(cx)).await?,
            "navigation": cx.child("navigation", "noerd::layout.sidebar-navigation", app_argument(cx)).await?,
        }))
    }
}

struct AppBar;

impl Screen for AppBar {
    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        match method {
            "openApp" => open_app(cx, params.first().map(screens::scalar_string).unwrap_or_default()).await,
            "openHome" => {
                cx.redirect(cx.url(crate::HOME_PATH));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn mount(&self, _cx: &mut Cx) -> laravel::Result<()> {
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({
            "authenticated": cx.user.is_some(),
            "homeApp": "noerd-apps",
            "selectedApp": selected_app(cx),
            "apps": tenant_apps(cx).await?,
            "appVersion": "",
        }))
    }
}

struct SidebarNavigation;

impl Screen for SidebarNavigation {
    fn writable(&self) -> Vec<&'static str> {
        vec!["expanded"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let mut navigations = Vec::new();

        if let Some(app) = selected_app(cx)
            && let Value::Array(apps) = app_config::navigation(&app)
            && let Some(first) = apps.first()
            && let Some(Value::Array(menus)) = first.get("blockMenus")
        {
            navigations = menus
                .iter()
                .cloned()
                .map(|mut menu| {
                    if let Some(kind) = menu.as_object_mut().and_then(|menu| menu.remove("dynamic")) {
                        menu["navigations"] = Value::Array(dynamic_navigation(kind.as_str().unwrap_or_default()));
                    }
                    if let Some(Value::Array(entries)) = menu.get_mut("navigations") {
                        entries.retain(|entry| entry.get("config").and_then(Value::as_str).is_none_or(crate::config::enabled));
                    }
                    menu["show"] = Value::Bool(true);
                    menu
                })
                .collect();
        }

        let blocks: Vec<Value> = navigations
            .iter()
            .enumerate()
            .map(|(index, menu)| navigation_block(cx, index, menu))
            .collect();

        cx.state = object(json!({
            "expanded": navigations.iter().map(|_| true).collect::<Vec<_>>(),
            "navigations": navigations,
            "openSubmenu": null,
            "blocks": blocks,
        }));

        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

/// The entries a `dynamic:` block menu stands for.
fn dynamic_navigation(kind: &str) -> Vec<Value> {
    match kind {
        "setup-collections" => crate::setup::collections::all()
            .into_iter()
            .map(|definition| {
                json!({
                    "title": definition["titleList"],
                    "link": format!("/noerd/setup/collections?key={}", definition["key"].as_str().unwrap_or_default()),
                    "heroicon": "archive-box",
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn navigation_block(cx: &Cx, index: usize, menu: &Value) -> Value {
    let title = menu.get("title").and_then(Value::as_str).unwrap_or_default();

    let entries: Vec<Value> = menu
        .get("navigations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| navigation_entry(cx, entry))
        .collect();

    json!({
        "key": index,
        "title": crate::i18n::translate(cx, title),
        "rawTitle": title,
        "heroicon": menu.get("heroicon").cloned().unwrap_or(Value::Null),
        "style": "list",
        "isSubmenu": false,
        "entries": entries,
        "entry": null,
    })
}

fn navigation_entry(cx: &Cx, entry: &Value) -> Value {
    let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
    let route_name = text("route");
    let link = text("link");
    let external = link.clone().filter(|link| !link.starts_with('/'));

    let path = route_name
        .as_deref()
        .and_then(|name| screens::route_url(name, &Map::new()))
        .or_else(|| link.clone().filter(|link| link.starts_with('/')));
    let href = external.clone().or_else(|| path.as_deref().map(|path| cx.url(path)));
    let is_active = path.as_deref().is_some_and(|path| match path.split_once('?') {
        Some((page, query)) => page == cx.page_path && query.split('&').all(|pair| pair.split_once('=').is_some_and(|(key, value)| cx.query.get(key).map(screens::scalar_string).as_deref() == Some(value))),
        None => path == cx.page_path,
    });

    json!({
        "title": crate::i18n::translate(cx, &text("title").unwrap_or_default()),
        "heroicon": entry.get("heroicon").cloned().unwrap_or(Value::Null),
        "external": external.is_some(),
        "hasTarget": href.is_some() || entry.get("modalComponent").is_some(),
        "isActive": is_active,
        "href": href,
        "isLink": false,
        "modalRoute": entry.get("modalRoute").cloned().unwrap_or(Value::Null),
        "modalComponent": entry.get("modalComponent").cloned().unwrap_or(Value::Null),
        "arguments": entry.get("arguments").cloned().unwrap_or(json!([])),
        "newRoute": entry.get("newRoute").cloned().unwrap_or(Value::Null),
        "newComponent": entry.get("newComponent").cloned().unwrap_or(Value::Null),
        "newArguments": entry.get("newArguments").cloned().unwrap_or(json!([])),
        "newSize": entry.get("newSize").cloned().unwrap_or(Value::Null),
        "key": route_name.or_else(|| text("title")).unwrap_or_default(),
    })
}

struct TopBar;

impl Screen for TopBar {
    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        let flag = params.first().is_none_or(screens::as_bool);

        match method {
            "setSidebarVisibility" => cx.session.put(SHOW_SIDEBAR, flag),
            "setAppbarVisibility" => cx.session.put(SHOW_APPBAR, flag),
            "logout" => {
                if let Some(auth) = &cx.auth {
                    auth.logout().await?;
                }
                cx.redirect(cx.url(crate::LOGIN_PATH));
            }
            _ => {}
        }

        Ok(())
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "topBarComponents": [] }));
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({
            "hasNavigation": selected_app(cx).is_some(),
            "isAdmin": is_admin(cx).await?,
            "initials": cx.user.as_ref().map(NoerdUser::initials).unwrap_or_default(),
            "showProfile": true,
            "profileUrl": cx.url("/noerd/user"),
            "setupUrl": cx.url("/noerd/setup"),
            "quickMenu": cx.child("quickMenu", "noerd::layout.quick-menu", Map::new()).await?,
            "slots": [],
        }))
    }
}

struct QuickMenu;

impl Screen for QuickMenu {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "config": { "buttons": [] } }));
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({ "tenantSwitcher": null, "buttons": [] }))
    }
}

struct DashboardWidgets;

impl Screen for DashboardWidgets {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "widgets": [] }));
        Ok(())
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({ "widgets": [] }))
    }
}

/// The app launcher: every app of the tenant.
struct NoerdApps;

impl Screen for NoerdApps {
    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        match method {
            "openApp" => open_app(cx, params.first().map(screens::scalar_string).unwrap_or_default()).await,
            "openHome" => {
                cx.redirect(cx.url(crate::HOME_PATH));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = object(json!({ "overviewComponents": [] }));
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({
            "apps": tenant_apps(cx).await?,
            "selectedApp": selected_app(cx),
            "overview": [],
            "dashboardWidgets": cx.child("dashboardWidgets", "noerd::layout.dashboard-widgets", Map::new()).await?,
        }))
    }
}
