//! The YAML app configs (`app-configs/{app}/…`): navigation, lists, details,
//! pages, settings pages and setup collections (PHP `StaticConfigHelper`).
//!
//! A package ships its configs in its own `app-configs` folder; the host's
//! `app-configs` folder wins over them, file by file. A screen YAML may name
//! the channels it exists on (`channels: [screen, api, mcp]`, all without
//! the key); a file that leaves a channel out is skipped there, so a copy
//! further down the search may take its place.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::SystemTime;

use indexmap::IndexMap;
use serde_json::Value;

const HOST: &str = "app-configs";

/// The channels a screen YAML names.
pub const WEB: &str = "web";
pub const API: &str = "api";
pub const MCP: &str = "mcp";

static PACKAGE_ROOTS: LazyLock<RwLock<Vec<PathBuf>>> = LazyLock::new(Default::default);
static YAML_CACHE: LazyLock<Mutex<HashMap<PathBuf, (Option<SystemTime>, u64, Value)>>> = LazyLock::new(Default::default);

/// Add a package's `app-configs` folder (searched after the host's).
pub fn add_root(path: impl Into<PathBuf>) {
    let path = path.into();
    let mut roots = PACKAGE_ROOTS.write().expect("app config roots");

    if !roots.contains(&path) {
        roots.push(path);
    }
}

fn package_roots() -> Vec<PathBuf> {
    PACKAGE_ROOTS.read().expect("app config roots").clone()
}

/// The host's folder of the app $app.
pub fn host_folder(app: &str) -> PathBuf {
    PathBuf::from(HOST).join(app.to_lowercase())
}

/// The folders of the app $app the packages ship.
pub fn module_folders(app: &str) -> Vec<PathBuf> {
    let app = app.to_lowercase();
    package_roots().into_iter().map(|root| root.join(&app)).filter(|path| path.is_dir()).collect()
}

/// A YAML file as JSON, `None` when it is missing; a broken or scalar file is an empty map.
pub fn parse(path: &Path) -> Option<Value> {
    let metadata = std::fs::metadata(path).ok()?;
    let version = (metadata.modified().ok(), metadata.len());

    if let Some((modified, size, value)) = YAML_CACHE.lock().expect("yaml cache").get(path)
        && (*modified, *size) == version
    {
        return Some(value.clone());
    }

    let text = std::fs::read_to_string(path).ok()?;
    let value = match serde_yaml::from_str::<Value>(&text) {
        Ok(value @ Value::Object(_)) => value,
        Ok(_) => Value::Object(Default::default()),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "Invalid noerd app config");
            Value::Object(Default::default())
        }
    };
    YAML_CACHE.lock().expect("yaml cache").insert(path.to_owned(), (version.0, version.1, value.clone()));
    Some(value)
}

/// `customer::customers-list` → (`customer`, `customers-list`).
pub fn split(component: &str) -> (&str, &str) {
    component.split_once("::").unwrap_or(("noerd", component))
}

fn safe_folder(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// What the configs of a request are searched by: the app the person works
/// in, the app folders they may use in the tenant (`setup` always) and the
/// active apps of the installation.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub current_app: Option<String>,
    pub allowed: Vec<String>,
    pub active: Vec<String>,
}

impl Scope {
    /// A scope that only knows the owner app of a component (commands, the API).
    pub fn bare() -> Self {
        Self { current_app: None, allowed: vec!["setup".to_owned()], active: Vec::new() }
    }

    /// The roots searched for a config, the project's copy before the module's
    /// (PHP `configSearchRoots`).
    pub fn roots(&self, owner: Option<&str>) -> Vec<PathBuf> {
        let current = self.current_app.as_deref().map(str::to_lowercase);
        let mut roots = Vec::new();

        if let Some(current) = &current {
            roots.push(host_folder(current));
        }
        let mut search: Vec<String> = self.active.clone();
        for folder in &self.allowed {
            if !search.contains(folder) {
                search.push(folder.clone());
            }
        }
        for folder in &search {
            if self.allowed.contains(folder) && Some(folder) != current.as_ref() {
                roots.push(host_folder(folder));
            }
        }
        if let Some(current) = &current {
            roots.extend(module_folders(current));
        }
        for folder in &self.allowed {
            if Some(folder) != current.as_ref() {
                roots.extend(module_folders(folder));
            }
        }
        if let Some(owner) = owner.filter(|owner| safe_folder(owner)) {
            roots.push(host_folder(owner));
            roots.extend(module_folders(owner));
        }

        let mut unique = Vec::new();
        for root in roots {
            if !unique.contains(&root) {
                unique.push(root);
            }
        }
        unique
    }

