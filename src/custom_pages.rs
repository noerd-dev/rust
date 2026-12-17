//! Custom pages (PHP `CustomPage`, `CustomPageGateway`, `CustomPageTool`, `PageResources`, `CustomPageController`,
//! `CustomPageApiController`): a page that is no list, form or dialog, with its props and the tools it calls, on the
//! screen (`Route::noerd('customers/{modelId}/file', CustomerFile::class)`) and on the REST API (`/api/custom/{key}`).

use std::sync::{Arc, LazyLock, RwLock};

use indexmap::IndexMap;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia, Props};
use laravel::routing::Router;
use serde_json::{Map, Value, json};

use crate::app_configs::{loader, naming};
use crate::ctx::Ctx;
use crate::resources::call::{API, SCREEN};
use crate::resources::definition::Operation;
use crate::resources::field::Field;
use crate::resources::{self, BoxFuture, Call, Record, ResourceContext, ResourceError, Result, gateway};
use crate::routes::{self, Screen, ScreenKind};

/// The input that names the record of the page on the API (PHP `CustomPageTool::RECORD`).
pub const RECORD: &str = "id";

/// A method of a custom page marked `#[Tool]`.
#[derive(Clone, Debug)]
pub struct Tool {
    /// `similar_customers`: the snake case of the method.
    pub name: &'static str,
    /// `similarCustomers`: the method, by which a page calls it.
    pub method: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub confirm: Option<&'static str>,
    pub destructive: bool,
    /// What the screen tells the person after it ran.
    pub message: Option<&'static str>,
    /// A named action the person needs.
    pub requires: Option<&'static str>,
    /// `None`: every channel the page opens.
    pub channels: Option<&'static [&'static str]>,
    /// The inputs by name, as field specs (`{"type": "string", "required": true, "max": 1000}`).
    pub inputs: Vec<(&'static str, Value)>,
}

impl Tool {
    pub fn new(name: &'static str, method: &'static str, description: &'static str) -> Self {
        Self { name, method, description, read_only: false, confirm: None, destructive: false, message: None, requires: None, channels: None, inputs: Vec::new() }
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    pub fn message(mut self, message: &'static str) -> Self {
        self.message = Some(message);
        self
    }

    pub fn input(mut self, name: &'static str, spec: Value) -> Self {
        self.inputs.push((name, spec));
        self
    }

    pub fn runs_on(&self, channel: &str) -> bool {
        self.channels.is_none_or(|channels| channels.contains(&channel))
    }

    pub fn fields(&self) -> Vec<Field> {
        self.inputs.iter().filter_map(|(name, spec)| Field::from_spec(name, spec, "").ok()).collect()
    }
}

/// Who calls a custom page on which channel; the page reads and writes records as the person on the screen channel
/// (PHP `ResourceContext::nested()`).
pub struct PageCall {
    pub ctx: Ctx,
    pub channel: &'static str,
}

impl PageCall {
    pub fn context(&self) -> ResourceContext {
        ResourceContext::screen(&self.ctx)
    }

    pub fn tenant_id(&self) -> i64 {
        self.ctx.tenant_id().unwrap_or_default()
    }
}

/// The server side of a custom page (PHP `CustomPage`).
pub trait CustomPage: Send + Sync + 'static {
    /// `customer_file`: the prefix of its tools.
    fn key(&self) -> &'static str;

    /// `customer::customer-file`.
    fn yaml(&self) -> &'static str;

