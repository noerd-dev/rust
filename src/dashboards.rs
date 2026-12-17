//! The start page of an app (PHP `Dashboard`, `DashboardSection`, `DashboardCard`, `DashboardController`): its YAML
//! holds title, access and cards; a module registers a dashboard for the cards a YAML cannot state.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use laravel::http::{IntoResponse, Request, Response};
use laravel::inertia::{self, Props};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::routes::{Screen, ScreenKind};
use crate::shell::BoxFuture;

/// A dashboard of a module (PHP `Dashboard`).
pub trait Dashboard: Send + Sync + 'static {
    /// The YAML, `hr::hr-dashboard`.
    fn yaml(&self) -> &'static str;

    /// The sections the YAML cannot state, merged into the YAML section of the same title.
    fn sections<'a>(&'a self, _ctx: &'a Ctx) -> BoxFuture<'a, laravel::Result<Vec<Value>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Props of the page beside `dashboard`.
    fn props<'a>(&'a self, _ctx: &'a Ctx) -> BoxFuture<'a, laravel::Result<Map<String, Value>>> {
        Box::pin(async { Ok(Map::new()) })
    }
}

/// A dashboard that is nothing but its YAML.
pub struct YamlDashboard(pub &'static str);

impl Dashboard for YamlDashboard {
    fn yaml(&self) -> &'static str {
        self.0
    }
}

static REGISTRY: LazyLock<RwLock<HashMap<&'static str, Arc<dyn Dashboard>>>> = LazyLock::new(Default::default);
static PAGES: LazyLock<RwLock<HashMap<String, String>>> = LazyLock::new(Default::default);

/// The route line of a dashboard (PHP `Route::noerd('hr', HrDashboard::class)`).
pub struct Registration {
    uri: String,
    dashboard: Arc<dyn Dashboard>,
    name: Option<String>,
    page: Option<String>,
}

pub fn noerd(uri: &str, dashboard: impl Dashboard) -> Registration {
    Registration { uri: format!("/{}", uri.trim_matches('/')), dashboard: Arc::new(dashboard), name: None, page: None }
}

impl Registration {
    pub fn name(mut self, base: &str) -> Self {
        self.name = Some(base.to_owned());
        self
    }

    /// The Inertia page instead of the one the YAML names (PHP `new Screen(ScreenKind::Dashboard, 'noerd/Dashboard', …)`).
    pub fn page(mut self, page: &str) -> Self {
        self.page = Some(page.to_owned());
        self
    }

    pub fn register(self, router: &mut laravel::routing::Router) {
        let yaml = self.dashboard.yaml();
        let base = self.name.clone().unwrap_or_else(|| crate::screens::base_of(&self.uri));
        REGISTRY.write().expect("dashboards").insert(yaml, self.dashboard);
        let screen = Screen {
            kind: ScreenKind::Dashboard,
            page: "show".to_owned(),
            resource: None,
            list_yaml: None,
            detail_yaml: None,
            component: Some(yaml.to_owned()),
            base: Some(base.clone()),
        };
        if let Some(page) = self.page {
            PAGES.write().expect("dashboard pages").insert(base.clone(), page);
        }
        crate::routes::name_screen(&base, "GET", &self.uri, screen, Vec::new());
        router.get(&self.uri, show);
    }
}

fn of_screen(screen: &Screen) -> Option<Arc<dyn Dashboard>> {
    REGISTRY.read().expect("dashboards").get(screen.component.as_deref()?).cloned()
}

fn config(yaml: &str) -> Value {
    crate::screen_access::path_of("dashboard", Some(yaml))
        .and_then(|path| crate::app_configs::loader::parse_file(&path).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn entries<'a>(config: &'a Value, key: &str) -> Vec<&'a Value> {
    match config.get(key) {
        Some(Value::Array(items)) => items.iter().filter(|item| item.is_object() || item.is_array()).collect(),
        Some(Value::Object(map)) => map.values().filter(|item| item.is_object() || item.is_array()).collect(),
        _ => Vec::new(),
    }
}

/// A section of a dashboard YAML as the page shows it (PHP `DashboardSection::fromYaml()->toArray()`).
async fn section(ctx: &Ctx, config: &Value) -> laravel::Result<Value> {
    let text = config.get("text").and_then(Value::as_str).filter(|text| !text.is_empty());
    let actions: Vec<Value> = entries(config, "actions").into_iter().filter_map(|entry| action(ctx, entry)).collect();
    let mut cards = Vec::new();
    for entry in entries(config, "cards") {
        if let Some(card) = card(ctx, entry).await? {
            cards.push(card);
        }
    }
    Ok(json!({
        "title": ctx.t(&crate::routes::scalar(config.get("title").unwrap_or(&Value::Null))),
        "text": text.map(|text| ctx.t(text)),
        "actions": actions,
        "cards": cards,
    }))
}