    /// The first config file at $sub_path below the roots; with a channel,
    /// the first one existing on it (PHP `findConfigPath`).
    pub fn find(&self, sub_path: &str, owner: Option<&str>, channel: Option<&str>) -> Option<PathBuf> {
        let roots = self.roots(owner);
        match channel {
            Some(channel) => open_file(&roots, sub_path, channel),
            None => roots.into_iter().map(|root| root.join(sub_path)).find(|path| path.is_file()),
        }
    }

    /// Whether a screen of the component exists on the channel: `None` when
    /// it has no such YAML at all (PHP `opensOn`).
    pub fn opens_on(&self, kind: &str, component: &str, channel: &str, app: Option<&str>) -> Option<bool> {
        let owner = crate::naming::owner_app(component);
        let roots = if channel == WEB { self.roots(owner.as_deref()) } else { channel_roots(app, owner.as_deref()) };

        if kind == "list" {
            let files = list_files(&roots, crate::naming::bare_name(component), channel);
            return files.found.then_some(!files.open.is_empty());
        }

        let sub_path = format!("details/{}.yml", crate::naming::detail_sub_path(component));
        if open_file(&roots, &sub_path, channel).is_some() {
            return Some(true);
        }
        roots.iter().any(|root| root.join(&sub_path).is_file()).then_some(false)
    }

    /// The detail YAML of a component, its fields bound to the form state and
    /// the theme of the installation; empty when no screen shows it.
    pub fn detail(&self, component: &str) -> Value {
        let owner = crate::naming::owner_app(component);
        let sub_path = format!("details/{}.yml", crate::naming::detail_sub_path(component));
        let Some(path) = self.find(&sub_path, owner.as_deref(), Some(WEB)) else {
            if self.opens_on("detail", component, WEB, None) != Some(false) {
                tracing::warn!(component, "Config file not found: {sub_path}");
            }
            return Value::Object(Default::default());
        };
        let config = crate::naming::bound(parse(&path).unwrap_or_default());
        with_theme(with_safe_field_names(apply_overrides("detail", crate::naming::without_namespace(component), config)))
    }

    /// The detail YAML as written, bound but without overrides or theme.
    pub fn detail_raw(&self, component: &str) -> Value {
        let owner = crate::naming::owner_app(component);
        let sub_path = format!("details/{}.yml", crate::naming::detail_sub_path(component));
        self.find(&sub_path, owner.as_deref(), Some(WEB)).and_then(|path| parse(&path)).map(crate::naming::bound).unwrap_or_else(|| Value::Object(Default::default()))
    }

    /// The YAML of a page of sections (`pages/{name}.yml`).
    pub fn page(&self, component: &str) -> Value {
        let owner = crate::naming::owner_app(component);
        let sub_path = format!("pages/{}.yml", crate::naming::detail_sub_path(component));
        let Some(path) = self.find(&sub_path, owner.as_deref(), None) else {
            return Value::Object(Default::default());
        };
        let config = crate::naming::bound(parse(&path).unwrap_or_default());
        with_theme(with_safe_field_names(apply_overrides("page", crate::naming::without_namespace(component), config)))
    }

    /// The YAML of a settings page, bound like a detail, theme `settings`.
    pub fn settings(&self, component: &str) -> Value {
        let owner = crate::naming::owner_app(component);
        let sub_path = format!("settings/{}.yml", crate::naming::detail_sub_path(component));
        let Some(path) = self.find(&sub_path, owner.as_deref(), None) else {
            tracing::warn!(component, "Config file not found: {sub_path}");
            return Value::Object(Default::default());
        };
        let mut config = crate::naming::bound(with_safe_field_names(parse(&path).unwrap_or_default()));
        if let Some(map) = config.as_object_mut() {
            map.insert("theme".to_owned(), Value::String("settings".to_owned()));
        }
        config
    }

    /// The list YAML `lists/{name}.yml` (a `{list}--{view}` name is a view);
    /// empty when no screen shows it (PHP `getListConfig`).
    pub fn list(&self, name: &str) -> Value {
        let sub = crate::naming::bare_name(name);
        let owner = crate::naming::owner_app(name);
        let sub_path = format!("lists/{sub}.yml");
        let path = match self.find(&sub_path, owner.as_deref(), Some(WEB)) {
            Some(path) => Some(path),
            None if self.find(&sub_path, owner.as_deref(), None).is_some() => return Value::Object(Default::default()),
            None => sub.split_once("--").and_then(|(base, _)| self.find(&format!("lists/{base}.yml"), owner.as_deref(), Some(WEB))),
        };
        match path {
            Some(path) => apply_overrides("list", sub, parse(&path).unwrap_or_default()),
            None => {
                tracing::warn!(name, "Config file not found: {sub_path}");
                Value::Object(Default::default())
            }
        }
    }