    /// The resource of the record the page shows, `None` for a page without one.
    fn record(&self) -> Option<&'static str> {
        None
    }

    /// Further resources the page lists or writes.
    fn resources(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn tools(&self) -> Vec<Tool> {
        Vec::new()
    }

    /// What the page starts with besides its tools and resources.
    fn props<'a>(&'a self, _page: &'a PageCall, _record: Option<&'a Record>, _query: &'a Map<String, Value>) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async { Ok(Map::new()) })
    }

    /// Run the tool $tool with the validated $input.
    fn run<'a>(&'a self, _page: &'a PageCall, _tool: &'a str, _record: Option<&'a Record>, _input: Map<String, Value>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async { Err(ResourceError::NotFound) })
    }

    /// The resources of the page: its record's first (PHP `pageResources()`).
    fn page_resources(&self) -> Vec<&'static str> {
        let mut keys: Vec<&'static str> = self.record().into_iter().collect();
        for key in self.resources() {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }
}

static REGISTRY: LazyLock<RwLock<Vec<Arc<dyn CustomPage>>>> = LazyLock::new(Default::default);

pub fn register(page: impl CustomPage) {
    let mut registry = REGISTRY.write().expect("custom pages");
    assert!(!registry.iter().any(|known| known.key() == page.key()), "The custom page [{}] is registered twice.", page.key());
    registry.push(Arc::new(page));
}

pub fn get(key: &str) -> Option<Arc<dyn CustomPage>> {
    REGISTRY.read().expect("custom pages").iter().find(|page| page.key() == key).cloned()
}

fn of_yaml(yaml: &str) -> Option<Arc<dyn CustomPage>> {
    REGISTRY.read().expect("custom pages").iter().find(|page| page.yaml() == yaml).cloned()
}

fn not_found(message: String) -> ResourceError {
    ResourceError::Unknown(message)
}

/// PHP `CustomPageGateway::opensOn()`.
pub fn opens_on(page: &dyn CustomPage, channel: &str) -> bool {
    loader::opens_on("custom", page.yaml(), channel, None) == Some(true)
}

/// PHP `CustomPageGateway::enter()`.
async fn enter(key: &str, call: &PageCall) -> Result<Arc<dyn CustomPage>> {
    let page = get(key).filter(|page| opens_on(&**page, call.channel)).ok_or_else(|| not_found(format!("The custom page [{key}] does not exist on the [{}] channel.", call.channel)))?;
    let rule = crate::screen_access::rule_of("custom", Some(page.yaml()));
    if !crate::screen_access::verdict(&call.ctx, rule.as_ref(), call.ctx.tenant_id()).await?.allowed() {
        return Err(ResourceError::Forbidden(call.ctx.t("This action is unauthorized.")));
    }
    Ok(page)
}

/// PHP `CustomPageGateway::permits()`.
async fn permits(page: &dyn CustomPage, tool: &Tool, call: &PageCall) -> laravel::Result<bool> {
    if !tool.runs_on(call.channel) {
        return Ok(false);
    }
    let Some(user) = &call.ctx.user else {
        return Ok(false);
    };
    let actor = crate::access::Actor { id: user.id, super_admin: user.super_admin };
    if !crate::access::can_perform_action(&actor, call.tenant_id(), tool.requires).await? {
        return Ok(false);
    }
    let Some(resource) = page.record().and_then(resources::get) else {
        return Ok(true);
    };
    Ok(tool.read_only || crate::access::object(&actor, call.tenant_id(), Operation::Update.ability(), &resource.model().class).await?)
}

/// The record the page shows (PHP `CustomPageGateway::record()`).
async fn record(page: &dyn CustomPage, call: &PageCall, id: Option<&str>) -> Result<Option<Record>> {
    let Some(key) = page.record() else {
        return Ok(None);
    };
    let Some(id) = id.filter(|id| !id.is_empty()) else {
        return Err(not_found(format!("The custom page [{}] needs the record it shows.", page.key())));
    };
    let resource_call = Call::of(key, call.context()).await?;
    Ok(Some(gateway::get(&resource_call, &gateway::id_identifier(id)).await?))
}

/// PHP `CustomPageGateway::open()`: the page with its record and props.
pub async fn open(key: &str, call: &PageCall, id: Option<&str>, query: &Map<String, Value>) -> Result<(Arc<dyn CustomPage>, Map<String, Value>)> {
    let page = enter(key, call).await?;
    let record = record(&*page, call, id).await?;
    let props = page.props(call, record.as_ref(), query).await?;
    Ok((page, props))
}

