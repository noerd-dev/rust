//! The screen runtime: the server half of `runtime/screen.ts`.
//!
//! Every noerd page renders the Inertia component `noerd/Screen` with one
//! prop, `screen`: the payload of a [`Screen`] (its state, its presented props
//! and the outcome of the last action). An action is
//! `POST {screen url}/_action/{method}` with the browser's state; the server
//! mounts the screen again, applies the posted state, runs the method and
//! answers with a 303 back to the screen. The outcome (state, errors, events)
//! travels to that GET as session flash.

mod query;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, RwLock};

use laravel::auth::Auth;
use laravel::http::{IntoResponse, Redirect, Request, Response};
use laravel::inertia::{self, props};
use laravel::session::Session;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::models::NoerdUser;

pub use query::{build as build_query, parse as parse_query};

pub type State = Map<String, Value>;
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The URL prefix of screen frames: `/noerd/screen/{name}`.
pub const FRAME_PATH: &str = "/noerd/screen";

/// A screen: a stateful view the noerd client renders by its name.
///
/// The state lives in the browser and comes back with every action; the
/// screen itself holds no data between requests.
pub trait Screen: Send + Sync + 'static {
    /// `app` (the shell), `auth` and `guest` (the centred card) or `none`.
    fn layout(&self) -> &'static str {
        "app"
    }

    /// The state roots the browser may post back.
    fn writable(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// State roots that never leave the server filled (passwords).
    fn sensitive(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// State roots mirrored in the query string: `{prop: {as, keep, except}}`.
    fn url_bindings(&self) -> Map<String, Value> {
        Map::new()
    }

    /// The URL bindings of this instance (an embedded detail drops its record's).
    fn url_bindings_of(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        self.url_bindings()
    }

    /// The bus events the screen answers (`refreshList-…`).
    fn listeners(&self, _cx: &Cx) -> Vec<String> {
        Vec::new()
    }

    fn title(&self, _cx: &Cx) -> Option<String> {
        None
    }

    /// Fill the initial state from the mount arguments (`cx.params`).
    fn mount(&self, cx: &mut Cx) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The props of the view, computed from the state.
    fn present(&self, cx: &mut Cx) -> impl Future<Output = laravel::Result<Value>> + Send;

    /// Run the action $method.
    fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> impl Future<Output = laravel::Result<()>> + Send {
        let _ = (cx, params);
        let method = method.to_owned();

        async move { Err(crate::error(404, format!("Unknown screen action [{method}]."))) }
    }

    /// The browser changed the state root $root.
    fn updated(&self, cx: &mut Cx, root: &str) -> impl Future<Output = laravel::Result<()>> + Send {
        let _ = (cx, root);

        async { Ok(()) }
    }
}

/// [`Screen`] behind a pointer: the registry keeps every screen as one.
trait AnyScreen: Send + Sync {
    fn layout(&self) -> &'static str;
    fn writable(&self) -> Vec<&'static str>;
    fn sensitive(&self) -> Vec<&'static str>;
    fn url_bindings_of(&self, cx: &Cx) -> Map<String, Value>;
    fn listeners(&self, cx: &Cx) -> Vec<String>;
    fn title(&self, cx: &Cx) -> Option<String>;
    fn mount<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>>;
    fn present<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<Value>>;
    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: Vec<Value>) -> BoxFuture<'a, laravel::Result<()>>;
    fn updated<'a>(&'a self, cx: &'a mut Cx, root: &'a str) -> BoxFuture<'a, laravel::Result<()>>;
}

