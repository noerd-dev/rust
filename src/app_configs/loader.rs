//! Where the YAML of a component lies and how it reads on a channel (PHP `StaticConfigHelper`).
//!
//! The project's copy `app-configs/{app}` counts whole, before the copies of the modules. A module adds its
//! `app-configs` folder with [`add_module_root`]; modules are searched in the order of their folder names, as PHP
//! scans `app-modules/*`. The navigation of an app is read from the project only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::SystemTime;

use serde_json::Value;

use super::{channels, naming, yaml};

static MODULE_ROOTS: LazyLock<RwLock<Vec<PathBuf>>> = LazyLock::new(Default::default);
static HOST_ROOT: LazyLock<RwLock<PathBuf>> = LazyLock::new(|| RwLock::new(PathBuf::from("app-configs")));
static CACHE: LazyLock<Mutex<HashMap<PathBuf, (Option<SystemTime>, u64, Value)>>> = LazyLock::new(Default::default);

/// Add a module's `app-configs` folder.
pub fn add_module_root(path: impl Into<PathBuf>) {
    let path = path.into();
    let mut roots = MODULE_ROOTS.write().expect("module roots");

    if !roots.contains(&path) {
        roots.push(path);
        roots.sort_by(|a, b| module_name(a).cmp(&module_name(b)));
    }
}

/// Point the project's `app-configs` folder elsewhere (tests).
pub fn set_host_root(path: impl Into<PathBuf>) {
    *HOST_ROOT.write().expect("host root") = path.into();
}

pub fn host_root() -> PathBuf {
    HOST_ROOT.read().expect("host root").clone()
}

/// The folder of the kind of screen: `lists`, `details`, …
pub fn folder_of(view_type: &str) -> &'static str {
    match view_type {
        "detail" => "details",
        "dialog" => "dialogs",
        "settings" => "settings",
        "custom" => "custom",
        "dashboard" => "dashboards",
        "collection" => "collections",
        _ => "lists",
    }
}

/// Where the YAMLs of an app lie: the project's copy first, then the modules'.
pub fn roots_of(app: &str) -> Vec<PathBuf> {
    if app.is_empty() || !app.chars().all(|char| char.is_ascii_alphanumeric() || char == '_' || char == '-') {
        return Vec::new();
    }

    let mut roots = vec![host_root().join(app)];
    roots.extend(
        MODULE_ROOTS
            .read()
            .expect("module roots")
            .iter()
            .map(|root| root.join(app))
            .filter(|path| path.is_dir()),
    );

    roots
}

/// The path of a list, detail, dialog, settings, custom or dashboard YAML of an app.
pub fn resolve_path(app: &str, view_type: &str, component: &str) -> Option<PathBuf> {
    let name = if view_type == "list" { naming::bare_name(component).to_owned() } else { naming::detail_sub_path(component) };
    let sub_path = format!("{}/{name}.yml", folder_of(view_type));

    roots_of(app).into_iter().map(|root| root.join(&sub_path)).find(|path| path.is_file())
}

/// The path of a component's YAML: the app its namespace names, else `current_app`.
pub fn path_of(view_type: &str, component: &str, current_app: Option<&str>) -> Option<PathBuf> {
    let app = folder_for(component, current_app)?;

    resolve_path(&app, view_type, component)
}

/// The files of a list by view key, the list itself as `default` and first, the others by key.
pub fn list_files(component: &str, app: Option<&str>, current_app: Option<&str>) -> Vec<(String, PathBuf)> {
    let Some(app) = app.map(str::to_owned).or_else(|| folder_for(component, current_app)) else {
        return Vec::new();
    };
    let name = naming::bare_name(naming::without_namespace(component).split("--").next().unwrap_or_default());
    let mut files: Vec<(String, PathBuf)> = Vec::new();

    for root in roots_of(&app) {
        let lists = root.join("lists");
        let default = lists.join(format!("{name}.yml"));
        if default.is_file() && !files.iter().any(|(key, _)| key == "default") {
            files.push(("default".into(), default));
        }

        let mut views: Vec<(String, PathBuf)> = std::fs::read_dir(&lists)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let file = entry.file_name().to_string_lossy().into_owned();
                let stem = file.strip_suffix(".yml")?;
                let rest = stem.strip_prefix(name)?.strip_prefix("--")?;
                let key = rest.rsplit("--").next().unwrap_or(rest).to_owned();
                Some((key, entry.path()))
            })
            .collect();
        views.sort();

        for (key, path) in views {
            if !key.is_empty() && !files.iter().any(|(known, _)| *known == key) {
                files.push((key, path));
            }
        }
    }

    files.sort_by(|(a, _), (b, _)| (a != "default").cmp(&(b != "default")).then_with(|| a.cmp(b)));

    files
}