/// PHP `CustomPageGateway::tools()`: the tools the person may call on the channel.
pub async fn tools(key: &str, call: &PageCall) -> Result<Vec<Tool>> {
    let page = enter(key, call).await?;
    let mut permitted = Vec::new();
    for tool in page.tools() {
        if permits(&*page, &tool, call).await? {
            permitted.push(tool);
        }
    }
    Ok(permitted)
}

/// PHP `CustomPageGateway::call()`: run a tool with its validated input.
pub async fn call(key: &str, name: &str, call: &PageCall, id: Option<&str>, input: &Map<String, Value>) -> Result<Value> {
    let page = enter(key, call).await?;
    let Some(tool) = page.tools().into_iter().find(|tool| tool.name == name && tool.runs_on(call.channel)) else {
        return Err(not_found(format!("The custom page [{key}] offers no tool [{name}] on the [{}] channel.", call.channel)));
    };
    if !permits(&*page, &tool, call).await? {
        return Err(ResourceError::Forbidden(call.ctx.t("This action is unauthorized.")));
    }
    crate::tenancy::run(call.tenant_id(), async {
        let record = record(&*page, call, id).await?;
        let validated = validate(&tool, call, input)?;
        page.run(call, tool.name, record.as_ref(), validated).await
    })
    .await
}

fn validate(tool: &Tool, call: &PageCall, input: &Map<String, Value>) -> Result<Map<String, Value>> {
    let mut rules: IndexMap<String, Vec<String>> = IndexMap::new();
    for field in tool.fields() {
        rules.extend(field.validation_rules(true, ""));
    }
    let input = match gateway::clean(Value::Object(input.clone())) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    gateway::run_validator(&input, &rules, &Map::new(), &Map::new(), &call.ctx.locale).map_err(ResourceError::Validation)
}

/// The name base of the routes of a resource's screens: the one with an action route (PHP `ResourceRoutes::baseOf()`).
pub fn resource_base(key: &str) -> Option<String> {
    routes::all()
        .into_iter()
        .filter(|route| route.name.ends_with(".action") && route.screen.as_ref().and_then(|screen| screen.resource.as_deref()) == Some(key))
        .map(|route| route.name.trim_end_matches(".action").to_owned())
        .max_by_key(|base| ["index", "create", "show", "edit"].iter().filter(|page| routes::has(&format!("{base}.{page}"))).count())
}

const ID: &str = ":id";

