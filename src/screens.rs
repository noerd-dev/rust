//! The routes of a resource's list and form (PHP `Route::noerd()`, `PendingScreenRegistration`, `ResourceController`,
//! `ResourceListing`, `ResourceForm` and `ScreenAccessMiddleware`).

use laravel::auth::Auth;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia, Props, ValidationErrors};
use laravel::routing::Router;
use serde_json::{Map, Value, json};

use crate::app_configs::naming;
use crate::ctx::Ctx;
use crate::presenters::{detail, list};
use crate::resources::call::{Call, ResourceContext};
use crate::resources::{self, ResourceError, gateway, layout};
use crate::routes::{self, Screen, ScreenKind};
use crate::screen_access::{self, Verdict};

/// At most so many records a bulk step changes (PHP `ResourceListing::BULK_LIMIT`).
pub const BULK_LIMIT: usize = 500;

/// The list step that deletes the selected records (PHP `ResourceList::DELETE_SELECTED`).
pub const DELETE_SELECTED: &str = "delete_selected";

/// The registration of a resource's routes: `noerd(router, "/noerd/setup/languages", "noerd_language").name("noerd.languages")`.
pub struct Registration {
    uri: String,
    resource: &'static str,
    name: Option<String>,
    only: Option<Vec<&'static str>>,
    except: Vec<&'static str>,
}

/// PHP `Route::noerd($uri, Resource::class)`.
pub fn noerd(uri: &str, resource: &'static str) -> Registration {
    Registration { uri: uri.trim_end_matches('/').to_owned(), resource, name: None, only: None, except: Vec::new() }
}

/// PHP `PendingScreenRegistration::baseOf()`: the URI's literal segments joined by dots.
pub fn base_of(uri: &str) -> String {
    uri.split('/').filter(|part| !part.is_empty() && !part.starts_with('{')).collect::<Vec<_>>().join(".")
}

type Handler = fn(Inertia, Auth<crate::models::NoerdUser>, Request) -> crate::shell::BoxFuture<'static, laravel::Result<Response>>;

impl Registration {
    pub fn name(mut self, base: &str) -> Self {
        self.name = Some(base.to_owned());
        self
    }

