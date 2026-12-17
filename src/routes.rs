//! Named routes (PHP `route('customers.index')`): what a YAML `route:` /
//! `modalRoute:` names, how a URL of a route is built and which route a
//! request matched.

use std::sync::{LazyLock, RwLock};

use serde_json::{Map, Value};

#[derive(Clone, Debug)]
pub struct NamedRoute {
    pub name: String,
    pub method: &'static str,
    pub uri: String,
    /// The screen the route belongs to, `None` for a route of its own (the login, the apps).
    pub screen: Option<Screen>,
    /// What the route's middleware asks beyond a member (PHP `setup`, `app-access:…`).
    pub guards: Vec<Guard>,
}

/// The kind of a screen (PHP `ScreenKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenKind {
    List,
    Detail,
    Settings,
    Dashboard,
    Custom,
    Dialog,
}

impl ScreenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Detail => "detail",
            Self::Settings => "settings",
            Self::Dashboard => "dashboard",
            Self::Custom => "custom",
            Self::Dialog => "dialog",
        }
    }
}

/// What a screen route needs to know of its screen: its kind, the page it does (`index`, `edit`, …) and its YAMLs.
#[derive(Clone, Debug)]
pub struct Screen {
    pub kind: ScreenKind,
    /// The action of the route: `index`, `create`, `store`, `show`, `edit`, `update`, `destroy`, `export`, …
    pub page: String,
    /// The resource key of a list or detail screen.
    pub resource: Option<String>,
    /// The list and detail YAML of a resource screen (`customer::customers-list`).
    pub list_yaml: Option<String>,
    pub detail_yaml: Option<String>,
    /// The YAML of a screen of another kind (settings, dashboard, custom, dialog).
    pub component: Option<String>,
    /// The name base of the screen's routes (`customers`, `noerd.languages`).
    pub base: Option<String>,
}