/// PHP `PageResources::of()`: where the page lists and writes the records of its resources.
pub async fn page_resources(keys: &[&'static str], context: &ResourceContext) -> laravel::Result<Value> {
    let mut resources = Map::new();
    for key in keys {
        let call = Call::of(key, context.clone()).await?;
        resources.insert((*key).to_owned(), endpoints(&call).await?);
    }
    Ok(Value::Object(resources))
}

async fn endpoints(call: &Call) -> laravel::Result<Value> {
    let base = resource_base(call.key());
    let channel = call.context.channel;
    let writes = call.resource.detail_yaml().and_then(|yaml| loader::opens_on("detail", yaml, channel, None)) != Some(false);
    let lists = call.resource.list_yaml().and_then(|yaml| loader::opens_on("list", yaml, channel, None)) != Some(false);
    let mut urls = Map::new();
    for (entry, route, operation, open, with_id) in [
        ("list", "index", Operation::List, lists, false),
        ("create", "store", Operation::Create, writes, false),
        ("update", "update", Operation::Update, writes, true),
        ("delete", "destroy", Operation::Delete, writes, true),
    ] {
        let url = match &base {
            Some(base) if open && call.offers(operation).await? => {
                let arguments = if with_id { Map::from_iter([("modelId".to_owned(), json!(ID))]) } else { Map::new() };
                url(&format!("{base}.{route}"), &arguments)
            }
            _ => None,
        };
        urls.insert(entry.to_owned(), url.map_or(Value::Null, Value::String));
    }
    let mut actions = Map::new();
    if let Some(base) = &base {
        for action in call.actions() {
            if !(call.reaches(None).await? && call.permitted_for(action.permission).await?) {
                continue;
            }
            let url = match (action.opens_dialog(), action.needs_record) {
                (true, true) => url(&format!("{base}.dialog"), &Map::from_iter([("modelId".to_owned(), json!(ID)), ("dialog".to_owned(), json!(action.name))])),
                (true, false) => url(&format!("{base}.type-dialog"), &Map::from_iter([("dialog".to_owned(), json!(action.name))])),
                (false, true) => url(&format!("{base}.action"), &Map::from_iter([("modelId".to_owned(), json!(ID)), ("action".to_owned(), json!(action.name))])),
                (false, false) => url(&format!("{base}.bulk"), &Map::from_iter([("action".to_owned(), json!(action.name))])),
            };
            if let Some(url) = url {
                actions.insert(
                    action.name.to_owned(),
                    json!({ "url": url, "confirm": action.confirm.map(|confirm| call.t(confirm)), "destructive": false, "dialog": action.opens_dialog() }),
                );
            }
        }
    }
    urls.insert("actions".into(), if actions.is_empty() { json!([]) } else { Value::Object(actions) });
    Ok(Value::Object(urls))
}

fn url(route: &str, arguments: &Map<String, Value>) -> Option<String> {
    if routes::has(route) { crate::link::url(route, arguments) } else { None }
}

/// The registration of a custom page's routes: `noerd("/customers/{modelId}/file", "customer_file")`.
pub struct Registration {
    uri: String,
    key: &'static str,
    name: Option<String>,
}

/// PHP `Route::noerd($uri, CustomPage::class)`.
pub fn noerd(uri: &str, key: &'static str) -> Registration {
    Registration { uri: uri.trim_end_matches('/').to_owned(), key, name: None }
}

impl Registration {
    pub fn name(mut self, base: &str) -> Self {
        self.name = Some(base.to_owned());
        self
    }

    pub fn register(self, router: &mut Router) {
        let page = get(self.key).unwrap_or_else(|| panic!("No custom page [{}] is registered.", self.key));
        let base = self.name.clone().unwrap_or_else(|| crate::screens::base_of(&self.uri));
        let screen = |action: &str| Screen {
            kind: ScreenKind::Custom,
            page: action.to_owned(),
            resource: None,
            list_yaml: None,
            detail_yaml: None,
            component: Some(page.yaml().to_owned()),
            base: Some(base.clone()),
        };
        let tool_uri = format!("{}/tools/{{tool}}", self.uri);
        routes::name_screen(&base, "GET", &self.uri, screen("show"), Vec::new());
        routes::name_screen(&format!("{base}.tool"), "GET", &tool_uri, screen("tool"), Vec::new());
        routes::also(&format!("{base}.tool"), "POST", &tool_uri);
        router.get(&self.uri, show);
        router.get(&tool_uri, tool);
        router.post(&tool_uri, tool);
    }
}

fn screen_refusal(ctx: &Ctx, inertia: &Inertia, data: bool, error: ResourceError) -> Response {
    match error {
        ResourceError::Validation(errors) => crate::frame::invalid(ctx, inertia, data, errors),
        ResourceError::NotFound | ResourceError::Unknown(_) => crate::screens::status_answer(ctx, 404, "", data),
        ResourceError::Forbidden(message) => crate::screens::status_answer(ctx, 403, &message, data),
        ResourceError::Refused(message) => (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message }))).into_response(),
        ResourceError::Conflict(message) => (StatusCode::CONFLICT, Json(json!({ "message": message }))).into_response(),
        ResourceError::Other(error) => error.into_response(),
    }
}