    pub fn only(mut self, routes: &[&'static str]) -> Self {
        self.only = Some(routes.to_vec());
        self
    }

    pub fn except(mut self, routes: &[&'static str]) -> Self {
        self.except = routes.to_vec();
        self
    }

    fn keeps(&self, suffix: &str) -> bool {
        let route = suffix.trim_start_matches('.').split('.').next().unwrap_or_default();
        suffix.is_empty() || (self.only.as_ref().is_none_or(|only| only.contains(&route)) && !self.except.contains(&route))
    }

    /// Register the routes on the router.
    pub fn register(self, router: &mut Router) {
        let resource = resources::get(self.resource).unwrap_or_else(|| panic!("No resource [{}] is registered.", self.resource));
        let base = self.name.clone().unwrap_or_else(|| base_of(&self.uri));
        let uri = self.uri.clone();
        let screen = |kind: ScreenKind, page: &str| Screen {
            kind,
            page: page.to_owned(),
            resource: Some(self.resource.to_owned()),
            list_yaml: resource.list_yaml().map(str::to_owned),
            detail_yaml: resource.detail_yaml().map(str::to_owned),
            component: None,
            base: Some(base.clone()),
        };

        let mut routes: Vec<(ScreenKind, &[&'static str], String, &str, Handler)> = Vec::new();
        if resource.list_yaml().is_some() {
            routes.extend([
                (ScreenKind::List, &["GET"][..], uri.clone(), ".index", boxed!(index)),
                (ScreenKind::List, &["GET"][..], format!("{uri}/export"), ".export", boxed!(export)),
                (ScreenKind::List, &["POST"][..], format!("{uri}/bulk/{{action}}"), ".bulk", boxed!(bulk)),
                (ScreenKind::List, &["POST"][..], format!("{uri}/reorder"), ".reorder", boxed!(reorder)),
                (ScreenKind::List, &["GET"][..], format!("{uri}/dialogs/{{dialog}}"), ".type-dialog", with_auth!(crate::dialogs::show)),
                (ScreenKind::List, &["POST"][..], format!("{uri}/dialogs/{{dialog}}"), ".type-dialog.store", with_auth!(crate::dialogs::store)),
            ]);
        }
        if resource.detail_yaml().is_some() {
            routes.extend([
                (ScreenKind::Detail, &["GET"][..], format!("{uri}/create"), ".create", boxed!(create)),
                (ScreenKind::Detail, &["POST"][..], uri.clone(), ".store", boxed!(store)),
                (ScreenKind::Detail, &["GET"][..], format!("{uri}/{{modelId}}"), ".show", boxed!(show)),
                (ScreenKind::Detail, &["GET"][..], format!("{uri}/{{modelId}}/edit"), ".edit", boxed!(edit)),
                (ScreenKind::Detail, &["PUT", "PATCH"][..], format!("{uri}/{{modelId}}"), ".update", boxed!(update)),
                (ScreenKind::Detail, &["DELETE"][..], format!("{uri}/{{modelId}}"), ".destroy", boxed!(destroy)),
                (ScreenKind::Detail, &["POST"][..], format!("{uri}/changed"), ".changed", boxed!(changed)),
            ]);
        }
        let first = if resource.list_yaml().is_some() { ScreenKind::List } else { ScreenKind::Detail };
        routes.extend([
            (first, &["POST"][..], format!("{uri}/{{modelId}}/actions/{{action}}"), ".action", with_auth!(act)),
            (first, &["GET"][..], format!("{uri}/{{modelId}}/dialogs/{{dialog}}"), ".dialog", with_auth!(crate::dialogs::show)),
            (first, &["POST"][..], format!("{uri}/{{modelId}}/dialogs/{{dialog}}"), ".dialog.store", with_auth!(crate::dialogs::store)),
            (first, &["GET"][..], format!("{uri}/{{modelId}}/lookups/{{lookup}}"), ".lookup", boxed!(not_offered)),
            (first, &["GET"][..], format!("{uri}/lookups/{{lookup}}"), ".type-lookup", boxed!(not_offered)),
        ]);

        for (kind, methods, path, suffix, handler) in routes {
            if !self.keeps(suffix) {
                continue;
            }
            routes::name_screen(&format!("{base}{suffix}"), methods[0], &path, screen(kind, suffix.trim_start_matches('.')), Vec::new());
            for method in &methods[1..] {
                routes::also(&format!("{base}{suffix}"), method, &path);
            }
            for method in methods {
                match *method {
                    "GET" => router.get(&path, handler),
                    "POST" => router.post(&path, handler),
                    "PUT" => router.put(&path, handler),
                    "PATCH" => router.patch(&path, handler),
                    _ => router.delete(&path, handler),
                };
            }
        }
    }
}

macro_rules! boxed {
    ($handler:ident) => {
        (|inertia: Inertia, _auth: Auth<crate::models::NoerdUser>, request: Request| -> crate::shell::BoxFuture<'static, laravel::Result<Response>> {
            Box::pin($handler(inertia, request))
        }) as Handler
    };
}
use boxed;

macro_rules! with_auth {
    ($handler:path) => {
        (|inertia: Inertia, auth: Auth<crate::models::NoerdUser>, request: Request| -> crate::shell::BoxFuture<'static, laravel::Result<Response>> {
            Box::pin($handler(inertia, auth, request))
        }) as Handler
    };
}
use with_auth;

/// The routes of the saved filters of the lists.
pub fn saved_filter_routes(router: &mut Router) {
    crate::route!(router, post, "noerd.saved-filters.store", "/noerd/saved-filters", store_saved_filter);
    crate::route!(router, delete, "noerd.saved-filters.destroy", "/noerd/saved-filters/{modelId}", destroy_saved_filter);
}

/// The request on one of a resource's routes.
struct Visit {
    ctx: Ctx,
    screen: Screen,
    resource: &'static str,
    base: String,
    request: Request,
    inertia: Inertia,
}

impl Visit {
    /// The screen of the route, after PHP's `ScreenAccessMiddleware`: `Err` carries the answer that refuses it.
    async fn of(inertia: Inertia, request: Request) -> Result<Self, Response> {
        let (ctx, screen, request) = enter(request).await?;
        let resource = resources::get(screen.resource.as_deref().unwrap_or_default()).map(|resource| resource.key()).ok_or_else(|| errors_page(&ctx, 404))?;
        let base = screen.base.clone().unwrap_or_default();
        Ok(Self { ctx, screen, resource, base, request, inertia })
    }
}

/// The screen of a `Route::noerd()` route, after PHP's `ScreenAccessMiddleware`: `Err` carries the answer that
/// refuses it.
pub(crate) async fn enter(request: Request) -> Result<(Ctx, Screen, Request), Response> {
    // PHP's `where('modelId', '[0-9]+')`: another value matches no route at all.
    if let Some(model_id) = request.route("modelId")
        && (model_id.is_empty() || !model_id.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(crate::errors::not_found(request).await);
    }
    let ctx = Ctx::from(&request).await.map_err(|error| error.into_response())?;
    let screen = ctx.route.as_deref().and_then(routes::find).and_then(|route| route.screen);
    let Some(screen) = screen else {
        return Err(errors_page(&ctx, 404));
    };
    if ctx.user.is_none() {
        return Err(Redirect::to(&crate::routes::url_with("noerd.login", &[]).unwrap_or_default()).into_response());
    }
    let Some(tenant_id) = ctx.tenant_id() else {
        return Err(Redirect::to(&crate::routes::url_with("noerd.no-tenant", &[]).unwrap_or_default()).into_response());
    };

    let rules = screen_access::rules_of(&screen);
    let verdict = screen_access::verdict_of_all(&ctx, &rules, Some(tenant_id)).await.map_err(|error| error.into_response())?;
    let apps: Vec<String> = rules.iter().flatten().flat_map(|rule| rule.apps.clone()).collect();
    match verdict {
        Verdict::Allowed => {}
        Verdict::AppNotAssigned | Verdict::AppAccessDenied => return Err(app_refusal(&ctx, verdict, apps.first())),
        Verdict::Missing => {
            let has_yaml = screen_access::component_of(&screen).is_some_and(|component| {
                screen_access::path_of(screen.kind.as_str(), Some(component)).is_some()
            });
            return Err(errors_page(&ctx, if has_yaml { 403 } else { 404 }));
        }
        _ => return Err(errors_page(&ctx, 403)),
    }

    if !apps.is_empty() {
        select_app_for(&ctx, tenant_id, &apps).await.map_err(|error| error.into_response())?;
    } else if (screen_access::owner_app_of(&screen).as_deref() == Some("setup") || administers(&rules))
        && !stays_on(&ctx, tenant_id).await.map_err(|error| error.into_response())?
    {
        ctx.select_app(Some(crate::tenancy::SETUP_APP));
    }

    Ok((ctx, screen, request))
}

impl Visit {
    fn model_id(&self) -> Option<String> {
        self.request.route("modelId").map(str::to_owned)
    }

    fn query(&self) -> &Map<String, Value> {
        &self.ctx.query
    }

    /// The Inertia page of the screen (PHP `PageNames`).
    fn page(&self) -> String {
        let component = if self.screen.kind == ScreenKind::List { self.screen.list_yaml.as_deref() } else { self.screen.detail_yaml.as_deref() };
        component.and_then(naming::page_of_component).unwrap_or_default()
    }

    async fn call(&self, layout: Option<Value>) -> laravel::Result<Call> {
        let mut context = ResourceContext::screen(&self.ctx);
        if let Some(layout) = layout {
            context = context.with_layout(layout);
        }
        Call::of(self.resource, context).await
    }

    /// Where a created record leads when its list names a page of its own for it (PHP `ResourceForm::pageOf()`).
    async fn page_of(&self, form: &Call, id: &Value) -> Result<Option<String>, ResourceError> {
        if form.resource.list_yaml().is_none() {
            return Ok(None);
        }
        let config = list::config(&self.call(None).await?, layout::DEFAULT_VIEW, &Map::new()).await?;
        let Some(target) = config.get("openRecord").filter(|target| target.is_object()) else {
            return Ok(None);
        };
        let mut row = gateway::read(form, &gateway::id_identifier(&routes::scalar(id))).await?;
        row.insert("id".into(), id.clone());
        Ok(list::target_link(target, &row).and_then(|link| link.get("url").and_then(Value::as_str).map(str::to_owned)))
    }

    /// The form of the record as the resource shapes it for the request (PHP `WorksOnResource::detailYaml()`).
    async fn form_call(&self) -> Result<Call, ResourceError> {
        let call = self.call(None).await?;
        let model_id = self.model_id().or_else(|| self.input().get("modelId").filter(|value| !value.is_null()).map(routes::scalar));
        let layout = call.resource.detail_layout(&call, call.detail_config(), self.query(), model_id.as_deref()).await?;
        Ok(self.call(Some(layout)).await?)
    }

    /// The YAML scopes the query string fills (PHP `WorksOnResource::scope()`).
    fn scope(&self, config: &Value) -> Map<String, Value> {
        let mut scope = Map::new();
        for name in layout::scopes(config) {
            match self.query().get(&name) {
                Some(Value::Array(items)) if !items.is_empty() && items.iter().all(|item| !item.is_array() && !item.is_object() && !item.is_null()) => {
                    scope.insert(name, Value::Array(items.clone()));
                }
                Some(value @ (Value::String(_) | Value::Number(_) | Value::Bool(_))) => {
                    let text = routes::scalar(value);
                    if text.is_empty() {
                        continue;
                    }
                    let typed = if text.bytes().all(|byte| byte.is_ascii_digit()) { text.parse::<i64>().map(Value::from).unwrap_or(Value::String(text)) } else { Value::String(text) };
                    scope.insert(name, typed);
                }
                _ => {}
            }
        }
        scope
    }

    fn input(&self) -> Map<String, Value> {
        match self.request.json::<Value>() {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    }

    /// PHP `bootRefusals`: data for a frame or JSON, a flashed error and back for a full page.
    fn refused(&self, message: String, conflict: bool, data: bool) -> Response {
        if data {
            let status = if conflict { StatusCode::CONFLICT } else { StatusCode::UNPROCESSABLE_ENTITY };
            return (status, Json(json!({ "message": message, "conflict": conflict }))).into_response();
        }
        self.flash("error", message);
        Redirect::back().into_response()
    }

    fn render(&self, props: Props) -> Response {
        let mut all = Props::new();
        all.insert("screen", inertia::always(self.screen.kind.as_str()));
        for (key, value) in props {
            all.insert(key, value);
        }
        inertia::render(&self.page(), all).into_response()
    }

    fn flash(&self, key: &str, message: impl Into<String>) {
        self.inertia.flash(key, message.into());
    }

    /// A refused request as the screen answers it: errors beside the fields, a flashed reason or the error page.
    fn refusal(&self, error: ResourceError) -> Response {
        let data = crate::frame::active(&self.request) || self.ctx.expects_data || self.request.wants_json();
        match error {
            ResourceError::Validation(errors) => crate::frame::invalid(&self.ctx, &self.inertia, data, errors),
            ResourceError::Refused(message) | ResourceError::Unknown(message) => self.refused(message, false, data),
            ResourceError::Conflict(message) => self.refused(message, true, data),
            ResourceError::NotFound => status_answer(&self.ctx, 404, "Not Found", data),
            ResourceError::Forbidden(message) => status_answer(&self.ctx, 403, &message, data),
            ResourceError::Other(error) => error.into_response(),
        }
    }
}

pub(crate) fn status_answer(ctx: &Ctx, status: u16, message: &str, data: bool) -> Response {
    if data {
        let code = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        return (code, Json(json!({ "message": message }))).into_response();
    }
    errors_page(ctx, status)
}

/// The error page inside the shell (PHP `bootErrorPages`).
pub(crate) fn errors_page(ctx: &Ctx, status: u16) -> Response {
    let code = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    if ctx.answers_with_data() {
        let reason = code.canonical_reason().unwrap_or_default();
        return (code, Json(json!({ "message": reason }))).into_response();
    }
    crate::errors::page(code)
}

/// PHP `NoerdException` of an app the tenant lacks or the person may not use.
fn app_refusal(ctx: &Ctx, verdict: Verdict, app: Option<&String>) -> Response {
    let kind = if verdict == Verdict::AppNotAssigned { "app_not_assigned" } else { "app_access_denied" };
    if ctx.answers_with_data() {
        return (StatusCode::FORBIDDEN, Json(json!({ "message": "This action is unauthorized." }))).into_response();
    }
    (StatusCode::FORBIDDEN, inertia::render("noerd/Error", json!({ "status": 403, "type": kind, "appName": app }))).into_response()
}

fn administers(rules: &[Option<crate::app_configs::access::ScreenAccess>]) -> bool {
    let rules: Vec<_> = rules.iter().flatten().collect();
    !rules.is_empty() && rules.iter().all(|rule| rule.admin && rule.apps.is_empty())
}

/// PHP `SelectedApp::usable()`.
async fn usable(ctx: &Ctx, tenant_id: i64, app: &str) -> laravel::Result<bool> {
    let wanted = app.to_lowercase();
    let assigned = crate::models::apps_of(tenant_id).await?.into_iter().any(|row| row.app.name.to_lowercase() == wanted);
    Ok(assigned && crate::shell::can_access_app(ctx, app).await?)
}

/// PHP `SelectedApp::staysOn()`.
pub(crate) async fn stays_on(ctx: &Ctx, tenant_id: i64) -> laravel::Result<bool> {
    let Some(selected) = ctx.selected_app() else {
        return Ok(false);
    };
    if !usable(ctx, tenant_id, &selected).await? {
        return Ok(false);
    }
    let safe = matches!(ctx.method.as_str(), "GET" | "HEAD");
    Ok(ctx.frame.is_some() || !safe || ctx.route.as_deref().is_some_and(|name| links(ctx, name)))
}

/// PHP `SelectedApp::links()`: the selected app's navigation links the page or the list of its record.
fn links(ctx: &Ctx, name: &str) -> bool {
    let index = format!("{}.index", name.rsplit_once('.').map_or(name, |(base, _)| base));
    navigation_links_route(ctx, name) || navigation_links_route(ctx, &index)
}

/// PHP `StaticConfigHelper::navigationLinksRoute()`.
fn navigation_links_route(ctx: &Ctx, name: &str) -> bool {
    let Some(app) = ctx.selected_app().map(|app| app.to_lowercase()) else {
        return false;
    };
    let path = routes::find(name).filter(|route| !route.uri.contains('{')).map(|route| format!("/{}", route.uri.trim_start_matches('/')));
    for block in crate::app_configs::loader::navigation_blocks(&app).unwrap_or_default() {
        if block.get("route").and_then(Value::as_str) == Some(name) {
            return true;
        }
        for entry in block.get("entries").and_then(Value::as_array).into_iter().flatten() {
            if entry.get("route").and_then(Value::as_str) == Some(name) {
                return true;
            }
            if let (Some(path), Some(url)) = (&path, entry.get("url").and_then(Value::as_str))
                && url.split(['?', '#']).next() == Some(path.as_str())
            {
                return true;
            }
        }
    }
    false
}

/// PHP `SelectedApp::selectFor()`.
async fn select_app_for(ctx: &Ctx, tenant_id: i64, apps: &[String]) -> laravel::Result<()> {
    let mut names: Vec<String> = Vec::new();
    for app in apps {
        let name = app.trim().to_lowercase();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let rows: Vec<_> = crate::models::apps_of(tenant_id).await?.into_iter().filter(|row| names.contains(&row.app.name.to_lowercase())).collect();
    let mut assigned: Vec<String> = Vec::new();
    for name in &names {
        if rows.iter().any(|row| &row.app.name.to_lowercase() == name) && crate::shell::can_access_app(ctx, name).await? {
            assigned.push(name.clone());
        }
    }
    if assigned.is_empty() {
        return Ok(());
    }
    let selected = ctx.selected_app().map(|app| app.to_lowercase());
    if selected.as_ref().is_some_and(|selected| assigned.contains(selected)) || stays_on(ctx, tenant_id).await? {
        return Ok(());
    }
    let hidden: Vec<String> = rows.iter().filter(|row| row.is_hidden).map(|row| row.app.name.to_lowercase()).collect();
    let visible: Vec<&String> = assigned.iter().filter(|name| !hidden.contains(name)).collect();
    if visible.is_empty()
        && let Some(selected) = &selected
        && usable(ctx, tenant_id, selected).await?
    {
        return Ok(());
    }
    let chosen = visible.first().copied().unwrap_or(&assigned[0]);
    ctx.select_app(Some(&chosen.to_uppercase()));
    Ok(())
}

/// What a resource answers on the screen: its page, or the refusal of the request.
type Answer = Result<Response, ResourceError>;

async fn run<F>(inertia: Inertia, request: Request, work: F) -> laravel::Result<Response>
where
    F: AsyncFnOnce(&Visit) -> Answer,
{
    let visit = match Visit::of(inertia, request).await {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if !screen_access::opens_on_screen(&visit.screen) {
        return Ok(errors_page(&visit.ctx, 404));
    }
    Ok(match work(&visit).await {
        Ok(response) => response,
        Err(error) => visit.refusal(error),
    })
}

impl Visit {
    fn list_config(&self, call: &Call) -> Value {
        call.list_config(None).ok().flatten().unwrap_or_else(|| json!({}))
    }

    /// The values of the writable fields the form sent (PHP `ResourceForm::input()`).
    fn form_input(&self, call: &Call) -> Map<String, Value> {
        let layout = call.context.layout.clone().unwrap_or_else(|| call.detail_config());
        let fields = layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
        let sent = match self.input().get("record") {
            Some(Value::Object(record)) => Value::Object(record.clone()),
            _ => json!({}),
        };
        let mut data = Map::new();
        for name in detail::writable_fields(&fields) {
            if let Some(value) = crate::link::data_get(&sent, &name) {
                crate::link::data_set(&mut data, &name, value.clone());
            }
        }
        data
    }

    fn detail_scope(&self, call: &Call) -> Map<String, Value> {
        self.scope(&call.context.layout.clone().unwrap_or_else(|| call.detail_config()))
    }

    /// A redirect, or for a frame the JSON naming where to go next (PHP `Frame::answer`).
    fn go(&self, target: &str, message: Option<String>) -> Response {
        let mut flash = Map::new();
        if let Some(message) = message {
            flash.insert("message".into(), Value::String(message));
        }
        crate::frame::answer(&self.inertia, &self.request, target, flash)
    }

    fn back(&self, message: Option<String>) -> Response {
        let target = self.ctx.referer.clone().unwrap_or_else(|| "/".to_owned());
        self.go(&target, message)
    }

    fn url(&self, suffix: &str, arguments: Map<String, Value>) -> Option<String> {
        crate::link::url(&format!("{}{suffix}", self.base), &arguments)
    }
}

fn with(scope: &Map<String, Value>, pairs: &[(&str, Value)]) -> Map<String, Value> {
    let mut arguments: Map<String, Value> = pairs.iter().map(|(key, value)| ((*key).to_owned(), value.clone())).collect();
    arguments.extend(scope.clone());
    arguments
}

async fn index(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let call = visit.call(None).await?;
        let config = visit.list_config(&call);
        let scope = visit.scope(&config);
        let options = list::ListOptions {
            embedded: visit.ctx.frame == Some("embed"),
            exportable: config.get("exportable").and_then(Value::as_bool).unwrap_or(false),
            route: Some(visit.base.clone()),
            scope: scope.clone(),
            values: scope,
        };
        let presented = list::present(&visit.ctx, call.resource.clone(), visit.query(), &options).await?;
        let mut props = Props::new();
        props.insert("list", presented);
        for (key, value) in call.resource.list_props(&call, visit.query()).await? {
            props.insert(key, value);
        }
        Ok(visit.render(props))
    })
    .await
}

async fn form_page(visit: &Visit, model_id: Option<String>, read_only: bool) -> Answer {
    let call = visit.form_call().await?;
    let scope = visit.detail_scope(&call);
    let presented = detail::of_form(&visit.ctx, &call, &visit.base, model_id.as_deref(), read_only, &scope, visit.query()).await?;
    let record = match &model_id {
        Some(id) => Some(gateway::get(&call, &gateway::id_identifier(id)).await?),
        None => None,
    };
    let mut props = Props::new();
    props.insert("detail", presented);
    for (key, value) in call.resource.detail_props(&call, record.as_ref(), visit.query(), read_only).await? {
        props.insert(key, value);
    }
    Ok(visit.render(props))
}

async fn create(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| form_page(visit, None, false).await).await
}

async fn show(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| form_page(visit, visit.model_id(), true).await).await
}

async fn edit(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| form_page(visit, visit.model_id(), false).await).await
}