impl Screen {
    pub fn of_resource(&self) -> bool {
        matches!(self.kind, ScreenKind::List | ScreenKind::Detail) && self.resource.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guard {
    /// Administrators of the tenant only.
    Setup,
    /// The tenant uses one of the apps and the person may use it.
    AppAccess(Vec<String>),
}

static ROUTES: LazyLock<RwLock<Vec<NamedRoute>>> = LazyLock::new(Default::default);

/// Register the name of a route. The first registration of a name wins.
pub fn name(name: &str, method: &'static str, uri: &str) {
    let mut routes = ROUTES.write().expect("named routes");

    if routes.iter().any(|route| route.name == name) {
        return;
    }

    routes.push(NamedRoute { name: name.to_owned(), method, uri: uri.to_owned(), screen: None, guards: Vec::new() });
}

/// Register the name of a screen route.
pub fn name_screen(name: &str, method: &'static str, uri: &str, screen: Screen, guards: Vec<Guard>) {
    let mut routes = ROUTES.write().expect("named routes");

    if routes.iter().any(|route| route.name == name) {
        return;
    }

    routes.push(NamedRoute { name: name.to_owned(), method, uri: uri.to_owned(), screen: Some(screen), guards });
}

/// Add guards to routes registered already (a group's middleware).
pub fn guard(names: &[String], guard: Guard) {
    let mut routes = ROUTES.write().expect("named routes");
    for route in routes.iter_mut().filter(|route| names.contains(&route.name)) {
        if !route.guards.contains(&guard) {
            route.guards.push(guard.clone());
        }
    }
}

/// Every registered route.
pub fn all() -> Vec<NamedRoute> {
    ROUTES.read().expect("named routes").clone()
}

/// Register a route on the router under a name: `route!(router, get, "customers.index", "/customers", handler)`.
#[macro_export]
macro_rules! route {
    ($router:expr, get, $name:expr, $uri:expr, $handler:expr) => {{
        $crate::routes::name($name, "GET", $uri);
        $router.get($uri, $handler)
    }};
    ($router:expr, post, $name:expr, $uri:expr, $handler:expr) => {{
        $crate::routes::name($name, "POST", $uri);
        $router.post($uri, $handler)
    }};
    ($router:expr, put, $name:expr, $uri:expr, $handler:expr) => {{
        $crate::routes::name($name, "PUT", $uri);
        $router.put($uri, $handler)
    }};
    ($router:expr, patch, $name:expr, $uri:expr, $handler:expr) => {{
        $crate::routes::name($name, "PATCH", $uri);
        $router.patch($uri, $handler)
    }};
    ($router:expr, delete, $name:expr, $uri:expr, $handler:expr) => {{
        $crate::routes::name($name, "DELETE", $uri);
        $router.delete($uri, $handler)
    }};
}

pub fn find(name: &str) -> Option<NamedRoute> {
    ROUTES.read().expect("named routes").iter().find(|route| route.name == name).cloned()
}

pub fn has(name: &str) -> bool {
    find(name).is_some()
}

/// The further methods of named routes that answer several (`GET|POST`): method, URI, name.
static ALSO: LazyLock<RwLock<Vec<(&'static str, String, String)>>> = LazyLock::new(Default::default);

/// Let the named route $name answer $method on $uri as well.
pub fn also(name: &str, method: &'static str, uri: &str) {
    ALSO.write().expect("route methods").push((method, uri.to_owned(), name.to_owned()));
}

/// The name of the route with $method and the URI pattern $uri (`/customers/{modelId}/edit`).
pub fn name_of(method: &str, uri: &str) -> Option<String> {
    let method = if method == "HEAD" { "GET" } else { method };

    ROUTES
        .read()
        .expect("named routes")
        .iter()
        .find(|route| route.method == method && route.uri == uri)
        .map(|route| route.name.clone())
        .or_else(|| ALSO.read().expect("route methods").iter().find(|(known, path, _)| *known == method && path == uri).map(|(_, _, name)| name.clone()))
}

/// Whether the route $current matches the pattern $pattern (`noerd.users.*`).
pub fn is(current: Option<&str>, pattern: &str) -> bool {
    let Some(current) = current else {
        return false;
    };

    match pattern.strip_suffix('*') {
        Some(prefix) => current.starts_with(prefix),
        None => current == pattern,
    }
}

/// The path of the route $name (PHP `LinkResolver::url`): its parameters
/// filled from $arguments, the other arguments as its query string. A route
/// that misses a required parameter falls back to its `.create` sibling; a
/// name no route carries gives `None`.
pub fn url(name: &str, arguments: &Map<String, Value>) -> Option<String> {
    let route = find(name)?;
    let arguments: Map<String, Value> = arguments
        .iter()
        .filter(|(_, value)| !value.is_null() && value.as_str() != Some(""))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();

    let parameters = parameters(&route.uri);
    let missing = parameters.iter().any(|(parameter, optional)| !optional && !arguments.contains_key(parameter));

    if missing {
        let create = match name.rsplit_once('.') {
            Some((base, _)) => format!("{base}.create"),
            None => format!("{name}.create"),
        };

        return if create != name && has(&create) { url(&create, &arguments) } else { None };
    }

    Some(fill(&route.uri, &arguments))
}

/// The path of the route $name with the arguments given as pairs.
pub fn url_with(name: &str, arguments: &[(&str, Value)]) -> Option<String> {
    url(name, &arguments.iter().map(|(key, value)| ((*key).to_owned(), value.clone())).collect())
}

fn parameters(uri: &str) -> Vec<(String, bool)> {
    uri.split('/')
        .filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
        .map(|parameter| match parameter.strip_suffix('?') {
            Some(name) => (name.to_owned(), true),
            None => (parameter.to_owned(), false),
        })
        .collect()
}

fn fill(uri: &str, arguments: &Map<String, Value>) -> String {
    let mut used = Vec::new();
    let mut path = String::new();

    for segment in uri.split('/').filter(|segment| !segment.is_empty()) {
        match segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
            Some(parameter) => {
                let parameter = parameter.trim_end_matches('?');
                used.push(parameter.to_owned());
                if let Some(value) = arguments.get(parameter) {
                    path.push('/');
                    path.push_str(&encode_segment(&scalar(value)));
                }
            }
            None => {
                path.push('/');
                path.push_str(segment);
            }
        }
    }

    if path.is_empty() {
        path.push('/');
    }

    let rest: Map<String, Value> = arguments.iter().filter(|(key, _)| !used.contains(key)).map(|(key, value)| (key.clone(), value.clone())).collect();
    let query = query_string(&rest);

    if query.is_empty() { path } else { format!("{path}?{query}") }
}

/// A value as the text of a URL segment or query parameter (PHP's casts: `true` → `1`).
pub fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "1" } else { "0" }.to_owned(),
        other => other.to_string(),
    }
}