    /// The views of a list on the screen, `default` first, by key and title
    /// (PHP `ResourceListResolver::views` over `getListViews`): the views of
    /// the app the person works in (or the first searched one).
    pub fn list_views(&self, component: &str) -> IndexMap<String, String> {
        let name = crate::naming::bare_name(component);
        let current = self.current_app.as_deref().map(str::to_lowercase);
        let mut apps: Vec<String> = current.iter().cloned().collect();
        for folder in &self.allowed {
            if Some(folder) != current.as_ref() {
                apps.push(folder.clone());
            }
        }
        let Some(plain) = current.or_else(|| apps.first().cloned()) else {
            return IndexMap::new();
        };

        let mut roots = vec![host_folder(&plain)];
        roots.extend(module_folders(&plain));
        let files = list_files(&roots, name, WEB);

        let mut views: Vec<(String, String)> = files
            .open
            .iter()
            .map(|(key, path)| {
                let title = parse(path).and_then(|config| config.get("title").and_then(Value::as_str).map(str::to_owned)).unwrap_or_else(|| key.clone());
                (key.clone(), title)
            })
            .collect();
        let default = views.iter().position(|(key, _)| key == "default").map(|index| views.remove(index));
        views.sort_by(|a, b| a.0.cmp(&b.0));

        default.into_iter().chain(views).collect()
    }
}

/// The roots a headless channel searches: the app of the call, then the owner.
pub fn channel_roots(app: Option<&str>, owner: Option<&str>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for folder in [app, owner].into_iter().flatten().filter(|folder| safe_folder(folder)) {
        let folder = folder.to_lowercase();
        roots.push(host_folder(&folder));
        roots.extend(module_folders(&folder));
    }
    let mut unique = Vec::new();
    for root in roots {
        if !unique.contains(&root) {
            unique.push(root);
        }
    }
    unique
}

/// The channels a screen YAML exists on (`screen` is the web channel).
pub fn channels_of(config: &Value) -> Vec<&'static str> {
    let named: Vec<&str> = match config.get("channels") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(name)) => vec![name.as_str()],
        _ => Vec::new(),
    };
    if named.is_empty() {
        return vec![WEB, API, MCP];
    }
    [("screen", WEB), ("api", API), ("mcp", MCP)].into_iter().filter(|(name, _)| named.contains(name)).map(|(_, channel)| channel).collect()
}

fn counts_on(path: &Path, channel: &str) -> bool {
    parse(path).is_none_or(|config| channels_of(&config).contains(&channel))
}

fn root_name(root: &Path) -> String {
    root.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned()
}

fn open_file(roots: &[PathBuf], sub_path: &str, channel: &str) -> Option<PathBuf> {
    let mut seen: Vec<String> = Vec::new();
    for root in roots {
        let path = root.join(sub_path);
        let name = root_name(root);
        if seen.contains(&name) || !path.is_file() {
            continue;
        }
        seen.push(name);
        if counts_on(&path, channel) {
            return Some(path);
        }
    }
    None
}

pub struct ListFiles {
    pub open: IndexMap<String, PathBuf>,
    pub found: bool,
    pub base: bool,
}

/// The files of a list and its views (`{name}--{view}.yml`) on a channel.
pub fn list_files(roots: &[PathBuf], name: &str, channel: &str) -> ListFiles {
    let mut open: IndexMap<String, PathBuf> = IndexMap::new();
    let mut seen: HashMap<String, Vec<String>> = HashMap::new();

    for root in roots {
        let lists = root.join("lists");
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        let base = lists.join(format!("{name}.yml"));
        if base.is_file() {
            files.push(("default".to_owned(), base));
        }
        if let Ok(entries) = std::fs::read_dir(&lists) {
            let mut variants: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
            variants.sort();
            for path in variants {
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                if path.extension().and_then(|ext| ext.to_str()) != Some("yml") {
                    continue;
                }
                let Some(rest) = stem.strip_prefix(&format!("{name}--")) else {
                    continue;
                };
                let key = rest.rsplit("--").next().unwrap_or(rest);
                if !key.is_empty() {
                    files.push((key.to_owned(), path));
                }
            }
        }

        let root_name = root_name(root);
        for (key, file) in files {
            let roots_seen = seen.entry(key.clone()).or_default();
            if roots_seen.contains(&root_name) {
                continue;
            }
            roots_seen.push(root_name.clone());
            if !open.contains_key(&key) && counts_on(&file, channel) {
                open.insert(key, file);
            }
        }
    }

    ListFiles { open, found: !seen.is_empty(), base: seen.contains_key("default") }
}