async fn store(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let call = visit.form_call().await?;
        let scope = visit.detail_scope(&call);
        let mut data = visit.form_input(&call);
        data.extend(scope.clone());
        let record = gateway::create(&call, &data).await?;
        let id = record.get("id").cloned().unwrap_or(Value::Null);
        let message = Some(call.take_answer().unwrap_or_else(|| visit.ctx.t("Saved")));
        if let Some(page) = visit.page_of(&call, &id).await? {
            return Ok(visit.go(&page, message));
        }
        let page = if routes::has(&format!("{}.edit", visit.base)) { ".edit" } else { ".show" };
        let target = visit.url(page, with(&scope, &[("modelId", id)])).unwrap_or_else(|| "/".to_owned());
        Ok(visit.go(&target, message))
    })
    .await
}

async fn update(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let call = visit.form_call().await?;
        let scope = visit.detail_scope(&call);
        let model_id = visit.model_id().unwrap_or_default();
        let mut data = visit.form_input(&call);
        if let Some(version) = visit.input().get("version").filter(|version| !version.is_null() && version.as_str() != Some("")) {
            data.insert(gateway::VERSION.into(), Value::String(routes::scalar(version)));
        }
        gateway::update(&call, &gateway::id_identifier(&model_id), &data).await?;
        let target = visit.url(".edit", with(&scope, &[("modelId", json!(model_id))])).unwrap_or_else(|| "/".to_owned());
        Ok(visit.go(&target, Some(call.take_answer().unwrap_or_else(|| visit.ctx.t("Saved")))))
    })
    .await
}