/// $parameters as a query string the way PHP's `http_build_query` writes it
/// (`cf[name]=x`, spaces as `+`).
pub fn query_string(parameters: &Map<String, Value>) -> String {
    let mut pairs = Vec::new();

    for (key, value) in parameters {
        push_pairs(&mut pairs, key.clone(), value);
    }

    pairs.join("&")
}

fn push_pairs(pairs: &mut Vec<String>, key: String, value: &Value) {
    match value {
        Value::Null => {}
        Value::Object(entries) => {
            for (child, value) in entries {
                push_pairs(pairs, format!("{key}[{child}]"), value);
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                push_pairs(pairs, format!("{key}[{index}]"), value);
            }
        }
        other => pairs.push(format!("{}={}", encode_component(&key), encode_component(&scalar(other)))),
    }
}

fn encode_component(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>().replace("%5B", "[").replace("%5D", "]")
}

fn encode_segment(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            // Laravel's `RouteUrlGenerator::$dontEncode`.
            b'/' | b'@' | b':' | b';' | b',' | b'=' | b'+' | b'!' | b'*' | b'|' | b'?' | b'&' | b'#' | b'%' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// A query string as nested values (PHP's `$_GET`): `cf[name]=x` becomes `{"cf": {"name": "x"}}`.
pub fn parse_query(query: &str) -> Map<String, Value> {
    let mut parsed = Map::new();

    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        let (root, path) = match key.find('[') {
            Some(at) => (key[..at].to_owned(), key[at..].to_owned()),
            None => (key.to_string(), String::new()),
        };

        if root.is_empty() {
            continue;
        }

        let keys: Vec<String> = path
            .split('[')
            .filter(|part| !part.is_empty())
            .map(|part| part.trim_end_matches(']').to_owned())
            .collect();

        insert(&mut parsed, &root, &keys, Value::String(value.into_owned()));
    }

    parsed
}

fn insert(target: &mut Map<String, Value>, key: &str, rest: &[String], value: Value) {
    let Some((next, deeper)) = rest.split_first() else {
        target.insert(key.to_owned(), value);
        return;
    };

    let entry = target.entry(key.to_owned()).or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }

    let Value::Object(child) = entry else {
        return;
    };

    let next = if next.is_empty() { child.len().to_string() } else { next.clone() };
    insert(child, &next, deeper, value);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn urls_fill_parameters_and_append_the_rest() {
        name("test.items.index", "GET", "/test/items");
        name("test.items.create", "GET", "/test/items/create");
        name("test.items.edit", "GET", "/test/items/{modelId}/edit");

        let arguments = json!({ "modelId": 5, "customer_id": 3, "select": true });
        assert_eq!(url("test.items.edit", arguments.as_object().unwrap()).as_deref(), Some("/test/items/5/edit?customer_id=3&select=1"));

        let arguments = json!({ "customer_id": 3 });
        assert_eq!(url("test.items.edit", arguments.as_object().unwrap()).as_deref(), Some("/test/items/create?customer_id=3"));
        assert_eq!(url("test.unknown", &Map::new()), None);
    }

    #[test]
    fn queries_nest_brackets() {
        let parsed = parse_query("search=a+b&cf%5Bname%5D=x&filter[status]=&page=2");
        assert_eq!(Value::Object(parsed), json!({ "search": "a b", "cf": { "name": "x" }, "filter": { "status": "" }, "page": "2" }));
    }
}

/// The URL prefix of the core's pages (`NOERD_ROUTE_PREFIX`, `noerd`).
pub fn prefix() -> String {
    std::env::var("NOERD_ROUTE_PREFIX").unwrap_or_else(|_| "noerd".to_owned()).trim_matches('/').to_owned()
}

/// Whether $path lies beneath the core's prefix (PHP `RoutePrefix::owns`).
pub fn owns_path(path: &str) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or_default().trim_matches('/');
    let prefix = prefix();

    if prefix.is_empty() {
        return matches!(path.split('/').next(), Some("apps" | "setup"));
    }

    path == prefix || path.starts_with(&format!("{prefix}/"))
}