/// The views of a list on a headless channel, by key and title.
pub fn channel_list_views(component: &str, channel: &str, app: Option<&str>) -> IndexMap<String, String> {
    let owner = crate::naming::owner_app(component);
    let files = list_files(&channel_roots(app, owner.as_deref()), crate::naming::bare_name(component), channel);
    files
        .open
        .iter()
        .map(|(key, path)| {
            let title = parse(path).and_then(|config| config.get("title").and_then(Value::as_str).map(str::to_owned)).unwrap_or_else(|| key.clone());
            (key.clone(), title)
        })
        .collect()
}

/// The list YAML of a view on a headless channel.
pub fn channel_list(component: &str, channel: &str, app: Option<&str>, view: Option<&str>) -> Option<Value> {
    let view = view.filter(|view| !view.is_empty()).unwrap_or("default");
    let owner = crate::naming::owner_app(component);
    let files = list_files(&channel_roots(app, owner.as_deref()), crate::naming::bare_name(component), channel);
    let path = files.open.get(view).or_else(|| files.open.get("default"))?;
    let name = crate::naming::bare_name(component);
    let name = if view == "default" { name.to_owned() } else { format!("{name}--{view}") };
    Some(apply_overrides("list", &name, parse(path).unwrap_or_default()))
}

/// The detail YAML on a headless channel.
pub fn channel_detail(component: &str, channel: &str, app: Option<&str>) -> Value {
    let owner = crate::naming::owner_app(component);
    let sub_path = format!("details/{}.yml", crate::naming::detail_sub_path(component));
    open_file(&channel_roots(app, owner.as_deref()), &sub_path, channel)
        .and_then(|path| parse(&path))
        .map(|config| with_safe_field_names(apply_overrides("detail", crate::naming::without_namespace(component), crate::naming::bound(config))))
        .unwrap_or_else(|| Value::Object(Default::default()))
}

/// A hook changing a layout after it is read (PHP `noerd.layout-overrides`
/// binding): the plus module stores layouts an installation edited.
pub type LayoutOverride = fn(view_type: &str, component: &str, config: Value) -> Value;

static OVERRIDES: RwLock<Option<LayoutOverride>> = RwLock::new(None);

/// Bind the layout overrides (one binding, the last one wins).
pub fn bind_layout_overrides(hook: LayoutOverride) {
    *OVERRIDES.write().expect("layout overrides") = Some(hook);
}

fn apply_overrides(view_type: &str, component: &str, config: Value) -> Value {
    match *OVERRIDES.read().expect("layout overrides") {
        Some(hook) => hook(view_type, component, config),
        None => config,
    }
}

fn with_safe_field_names(mut config: Value) -> Value {
    if let Some(fields) = config.get("fields").and_then(Value::as_array) {
        let safe = crate::naming::without_unsafe_names(fields);
        config["fields"] = Value::Array(safe);
    }
    config
}

/// The form theme of the installation (`NOERD_THEME`, `default`).
pub fn current_theme() -> String {
    let theme = std::env::var("NOERD_THEME").unwrap_or_else(|_| "default".to_owned());
    crate::theme::get(Some(&theme)).name.to_owned()
}

fn with_theme(mut config: Value) -> Value {
    if let Some(map) = config.as_object_mut() {
        map.insert("theme".to_owned(), Value::String(current_theme()));
    }
    config
}

/// The navigation of the app $app: the host's `app-configs/{app}/navigation.yml`.
pub fn navigation(app: &str) -> Option<Value> {
    parse(&host_folder(app).join("navigation.yml"))
}

/// The quick menu of the installation (`app-configs/quick-menu.yml`).
pub fn quick_menu() -> Option<Value> {
    parse(&PathBuf::from(HOST).join("quick-menu.yml"))
}

/// The setup collection YAMLs (`setup/collections/*.yml`) by file name, the
/// project's copy before the module's.
pub fn collections() -> Vec<(String, Value)> {
    let mut found: Vec<(String, Value)> = Vec::new();
    let mut folders = vec![host_folder("setup")];
    folders.extend(module_folders("setup"));

    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder.join("collections")) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|ext| ext == "yml")).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned) else {
                continue;
            };
            if found.iter().any(|(known, _)| *known == name) {
                continue;
            }
            if let Some(config) = parse(&path) {
                found.push((name, config));
            }
        }
    }

    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The YAML of a component found anywhere (host app folders, then the
/// packages): for code that has no request scope.
pub fn component(kind: &str, component: &str, current_app: Option<&str>) -> Option<Value> {
    let (_, name) = split(component);
    let sub_path = format!("{kind}/{name}.yml");
    let mut scope = Scope::bare();
    scope.current_app = current_app.map(str::to_lowercase);
    scope.find(&sub_path, crate::naming::owner_app(component).as_deref(), None).and_then(|path| parse(&path))
}