impl<S: Screen> AnyScreen for S {
    fn layout(&self) -> &'static str {
        Screen::layout(self)
    }

    fn writable(&self) -> Vec<&'static str> {
        Screen::writable(self)
    }

    fn sensitive(&self) -> Vec<&'static str> {
        Screen::sensitive(self)
    }

    fn url_bindings_of(&self, cx: &Cx) -> Map<String, Value> {
        Screen::url_bindings_of(self, cx)
    }

    fn listeners(&self, cx: &Cx) -> Vec<String> {
        Screen::listeners(self, cx)
    }

    fn title(&self, cx: &Cx) -> Option<String> {
        Screen::title(self, cx)
    }

    fn mount<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(Screen::mount(self, cx))
    }

    fn present<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(Screen::present(self, cx))
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: Vec<Value>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(Screen::call(self, cx, method, params))
    }

    fn updated<'a>(&'a self, cx: &'a mut Cx, root: &'a str) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(Screen::updated(self, cx, root))
    }
}

/// A route that renders a screen as a page, known by its name (`customer.detail`).
#[derive(Clone, Debug)]
pub struct ScreenRoute {
    pub name: &'static str,
    pub uri: &'static str,
    pub screen: &'static str,
    pub app: Option<&'static str>,
}

#[derive(Default)]
struct Registry {
    screens: HashMap<String, Arc<dyn AnyScreen>>,
    routes: Vec<ScreenRoute>,
}

static REGISTRY: LazyLock<RwLock<Registry>> = LazyLock::new(Default::default);

/// Register $screen under its client name (`customer::customers-list`).
pub fn register(name: &str, screen: impl Screen) {
    REGISTRY
        .write()
        .expect("screen registry")
        .screens
        .insert(name.to_owned(), Arc::new(screen));
}

fn screen(name: &str) -> laravel::Result<Arc<dyn AnyScreen>> {
    REGISTRY
        .read()
        .expect("screen registry")
        .screens
        .get(name)
        .cloned()
        .ok_or_else(|| crate::error(404, format!("Unknown screen [{name}].")))
}

pub fn exists(name: &str) -> bool {
    REGISTRY.read().expect("screen registry").screens.contains_key(name)
}

/// The page route named $name.
pub fn route(name: &str) -> Option<ScreenRoute> {
    REGISTRY
        .read()
        .expect("screen registry")
        .routes
        .iter()
        .find(|route| route.name == name)
        .cloned()
}

/// The URL of the page route $name, its `{parameters}` taken from $params.
pub fn route_url(name: &str, params: &Map<String, Value>) -> Option<String> {
    let route = route(name)?;

    Some(fill_uri(route.uri, params))
}

/// The URL of the first page route that shows the screen $screen.
pub fn route_for_screen(screen: &str) -> Option<String> {
    let route = REGISTRY
        .read()
        .expect("screen registry")
        .routes
        .iter()
        .find(|route| route.screen == screen)
        .cloned()?;

    Some(fill_uri(route.uri, &Map::new()))
}

fn fill_uri(uri: &str, params: &Map<String, Value>) -> String {
    let mut url = String::new();

    for segment in uri.split('/').filter(|segment| !segment.is_empty()) {
        url.push('/');
        match segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
            Some(param) => {
                let param = param.trim_end_matches('?');
                url.push_str(&params.get(param).map(scalar_string).unwrap_or_default());
            }
            None => url.push_str(segment),
        }
    }

    if url.is_empty() { "/".to_owned() } else { url }
}

fn uri_params(uri: &str) -> Vec<&str> {
    uri.split('/')
        .filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
        .map(|param| param.trim_end_matches('?'))
        .collect()
}

/// A value as the text of a URL segment or a query parameter.
pub fn scalar_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "1" } else { "0" }.to_owned(),
        other => other.to_string(),
    }
}

/// The routes a package adds for its screens.
pub struct Screens<'r> {
    router: &'r mut laravel::routing::Router,
    app: Option<&'static str>,
}

impl<'r> Screens<'r> {
    pub fn new(router: &'r mut laravel::routing::Router) -> Self {
        Self { router, app: None }
    }

    /// The app (`CUSTOMER`) the following pages belong to: visiting one selects it.
    pub fn app(mut self, app: &'static str) -> Self {
        self.app = Some(app);
        self
    }