async fn destroy(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let call = visit.form_call().await?;
        let scope = visit.detail_scope(&call);
        let model_id = visit.model_id().unwrap_or_default();
        gateway::delete(&call, &gateway::id_identifier(&model_id)).await?;
        let message = Some(call.take_answer().unwrap_or_else(|| visit.ctx.t("Deleted")));
        Ok(match visit.url(".index", scope) {
            Some(target) => visit.go(&target, message),
            None => visit.back(message),
        })
    })
    .await
}

async fn changed(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let input = visit.input();
        let field = input.get("field").map(routes::scalar).unwrap_or_default();
        let call = visit.form_call().await?;
        if !call.resource.reactions().contains(&field.as_str()) {
            return Err(ResourceError::NotFound);
        }
        let model_id = input.get("modelId").filter(|value| !value.is_null() && value.as_str() != Some("")).map(routes::scalar);
        let record = match &model_id {
            Some(id) => Some(gateway::get(&call, &gateway::id_identifier(id)).await?),
            None => None,
        };
        let operation = if model_id.is_none() { crate::resources::definition::Operation::Create } else { crate::resources::definition::Operation::Update };
        if !call.offers(operation).await? {
            return Err(ResourceError::Forbidden(visit.ctx.t("This action is unauthorized.")));
        }
        let mut values = visit.form_input(&call);
        values.extend(visit.detail_scope(&call));
        let filled = gateway::preview(&call, values, &field, record.as_ref()).await?;
        let layout = call.context.layout.clone().unwrap_or_else(|| call.detail_config());
        let fields = layout.get("fields").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let relations = crate::relation_fields::named(&visit.ctx, fields, &filled).await?;
        let mut answer = json!({ "values": filled });
        if !relations.is_empty() {
            answer["relations"] = Value::Object(relations);
        }
        Ok(Json(answer).into_response())
    })
    .await
}