/// The YAML of a list or of one of its views (`{list}--{view}`) on a channel; an empty map when it is missing or
/// closed on the channel.
pub fn list_config(component: &str, channel: &str, current_app: Option<&str>) -> Value {
    let files = list_files(component, None, current_app);
    let view = component.split_once("--").map_or("default", |(_, view)| view);
    let path = files
        .iter()
        .find(|(key, _)| key == view)
        .or_else(|| files.iter().find(|(key, _)| key == "default"))
        .map(|(_, path)| path.clone());

    match path {
        Some(path) if counts_on(&path, channel) => read_for(&path, channel),
        Some(_) => empty(),
        None => {
            tracing::warn!("Config file not found: lists/{}.yml", naming::bare_name(component));
            empty()
        }
    }
}

/// The detail YAML of a component on a channel.
pub fn detail_config(component: &str, channel: &str, current_app: Option<&str>) -> Value {
    form_config("detail", component, channel, current_app)
}

/// The dialog YAML of a dialog on a channel.
pub fn dialog_config(dialog: &str, channel: &str, current_app: Option<&str>) -> Value {
    form_config("dialog", dialog, channel, current_app)
}

/// The settings YAML of a settings page, with the theme `settings`.
pub fn settings_config(component: &str, current_app: Option<&str>) -> Value {
    let Some(path) = path_of("settings", component, current_app) else {
        tracing::warn!("Config file not found: settings/{}.yml", naming::detail_sub_path(component));
        return empty();
    };

    let mut config = parse_file(&path).unwrap_or_else(|_| empty());
    if let Some(object) = config.as_object_mut() {
        object.insert("theme".into(), "settings".into());
    }

    config
}

/// Whether a screen exists on a channel; `None` when there is no file at all.
pub fn opens_on(view_type: &str, component: &str, channel: &str, current_app: Option<&str>) -> Option<bool> {
    if view_type == "list" {
        let files = list_files(component, None, current_app);
        return (!files.is_empty()).then(|| files.iter().any(|(_, path)| counts_on(path, channel)));
    }

    path_of(view_type, component, current_app).map(|path| counts_on(&path, channel))
}

/// The navigation of an app as written (`blocks`), from the project's copy only.
pub fn navigation_blocks(app: &str) -> Option<Vec<Value>> {
    let path = host_root().join(app).join("navigation.yml");
    if !path.is_file() {
        return None;
    }

    match parse_file(&path).ok()?.get("blocks") {
        Some(Value::Array(blocks)) => Some(blocks.iter().filter(|block| block.is_object() || block.is_array()).cloned().collect()),
        _ => None,
    }
}

/// A YAML file at the root of the project's `app-configs` (`quick-menu.yml`, `dashboard-widgets.yml`).
pub fn root_file(name: &str) -> Value {
    let path = host_root().join(format!("{name}.yml"));

    if path.is_file() { parse_file(&path).unwrap_or_else(|_| empty()) } else { empty() }
}

/// Parse a YAML file once until it changes on disk.
pub fn parse_file(path: &Path) -> Result<Value, String> {
    let metadata = std::fs::metadata(path).ok();
    let modified = metadata.as_ref().and_then(|metadata| metadata.modified().ok());
    let size = metadata.as_ref().map_or(0, std::fs::Metadata::len);

    if let Some((cached_modified, cached_size, value)) = CACHE.lock().expect("yaml cache").get(path)
        && *cached_modified == modified
        && *cached_size == size
    {
        return Ok(value.clone());
    }

    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value = yaml::parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    CACHE.lock().expect("yaml cache").insert(path.to_owned(), (modified, size, value.clone()));

    Ok(value)
}

/// A file that cannot be parsed counts, so whoever reads it reports the mistake.
pub fn counts_on(path: &Path, channel: &str) -> bool {
    match parse_file(path) {
        Ok(config) => channels::of(&config, &path.display().to_string()).is_ok_and(|names| names.contains(&channel)),
        Err(_) => true,
    }
}

/// The app folder a component reads: the one its namespace names, else the selected app.
pub fn folder_for(component: &str, current_app: Option<&str>) -> Option<String> {
    naming::owner_app(component).or_else(|| current_app.map(str::to_lowercase))
}

fn form_config(view_type: &str, component: &str, channel: &str, current_app: Option<&str>) -> Value {
    let Some(path) = path_of(view_type, component, current_app) else {
        tracing::warn!("Config file not found: {}/{}.yml", folder_of(view_type), naming::detail_sub_path(component));
        return empty();
    };

    if counts_on(&path, channel) { read_for(&path, channel) } else { empty() }
}

fn read_for(path: &Path, channel: &str) -> Value {
    channels::narrow(parse_file(path).unwrap_or_else(|_| empty()), channel)
}

fn module_name(root: &Path) -> String {
    root.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn empty() -> Value {
    Value::Object(serde_json::Map::new())
}