    /// Render $screen at $uri, with its action route, under the name $name.
    pub fn page(&mut self, name: &'static str, uri: &'static str, screen: &'static str) -> &mut Self {
        let route = ScreenRoute { name, uri, screen, app: self.app };

        REGISTRY.write().expect("screen registry").routes.push(route.clone());

        let shown = route.clone();
        self.router
            .get(uri, async move |auth: Auth<NoerdUser>, request: Request| render_page(&shown, auth, request).await);

        let action = format!("{}/_action/{{method}}", uri.trim_end_matches('/'));
        self.router
            .post(&action, async move |auth: Auth<NoerdUser>, request: Request| {
                run_page_action(&route, auth, request).await
            });

        self
    }
}

/// The client half of a screen's identity: a stable short hash.
pub fn short_hash(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());

    hex::encode(digest)[..20].to_owned()
}

/// The instance of $name rendered at $path: actions flash their outcome under it.
fn instance_id(name: &str, path: &str) -> String {
    short_hash(&format!("{name}|{path}"))
}

fn flash_key(name: &str, id: &str) -> String {
    format!("noerd.screens.{}.instances.{id}", name.replace(['.', ':'], "_"))
}

/// What a screen sees while it mounts, presents and acts.
pub struct Cx {
    pub name: String,
    pub id: String,
    /// The URL of the screen without its query (`/customers`, `/noerd/screen/x`).
    pub path: String,
    /// The query the screen was rendered with (page) or mounted from (frame).
    pub query: Map<String, Value>,
    pub frame: bool,
    /// The mount arguments: route parameters and the query.
    pub params: Map<String, Value>,
    pub state: State,
    pub errors: Map<String, Value>,
    pub events: Vec<Value>,
    pub redirect: Option<String>,
    pub session: Session,
    pub auth: Option<Auth<NoerdUser>>,
    pub user: Option<NoerdUser>,
    pub tenant_id: Option<i64>,
    /// The origin of the request (`http://localhost:8000`), for absolute links.
    pub origin: String,
    /// The path of the page the request belongs to (the browser's URL).
    pub page_path: String,
    pub parent: Option<(String, String)>,
    pub(crate) mount: Option<String>,
    /// While an `updated` hook runs: the root's value before the browser's change.
    pub before: Option<Value>,
}

impl Cx {
    pub fn get(&self, key: &str) -> &Value {
        self.state.get(key).unwrap_or(&Value::Null)
    }

    pub fn string(&self, key: &str) -> String {
        match self.get(key) {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        }
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        as_int(self.get(key))
    }

    pub fn bool(&self, key: &str) -> bool {
        as_bool(self.get(key))
    }

    pub fn set(&mut self, key: &str, value: impl Serialize) {
        self.state
            .insert(key.to_owned(), serde_json::to_value(value).unwrap_or(Value::Null));
    }

    pub fn param(&self, key: &str) -> Option<&Value> {
        self.params.get(key).filter(|value| !value.is_null())
    }

    pub fn param_int(&self, key: &str) -> Option<i64> {
        self.param(key).and_then(as_int)
    }

    pub fn param_string(&self, key: &str) -> Option<String> {
        self.param(key).map(scalar_string)
    }

    /// Send the bus event $name to the client after the action.
    pub fn dispatch(&mut self, name: impl Into<String>, params: Value) {
        self.events.push(json!({ "name": name.into(), "params": params }));
    }

    /// A validation message for the field path $field (`detailData.email`).
    pub fn error(&mut self, field: &str, message: impl Into<String>) {
        let messages = self
            .errors
            .entry(field.to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));