/// Run a step of the resource on one record (PHP `ResourceForm::act()`); a dialog has its own route.
async fn act(inertia: Inertia, auth: Auth<crate::models::NoerdUser>, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let name = visit.request.route("action").unwrap_or_default().to_owned();
        let call = visit.form_call().await?;
        let Some(action) = call.actions().into_iter().find(|action| action.name == name && !action.opens_dialog()) else {
            // PHP's `abort(404)`: no model was looked for, so the answer names none.
            let data = crate::frame::active(&visit.request) || visit.ctx.expects_data || visit.request.wants_json();
            return Ok(status_answer(&visit.ctx, 404, "", data));
        };
        let answer = crate::dialogs::act(&call, &action, visit.model_id().as_deref(), &Map::new(), &auth, &visit.request).await?;
        let answers = [answer];
        let message = crate::dialogs::answer_text(&visit.ctx, &answers);
        Ok(match crate::dialogs::follow_url(&visit.ctx, &answers) {
            Some(url) => visit.go(&url, message),
            None => visit.back(message),
        })
    })
    .await
}

async fn bulk(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let action = visit.request.route("action").unwrap_or_default().to_owned();
        let mut ids: Vec<String> = Vec::new();
        for id in visit.input().get("ids").and_then(Value::as_array).into_iter().flatten().filter(|id| id.is_string() || id.is_number()) {
            let id = routes::scalar(id);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.len() > BULK_LIMIT || ids.is_empty() {
            return Ok(status_answer(&visit.ctx, 422, "", true));
        }
        let call = visit.call(None).await?;
        let mut offered = false;
        for view in call.view_keys() {
            let config = list::config(&call, &view, visit.query()).await?;
            if action == DELETE_SELECTED && layout::offers_bulk_delete(&config) {
                offered = true;
            }
        }
        if !offered {
            return Err(ResourceError::Forbidden(String::new()));
        }
        let form = visit.form_call().await?;
        let mut reasons: Vec<String> = Vec::new();
        let mut succeeded = 0;
        for id in &ids {
            match gateway::delete(&form, &gateway::id_identifier(id)).await {
                Ok(_) => succeeded += 1,
                Err(ResourceError::Refused(message) | ResourceError::Conflict(message)) => push_unique(&mut reasons, message),
                Err(ResourceError::Validation(errors)) => push_unique(&mut reasons, errors.values().flatten().cloned().collect::<Vec<_>>().join(" ")),
                Err(ResourceError::NotFound | ResourceError::Forbidden(_)) => push_unique(&mut reasons, visit.ctx.t("This action is unauthorized.")),
                Err(error) => return Err(error),
            }
        }
        if !reasons.is_empty() {
            return Err(ResourceError::Refused(format!("{succeeded}/{} — {}", ids.len(), reasons.join(" ")).trim().to_owned()));
        }
        Ok(visit.back(Some(visit.ctx.t("Deleted"))))
    })
    .await
}