fn page_of_screen(screen: &Screen) -> Option<Arc<dyn CustomPage>> {
    screen.component.as_deref().and_then(of_yaml)
}

/// `GET {uri}`: the page (PHP `CustomPageController::show()`).
pub async fn show(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let (ctx, screen, request) = match crate::screens::enter(request).await {
        Ok(entered) => entered,
        Err(response) => return Ok(response),
    };
    let Some(page) = page_of_screen(&screen) else {
        return Ok(crate::screens::errors_page(&ctx, 404));
    };
    let base = screen.base.clone().unwrap_or_default();
    let model_id = request.route("modelId").map(str::to_owned);
    let call = PageCall { ctx: ctx.clone(), channel: SCREEN };
    let data = ctx.answers_with_data();
    let opened = async {
        let (_, props) = open(page.key(), &call, model_id.as_deref(), &ctx.query).await?;
        let tools = tools(page.key(), &call).await?;
        Ok::<_, ResourceError>((props, tools))
    }
    .await;
    let (props, tools) = match opened {
        Ok(opened) => opened,
        Err(ResourceError::Other(error)) => return Err(error),
        Err(error) => return Ok(screen_refusal(&ctx, &inertia, data, error)),
    };
    let mut offered = Map::new();
    for tool in &tools {
        let mut arguments = Map::new();
        if let Some(id) = &model_id {
            arguments.insert("modelId".into(), json!(id));
        }
        arguments.insert("tool".into(), json!(tool.name));
        offered.insert(
            tool.method.to_owned(),
            json!({
                "url": routes::url(&format!("{base}.tool"), &arguments),
                "readOnly": tool.read_only,
                "confirm": tool.confirm.map(|confirm| ctx.t(confirm)),
                "destructive": tool.destructive,
            }),
        );
    }
    let resources = page_resources(&page.page_resources(), &call.context()).await?;
    let mut all = Props::new();
    for (key, value) in props {
        all.insert(key, value);
    }
    all.insert("custom", json!({ "resources": resources, "tools": if offered.is_empty() { json!([]) } else { Value::Object(offered) } }));
    Ok(inertia::render(&naming::page_of_component(page.yaml()).unwrap_or_default(), all).into_response())
}

/// `GET|POST {uri}/tools/{tool}`: a read-only tool answers GET and POST, every other one POST only
/// (PHP `CustomPageController::tool()`).
pub async fn tool(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let (ctx, screen, request) = match crate::screens::enter(request).await {
        Ok(entered) => entered,
        Err(response) => return Ok(response),
    };
    let Some(page) = page_of_screen(&screen) else {
        return Ok(crate::screens::errors_page(&ctx, 404));
    };
    let name = request.route("tool").unwrap_or_default().to_owned();
    let post = request.method().as_str() == "POST";
    let answers_json = request.wants_json() || crate::frame::active(&request) || !post;
    let call = PageCall { ctx: ctx.clone(), channel: SCREEN };
    let input = if post {
        match request.json::<Value>() {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    } else {
        ctx.query.clone()
    };
    let outcome = async {
        let offered = tools(page.key(), &call).await?.into_iter().find(|tool| tool.name == name);
        if offered.as_ref().is_some_and(|tool| !tool.read_only) && !post {
            return Ok(Err(crate::errors::abort(&request, StatusCode::METHOD_NOT_ALLOWED)));
        }
        let data = self::call(page.key(), &name, &call, request.route("modelId"), &input).await?;
        Ok::<_, ResourceError>(Ok((offered, data)))
    }
    .await;
    let (offered, data) = match outcome {
        Ok(Ok(done)) => done,
        Ok(Err(response)) => return Ok(response),
        Err(ResourceError::Other(error)) => return Err(error),
        Err(error) => return Ok(screen_refusal(&ctx, &inertia, answers_json, error)),
    };
    let mut flash = Map::new();
    if let Some(message) = offered.and_then(|tool| tool.message) {
        flash.insert("message".into(), json!(ctx.t(message)));
    }
    if !answers_json {
        for (key, value) in flash {
            inertia.flash(key, value);
        }
        return Ok(Redirect::back().into_response());
    }
    Ok(Json(json!({ "data": data, "flash": if flash.is_empty() { Value::Null } else { Value::Object(flash) }, "redirect": Value::Null })).into_response())
}

/// The routes of the REST API of the custom pages (`routes/noerd-resources-api.php`).
pub fn api_routes(router: &mut Router) {
    crate::route!(router, get, "noerd.custom.describe", "/api/custom/{key}", api_describe);
    crate::route!(router, get, "noerd.custom.tool", "/api/custom/{key}/tools/{tool}", api_call);
    router.post("/api/custom/{key}/tools/{tool}", api_call);
    crate::route!(router, get, "noerd.custom.tool.record", "/api/custom/{key}/{id}/tools/{tool}", api_call);
    router.post("/api/custom/{key}/{id}/tools/{tool}", api_call);
}

fn message(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "message": message.into() }))).into_response()
}