fn action(ctx: &Ctx, config: &Value) -> Option<Value> {
    let link = crate::link::from_yaml(config, &Value::Null, "modal")?;
    Some(json!({
        "label": ctx.t(&crate::routes::scalar(config.get("label").unwrap_or(&Value::Null))),
        "icon": config.get("icon").and_then(Value::as_str),
        "style": if config.get("style").and_then(Value::as_str) == Some("secondary") { "secondary" } else { "primary" },
        "link": link,
    }))
}

/// A card of a dashboard YAML, `None` when its route is not offered (PHP `DashboardCard::fromYaml()->toArray()`).
async fn card(ctx: &Ctx, config: &Value) -> laravel::Result<Option<Value>> {
    let link = if config.get("route").is_some_and(|route| !route.is_null()) || config.get("url").is_some_and(|url| !url.is_null()) {
        let arguments = crate::link::arguments(config.get("arguments").unwrap_or(&Value::Null), &json!({ "userId": ctx.user_id() }));
        let mut target = Map::new();
        target.insert("in".into(), json!("page"));
        for key in ["route", "url", "in"] {
            if let Some(value) = config.get(key) {
                target.insert(key.into(), value.clone());
            }
        }
        target.insert("arguments".into(), Value::Object(arguments));
        match crate::link::from_yaml(&Value::Object(target), &Value::Null, "modal") {
            Some(link) => Some(link),
            None => return Ok(None),
        }
    } else {
        None
    };
    let figure = match config.get("count") {
        Some(count) => crate::counts::of_shell(ctx, count).await?,
        None => Value::Null,
    };
    let locale = crate::formatting::of(ctx).await?.locale;
    let value = crate::counts::format(&figure, &locale);
    let hidden = config.get("hideWhenEmpty") == Some(&json!(true));
    let empty = match crate::format::numeric(&figure) {
        Some(number) => number == 0.0,
        None => value.as_str().is_none_or(str::is_empty),
    };
    if hidden && empty {
        return Ok(None);
    }
    Ok(Some(json!({
        "title": ctx.t(&crate::routes::scalar(config.get("title").unwrap_or(&Value::Null))),
        "icon": config.get("icon").and_then(Value::as_str),
        "image": Value::Null,
        "value": value,
        "accent": config.get("accent") == Some(&json!(true)),
        "link": link,
    })))
}

/// The sections of $dashboard, those of one title merged, the empty ones left out (PHP `Dashboard::present()`).
pub async fn present(ctx: &Ctx, dashboard: &dyn Dashboard) -> laravel::Result<Vec<Value>> {
    let config = config(dashboard.yaml());
    let mut presented: Vec<Value> = Vec::new();
    for entry in entries(&config, "sections").into_iter().filter(|entry| entry.is_object()) {
        presented.push(section(ctx, entry).await?);
    }
    presented.extend(dashboard.sections(ctx).await?);

    let mut sections: Vec<Value> = Vec::new();
    for section in presented {
        let title = section.get("title").cloned().unwrap_or(Value::Null);
        match sections.iter_mut().find(|known| known.get("title") == Some(&title)) {
            None => sections.push(section),
            Some(known) => {
                if known.get("text").is_none_or(Value::is_null) {
                    known["text"] = section.get("text").cloned().unwrap_or(Value::Null);
                }
                for key in ["actions", "cards"] {
                    let more = section.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
                    if let Some(items) = known.get_mut(key).and_then(Value::as_array_mut) {
                        items.extend(more);
                    }
                }
            }
        }
    }
    let filled = |section: &Value| {
        !section.get("text").is_none_or(Value::is_null)
            || section.get("actions").and_then(Value::as_array).is_some_and(|items| !items.is_empty())
            || section.get("cards").and_then(Value::as_array).is_some_and(|items| !items.is_empty())
    };
    Ok(sections.into_iter().filter(filled).collect())
}

/// `GET {uri}` (PHP `DashboardController`).
async fn show(request: Request) -> laravel::Result<Response> {
    let (ctx, screen, _) = match crate::screens::enter(request).await {
        Ok(entered) => entered,
        Err(response) => return Ok(response),
    };
    let Some(dashboard) = of_screen(&screen) else {
        return Ok(crate::screens::errors_page(&ctx, 404));
    };
    let title = config(dashboard.yaml()).get("title").map(crate::routes::scalar).unwrap_or_default();
    let mut props = Props::new();
    props.insert("screen", inertia::always(screen.kind.as_str()));
    props.insert("dashboard", json!({ "title": ctx.t(&title), "sections": present(&ctx, &*dashboard).await? }));
    for (key, value) in dashboard.props(&ctx).await? {
        props.insert(key, value);
    }
    let named = screen.base.as_ref().and_then(|base| PAGES.read().expect("dashboard pages").get(base).cloned());
    let page = named.or_else(|| crate::app_configs::naming::page_of_component(dashboard.yaml())).unwrap_or_default();
    Ok(inertia::render(&page, props).into_response())
}