        if let Value::Array(items) = messages {
            items.push(Value::String(message.into()));
        }
    }

    /// The object under the state root $key; an empty PHP-style `[]` counts as `{}`.
    pub fn object_of(&self, key: &str) -> Value {
        match self.get(key) {
            Value::Object(map) => Value::Object(map.clone()),
            _ => Value::Object(Map::new()),
        }
    }

    /// Add the message $key, translated, to $field.
    pub fn error_t(&mut self, field: &str, key: &str) {
        let message = crate::i18n::translate(self, key);
        self.error(field, message);
    }

    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// End the action with a visit of $url instead of the screen itself.
    pub fn redirect(&mut self, url: impl Into<String>) {
        self.redirect = Some(url.into());
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// A screen nested in this one (a sidebar in the shell, a relation field
    /// in a form), rendered as its full payload.
    pub fn child<'a>(&'a self, key: &'a str, name: &'a str, params: Map<String, Value>) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(async move {
            let screen = screen(name)?;
            let path = format!("{FRAME_PATH}/{name}");
            let mut child = Cx {
                name: name.to_owned(),
                id: short_hash(&format!("{}|{key}", self.id)),
                path,
                query: params.clone(),
                frame: true,
                params: params.clone(),
                state: State::new(),
                errors: Map::new(),
                events: Vec::new(),
                redirect: None,
                session: self.session.clone(),
                auth: self.auth.clone(),
                user: self.user.clone(),
                tenant_id: self.tenant_id,
                origin: self.origin.clone(),
                page_path: self.page_path.clone(),
                parent: Some((self.id.clone(), self.name.clone())),
                mount: Some(short_hash(&format!(
                    "{}|{key}|{name}|{}",
                    self.name,
                    Value::Object(params.clone())
                ))),
                before: None,
            };

            screen.mount(&mut child).await?;
            payload(screen.as_ref(), &mut child).await
        })
    }

    /// The same screen context for another screen in the same request.
    pub(crate) async fn for_request(
        auth: Auth<NoerdUser>,
        request: &Request,
        name: &str,
        path: String,
        params: Map<String, Value>,
        query: Map<String, Value>,
        frame: bool,
    ) -> laravel::Result<Self> {
        let session = request.session()?.clone();
        let user = auth.user().await?;
        let auth = Some(auth);
        let tenant_id = session.get::<i64>(crate::tenancy::SELECTED_TENANT);

        let page_path = if frame {
            request
                .header("referer")
                .and_then(|referer| referer.split_once("://").map(|(_, rest)| rest))
                .and_then(|rest| rest.find('/').map(|at| rest[at..].to_owned()))
                .map(|path| path.split('?').next().unwrap_or_default().to_owned())
                .unwrap_or_else(|| path.clone())
        } else {
            path.clone()
        };

        Ok(Self {
            name: name.to_owned(),
            id: instance_id(name, &path),
            path,
            query,
            frame,
            params,
            state: State::new(),
            errors: Map::new(),
            events: Vec::new(),
            redirect: None,
            session,
            auth,
            user,
            tenant_id,
            origin: request.origin(),
            page_path,
            parent: None,
            mount: None,
            before: None,
        })
    }

    /// A context outside any screen (the shell around a page): the parent of
    /// the shell's screens.
    pub async fn root(request: &Request) -> laravel::Result<Self> {
        let session = request.session()?.clone();
        let user = request.user::<NoerdUser>().await?;
        let tenant_id = session.get::<i64>(crate::tenancy::SELECTED_TENANT);
        let path = request.path().to_owned();

        Ok(Self {
            name: String::new(),
            id: short_hash(&path),
            path: path.clone(),
            query: Map::new(),
            frame: false,
            params: Map::new(),
            state: State::new(),
            errors: Map::new(),
            events: Vec::new(),
            redirect: None,
            session,
            auth: None,
            user,
            tenant_id,
            origin: request.origin(),
            page_path: path,
            parent: None,
            mount: None,
            before: None,
        })
    }

    /// The URL the payload names as the screen's own: actions post to it.
    fn payload_path(&self) -> String {
        if self.query.is_empty() {
            return self.path.clone();
        }

        format!("{}?{}", self.path, build_query(&self.query))
    }
}