/// PHP `CustomPageApiController::run()`.
async fn api_run<F>(request: Request, work: F) -> laravel::Result<Response>
where
    F: AsyncFnOnce(&PageCall, &Request) -> Result<Response>,
{
    let ctx = match crate::api::enter(&request).await? {
        Ok(ctx) => ctx,
        Err(response) => return Ok(response),
    };
    let call = PageCall { ctx: ctx.clone(), channel: API };
    Ok(match work(&call, &request).await {
        Ok(response) => response,
        Err(ResourceError::Validation(errors)) => crate::api::invalid(&ctx, errors),
        Err(ResourceError::Refused(reason)) => message(StatusCode::UNPROCESSABLE_ENTITY, reason),
        Err(ResourceError::Conflict(reason)) => message(StatusCode::CONFLICT, reason),
        Err(ResourceError::Forbidden(_)) => message(StatusCode::FORBIDDEN, ctx.t("This action is unauthorized.")),
        Err(ResourceError::NotFound | ResourceError::Unknown(_)) => message(StatusCode::NOT_FOUND, "Not found."),
        Err(ResourceError::Other(error)) => return Err(error),
    })
}

/// `GET /api/custom/{key}`.
pub async fn api_describe(request: Request) -> laravel::Result<Response> {
    api_run(request, async |call: &PageCall, request: &Request| {
        let key = request.route("key").unwrap_or_default().to_owned();
        let described: Vec<Value> = tools(&key, call)
            .await?
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "readOnly": tool.read_only,
                    "parameters": tool.fields().iter().map(Field::describe).collect::<Vec<_>>(),
                })
            })
            .collect();
        Ok(Json(json!({ "data": described })).into_response())
    })
    .await
}

/// `GET|POST /api/custom/{key}[/{id}]/tools/{tool}`: a read-only tool answers GET, every other one POST.
pub async fn api_call(request: Request) -> laravel::Result<Response> {
    if let Some(id) = request.route("id")
        && (id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Ok(crate::errors::not_found(request).await);
    }
    api_run(request, async |call: &PageCall, request: &Request| {
        let key = request.route("key").unwrap_or_default().to_owned();
        let name = request.route("tool").unwrap_or_default().to_owned();
        let get = request.method().as_str() == "GET";
        let offered = tools(&key, call).await?.into_iter().find(|tool| tool.name == name);
        if offered.is_some_and(|tool| tool.read_only != get) {
            return Ok(crate::errors::abort(request, StatusCode::METHOD_NOT_ALLOWED));
        }
        let input = if get {
            call.ctx.query.clone()
        } else {
            match request.json::<Value>() {
                Ok(Value::Object(map)) => map,
                _ => Map::new(),
            }
        };
        let data = self::call(&key, &name, call, request.route("id"), &input).await?;
        Ok(Json(json!({ "data": data })).into_response())
    })
    .await
}