fn push_unique(reasons: &mut Vec<String>, reason: String) {
    if !reasons.contains(&reason) {
        reasons.push(reason);
    }
}

async fn export(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let call = visit.call(None).await?;
        if visit.list_config(&call).get("exportable").and_then(Value::as_bool) != Some(true) {
            return Err(ResourceError::NotFound);
        }
        Err(ResourceError::NotFound)
    })
    .await
}

/// At most so many records a list sorts by hand (PHP `ResourceListing::REORDER_LIMIT`).
const REORDER_LIMIT: usize = 1000;

/// Put the rows of a page into the order sent: an update of the `reorder:` field for every record that moved (PHP
/// `ResourceListing::reorder()`).
async fn reorder(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |visit: &Visit| {
        let call = visit.call(None).await?;
        let config = visit.list_config(&call);
        let Some(field) = config.get("reorder").and_then(Value::as_str).map(str::to_owned) else {
            return Err(ResourceError::NotFound);
        };
        let mut ids: Vec<String> = Vec::new();
        for id in visit.input().get("ids").and_then(Value::as_array).into_iter().flatten().filter(|id| id.is_string() || id.is_number() || id.is_boolean()) {
            let id = routes::scalar(id);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() || ids.len() > list::MAX_PER_PAGE as usize {
            return Ok(status_answer(&visit.ctx, 422, "", true));
        }
        gateway::authorize(&call, resources::Operation::List).await?;
        let query = gateway::query(&call, None, &visit.scope(&config), None)?
            .order_by(laravel::db::col(call.model.qualify(&field)).asc())
            .order_by(laravel::db::col(call.model.qualify("id")).asc())
            .limit((REORDER_LIMIT + 1) as u64);
        let stored: Vec<(String, Value)> = crate::table::rows(&query)
            .await?
            .into_iter()
            .map(|row| (row.get("id").map(routes::scalar).unwrap_or_default(), row.get(&field).cloned().unwrap_or(Value::Null)))
            .collect();
        if stored.len() > REORDER_LIMIT || ids.iter().any(|id| !stored.iter().any(|(known, _)| known == id)) {
            return Ok(status_answer(&visit.ctx, 422, "", true));
        }
        let mut moved = ids.iter();
        let order: Vec<&str> = stored.iter().map(|(id, _)| if ids.contains(id) { moved.next().map_or(id.as_str(), String::as_str) } else { id.as_str() }).collect();
        let mut numbers: Vec<Value> = stored.iter().map(|(_, number)| number.clone()).collect();
        let texts: Vec<String> = numbers.iter().map(routes::scalar).collect();
        if numbers.iter().any(Value::is_null) || texts.iter().enumerate().any(|(index, text)| texts[..index].contains(text)) {
            numbers = (1..=order.len() as i64).map(Value::from).collect();
        }
        let form = visit.form_call().await?;
        gateway::in_transaction(async || {
            for (position, id) in order.iter().enumerate() {
                let current = stored.iter().find(|(known, _)| known == id).map(|(_, number)| routes::scalar(number)).unwrap_or_default();
                if current != routes::scalar(&numbers[position]) {
                    let number = crate::format::numeric(&numbers[position]).map_or(0, |number| number as i64);
                    gateway::update(&form, &gateway::id_identifier(id), &Map::from_iter([(field.clone(), json!(number))])).await?;
                }
            }
            Ok(())
        })
        .await?;
        Ok(visit.back(None))
    })
    .await
}