pub fn as_int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)),
        Value::String(text) => text.trim().parse().ok(),
        Value::Bool(flag) => Some(i64::from(*flag)),
        _ => None,
    }
}

pub fn as_bool(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|float| float != 0.0),
        Value::String(text) => !matches!(text.as_str(), "" | "0" | "false"),
        Value::Null => false,
        _ => true,
    }
}

/// The payload of the screen as `runtime/screen.ts` reads it.
async fn payload(screen: &dyn AnyScreen, cx: &mut Cx) -> laravel::Result<Value> {
    let props = screen.present(cx).await?;

    let mut state = cx.state.clone();
    for root in screen.sensitive() {
        if state.contains_key(root) {
            state.insert(root.to_owned(), Value::String(String::new()));
        }
    }

    let mut payload = json!({
        "id": cx.id,
        "name": cx.name,
        "view": cx.name,
        "layout": screen.layout(),
        "title": screen.title(cx),
        "path": cx.payload_path(),
        "state": crate::presenter::map_value(state),
        "props": props,
        "errors": cx.errors,
        "events": cx.events,
        "listeners": screen.listeners(cx),
        "writable": screen.writable(),
        "url": url_value(screen.url_bindings_of(cx)),
    });

    if let Some(mount) = &cx.mount {
        payload["mount"] = Value::String(mount.clone());
    }

    Ok(payload)
}

fn url_value(bindings: Map<String, Value>) -> Value {
    if bindings.is_empty() { json!([]) } else { Value::Object(bindings) }
}

/// The outcome an action left for the render that follows it.
fn restore_flash(screen: &dyn AnyScreen, cx: &mut Cx) {
    let key = flash_key(&cx.name, &cx.id);

    let Some(outcome) = cx.session.get::<Value>(&key) else {
        return;
    };

    if let Some(Value::Object(state)) = outcome.get("state") {
        let writable = screen.writable();
        for (root, value) in state {
            if writable.contains(&root.as_str()) {
                cx.state.insert(root.clone(), value.clone());
            }
        }
    }

    if let Some(Value::Object(errors)) = outcome.get("errors") {
        cx.errors = errors.clone();
    }

    if let Some(Value::Array(events)) = outcome.get("events") {
        cx.events.extend(events.iter().cloned());
    }
}

fn request_query(request: &Request) -> Map<String, Value> {
    parse_query(request.uri().query().unwrap_or_default())
}

async fn render_page(route: &ScreenRoute, auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    let screen = screen(route.screen)?;

    if let Some(app) = route.app {
        request.session()?.put(crate::tenancy::SELECTED_APP, app);
    }

    let query = request_query(&request);
    let mut params = query.clone();
    for name in uri_params(route.uri) {
        if let Some(value) = request.route(name) {
            params.insert(name.to_owned(), Value::String(value.to_owned()));
        }
    }

    let path = request.path().to_owned();
    let full = match request.uri().query() {
        Some(query) if !query.is_empty() => format!("{path}?{query}"),
        _ => path.clone(),
    };
    let session = request.session()?.clone();
    let as_modal = query.get("modal").is_some_and(|value| matches!(scalar_string(value).as_str(), "true" | "1"));

    // The URL a routed modal writes (`/crm/account/5?modal=true`), loaded as a
    // page: reopen the record as a modal over the last page of the session.
    if as_modal
        && let Some(previous) = session.get::<String>(PAGE_URL).filter(|previous| *previous != full)
    {
        let mut arguments = Map::new();
        for name in uri_params(route.uri) {
            let value = request.route(name).filter(|value| *value != "new").map(|value| json!(value)).unwrap_or(Value::Null);
            arguments.insert(name.to_owned(), value);
        }
        session.reflash();
        session.flash(crate::modal::OPEN, json!({ "component": route.screen, "arguments": arguments, "url": full, "route": route.name }));
        return Ok(Redirect::to(previous).into_response());
    }

    let mut cx = Cx::for_request(auth, &request, route.screen, path, params, query, false).await?;

    screen.mount(&mut cx).await?;
    restore_flash(screen.as_ref(), &mut cx);

    let payload = payload(screen.as_ref(), &mut cx).await?;

    if !as_modal {
        session.put(PAGE_URL, full);
    }

    Ok(inertia::render("noerd/Screen", props! { screen => payload }).into_response())
}