/// A route PHP registers whose step this port does not offer yet: actions, dialogs, lookups and reordering.
async fn not_offered(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    run(inertia, request, async |_visit: &Visit| Err(ResourceError::NotFound)).await
}

async fn store_saved_filter(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let input = match request.json::<Value>() {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let text = |key: &str| input.get(key).and_then(Value::as_str).map(str::to_owned).filter(|text| !text.is_empty());
    let mut errors = ValidationErrors::new();
    let list = text("list");
    let name = text("name");
    let query = input.get("query").and_then(Value::as_object).cloned();
    match &list {
        None => errors.add("list", ctx.t_with("validation.required", &[("attribute", "list".into())])),
        Some(list) if list.chars().count() > 255 => errors.add("list", ctx.t_with("validation.max.string", &[("attribute", "list".into()), ("max", "255".into())])),
        _ => &mut errors,
    };
    match &name {
        None => errors.add("name", ctx.t_with("validation.required", &[("attribute", "name".into())])),
        Some(name) if name.chars().count() > 100 => errors.add("name", ctx.t_with("validation.max.string", &[("attribute", "name".into()), ("max", "100".into())])),
        _ => &mut errors,
    };
    if query.is_none() {
        errors.add("query", ctx.t_with("validation.required", &[("attribute", "query".into())]));
    }
    if !errors.is_empty() {
        return Ok(inertia.back_with_errors(errors).into_response());
    }
    let list = list.unwrap_or_default();
    if !resources::has(&list) {
        return Ok(errors_page(&ctx, 404));
    }
    crate::presenters::saved_filters::save(&ctx, &list, name.unwrap_or_default().trim(), &query.unwrap_or_default()).await?;
    let target = ctx.referer.clone().unwrap_or_else(|| "/".to_owned());
    Ok(crate::frame::answer(&inertia, &request, &target, Map::from_iter([("message".to_owned(), json!(ctx.t("Saved")))])))
}

async fn destroy_saved_filter(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let Some(id) = request.route("modelId").and_then(|id| id.parse::<i64>().ok()) else {
        return Ok(errors_page(&ctx, 404));
    };
    crate::presenters::saved_filters::delete(&ctx, id).await?;
    let target = ctx.referer.clone().unwrap_or_else(|| "/".to_owned());
    Ok(crate::frame::answer(&inertia, &request, &target, Map::from_iter([("message".to_owned(), json!(ctx.t("Deleted")))])))
}