/// The session key of the last full page visited, the page a reloaded routed modal opens over.
pub const PAGE_URL: &str = "noerd.page_url";

/// The URL a page action returns to while a routed modal is open over the
/// page (the browser shows the modal's `?modal=true` URL): that URL, which
/// reopens the modal, instead of the page's own.
fn routed_modal_return(request: &Request, page_path: &str) -> Option<String> {
    let referer = request.header("referer")?;
    let origin = request.origin();
    let rest = referer.strip_prefix(&origin)?;
    let (path, query) = rest.split_once('?')?;
    let routed = parse_query(query).get("modal").is_some_and(|value| matches!(scalar_string(value).as_str(), "true" | "1"));
    (routed && path != page_path && path.starts_with('/')).then(|| rest.to_owned())
}

/// `GET /noerd/screen/{name}`: a screen the client loads by its name (a modal).
pub async fn render_frame(auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    let name = request.route("name").unwrap_or_default().to_owned();
    let screen = screen(&name)?;
    let query = request_query(&request);
    let path = format!("{FRAME_PATH}/{name}");

    let mut cx = Cx::for_request(auth, &request, &name, path, query.clone(), query, true).await?;

    screen.mount(&mut cx).await?;
    restore_flash(screen.as_ref(), &mut cx);

    let payload = payload(screen.as_ref(), &mut cx).await?;

    Ok(inertia::render("noerd/Screen", props! { screen => payload }).into_response())
}

/// `POST /noerd/screen/{name}/_action/{method}`.
pub async fn run_frame_action(auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    let name = request.route("name").unwrap_or_default().to_owned();
    let query = request_query(&request);
    let path = format!("{FRAME_PATH}/{name}");

    let cx = Cx::for_request(auth, &request, &name, path, query.clone(), query, true).await?;

    run_action(cx, &request, None).await
}

async fn run_page_action(route: &ScreenRoute, auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    let query = request_query(&request);
    let mut params = query.clone();
    for name in uri_params(route.uri) {
        if let Some(value) = request.route(name) {
            params.insert(name.to_owned(), Value::String(value.to_owned()));
        }
    }

    let path = request
        .path()
        .rsplit_once("/_action/")
        .map(|(base, _)| base.to_owned())
        .unwrap_or_else(|| request.path().to_owned());

    let cx = Cx::for_request(auth, &request, route.screen, path, params, query, false).await?;

    run_action(cx, &request, Some(route)).await
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct ActionBody {
    state: Map<String, Value>,
    touched: Vec<String>,
    params: Vec<Value>,
}

async fn run_action(mut cx: Cx, request: &Request, route: Option<&ScreenRoute>) -> laravel::Result<Response> {
    let screen = screen(&cx.name)?;
    let method = request.route("method").unwrap_or_default().to_owned();

    let body: ActionBody = match request.content() {
        Some(bytes) if !bytes.is_empty() => serde_json::from_slice(&bytes)
            .map_err(|error| crate::error(400, format!("Invalid screen action body: {error}")))?,
        _ => ActionBody::default(),
    };

    screen.mount(&mut cx).await?;

    let writable = screen.writable();
    let posted = |root: &String| writable.contains(&root.as_str());

    for (root, value) in body.state.iter().filter(|(root, _)| posted(root) && !body.touched.contains(root)) {
        cx.state.insert(root.clone(), value.clone());
    }

    for root in body.touched.iter().filter(|root| posted(root)) {
        let Some(value) = body.state.get(root) else { continue };
        let before = cx.state.get(root).cloned();
        let changed = before.as_ref() != Some(value);
        cx.state.insert(root.clone(), value.clone());
        if changed {
            cx.before = before;
            screen.updated(&mut cx, root).await?;
            cx.before = None;
        }
    }

    match method.as_str() {
        "$refresh" => {}
        "__dispatch" => {
            let mut params = body.params.into_iter();
            let event = params.next().map(|event| scalar_string(&event)).unwrap_or_default();
            let payload = params.next().unwrap_or(Value::Null);

            if screen.listeners(&cx).contains(&event) {
                screen.call(&mut cx, &event, vec![payload]).await?;
            }
        }
        _ => screen.call(&mut cx, &method, body.params).await?,
    }

    let target = match cx.redirect.clone() {
        Some(url) => url,
        None => target_url(screen.as_ref(), &cx, route),
    };

    let target_path = target.split('?').next().unwrap_or_default().to_owned();
    let target_path = target_path
        .strip_prefix(&cx.origin)
        .map(str::to_owned)
        .unwrap_or(target_path);

    let outcome = json!({
        "state": flashed_state(screen.as_ref(), &cx),
        "errors": cx.errors,
        "events": cx.events,
    });
    cx.session.flash(&flash_key(&cx.name, &instance_id(&cx.name, &target_path)), outcome);

    let target = match (route, cx.redirect.is_none()) {
        (Some(_), true) => routed_modal_return(request, &target_path).unwrap_or(target),
        _ => target,
    };

    Ok(Redirect::to(target).status(303).into_response())
}

/// Where the action ends: the screen's own URL, its route parameters and URL
/// bindings taken from the state the action left.
fn target_url(screen: &dyn AnyScreen, cx: &Cx, route: Option<&ScreenRoute>) -> String {
    let Some(route) = route else {
        // A frame keeps its mount arguments, updated where the state changed
        // them (a record created in a modal gets its new id).
        let mut query = cx.query.clone();
        query.retain(|key, _| cx.state.get(key).is_none_or(|current| !current.is_null()));
        for (key, value) in query.iter_mut() {
            if let Some(current) = cx.state.get(key) {
                *value = current.clone();
            }
        }
        if query.is_empty() {
            return cx.path.clone();
        }
        return format!("{}?{}", cx.path, build_query(&query));
    };

    let route_params = uri_params(route.uri);
    let mut values = cx.params.clone();
    for name in &route_params {
        if let Some(value) = cx.state.get(*name).filter(|value| !value.is_null()) {
            values.insert((*name).to_owned(), value.clone());
        }
    }

    let path = fill_uri(route.uri, &values);

    let mut query = Map::new();
    for (prop, binding) in screen.url_bindings_of(cx) {
        if route_params.contains(&prop.as_str()) {
            continue;
        }

        let alias = binding.get("as").and_then(Value::as_str).unwrap_or(&prop).to_owned();
        let value = cx.get(&prop).clone();
        let except = binding.get("except").cloned().unwrap_or(Value::Null);

        if value.is_null() || value == except || value == json!([]) || value == json!({}) {
            continue;
        }

        query.insert(alias, value);
    }

    if query.is_empty() { path } else { format!("{path}?{}", build_query(&query)) }
}

fn flashed_state(screen: &dyn AnyScreen, cx: &Cx) -> Map<String, Value> {
    let bound: Vec<String> = screen.url_bindings_of(cx).keys().cloned().collect();
    let sensitive = screen.sensitive();

    screen
        .writable()
        .into_iter()
        .filter(|root| !bound.iter().any(|prop| prop == root) && !sensitive.contains(root))
        .filter_map(|root| cx.state.get(root).map(|value| (root.to_owned(), value.clone())))
        .collect()
}

/// The object $value (a `json!({…})`), as screen state.
pub fn object(value: Value) -> State {
    match value {
        Value::Object(map) => map,
        _ => State::new(),
    }
}
