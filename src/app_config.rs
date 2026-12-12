//! The YAML app configs (`app-configs/{app}/…`): navigation, lists, details,
//! settings pages and resources.
//!
//! A package ships its configs in its own `app-configs` folder; the host's
//! `app-configs` folder wins over them, file by file. The app the session
//! works in is searched first (PHP `StaticConfigHelper::findConfigPath`).

use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};

use serde_json::Value;

const HOST: &str = "app-configs";

static PACKAGE_ROOTS: LazyLock<RwLock<Vec<PathBuf>>> = LazyLock::new(Default::default);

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

/// A YAML file as JSON, `None` when it is missing or broken.
pub fn parse(path: &std::path::Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;

    match serde_yaml::from_str::<Value>(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "Invalid noerd app config");
            None
        }
    }
}

/// `customer::customers-list` → (`customer`, `customers-list`).
pub fn split(component: &str) -> (&str, &str) {
    component.split_once("::").unwrap_or(("noerd", component))
}

/// The folders searched for a config of the app $app: the host's first.
fn folders(app: &str) -> Vec<PathBuf> {
    let app = app.to_lowercase();
    let mut folders = vec![PathBuf::from(HOST).join(&app)];
    folders.extend(package_roots().into_iter().map(|root| root.join(&app)));
    folders
}

/// Every app folder of the host and the packages, by name.
fn app_names() -> Vec<String> {
    let mut names = Vec::new();

    for root in std::iter::once(PathBuf::from(HOST)).chain(package_roots()) {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut found: Vec<String> = entries.flatten().filter(|entry| entry.path().is_dir()).filter_map(|entry| entry.file_name().to_str().map(str::to_owned)).collect();
        found.sort();
        for name in found {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }

    names
}

/// The config `{kind}/{name}.yml` of the component $component: the app the
/// session works in first, then the app the component names, then every app.
pub fn component(kind: &str, component: &str, current_app: Option<&str>) -> Option<Value> {
    let (app, name) = split(component);
    let sub_path = format!("{kind}/{name}.yml");

    let mut apps: Vec<String> = Vec::new();
    if let Some(current) = current_app {
        apps.push(current.to_lowercase());
    }
    apps.push(app.to_lowercase());
    apps.extend(app_names());

    let mut seen = Vec::new();
    for app in apps {
        if seen.contains(&app) {
            continue;
        }
        seen.push(app.clone());

        for folder in folders(&app) {
            let path = folder.join(&sub_path);
            if path.is_file() {
                return parse(&path);
            }
        }
    }

    None
}

pub fn list(component: &str, current_app: Option<&str>) -> Option<Value> {
    self::component("lists", component, current_app)
}

pub fn detail(component: &str, current_app: Option<&str>) -> Option<Value> {
    self::component("details", component, current_app)
}

pub fn settings(component: &str, current_app: Option<&str>) -> Option<Value> {
    let mut config = self::component("settings", component, current_app)?;
    if let Some(map) = config.as_object_mut() {
        map.insert("theme".to_owned(), Value::String("settings".to_owned()));
    }
    Some(config)
}

pub fn resource(key: &str) -> Option<Value> {
    app_names().into_iter().find_map(|app| {
        folders(&app).into_iter().map(|folder| folder.join("resources").join(format!("{key}.yml"))).find(|path| path.is_file()).and_then(|path| parse(&path))
    })
}

/// The navigation of the app $app: the host's `app-configs/{app}/navigation.yml`.
pub fn navigation(app: &str) -> Option<Value> {
    parse(&PathBuf::from(HOST).join(app.to_lowercase()).join("navigation.yml"))
}

/// The quick menu of the installation (`app-configs/quick-menu.yml`).
pub fn quick_menu() -> Option<Value> {
    parse(&PathBuf::from(HOST).join("quick-menu.yml"))
}

/// The setup collection YAMLs (`setup/collections/*.yml`) by file name.
pub fn collections() -> Vec<(String, Value)> {
    let mut found: Vec<(String, Value)> = Vec::new();

    for folder in folders("setup") {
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

    found
}

/// The views of the list $component (PHP `getListViews`): `default` and every
/// `{name}--{view}.yml` beside it, by key and title. Views of an app other
/// than the current one carry the app in their key (`customer::companies`).
pub fn list_views(component: &str, current_app: Option<&str>, allowed_apps: &[String]) -> Vec<(String, String)> {
    let (_, name) = split(component);
    let current = current_app.map(str::to_lowercase);

    let mut apps: Vec<String> = current.iter().cloned().collect();
    for app in allowed_apps {
        let app = app.to_lowercase();
        if Some(&app) != current.as_ref() && !apps.contains(&app) {
            apps.push(app);
        }
    }
    let plain = current.clone().or_else(|| apps.first().cloned());

    let mut views: Vec<(String, String)> = Vec::new();
    for app in apps {
        let mut paths: Vec<(String, PathBuf)> = Vec::new();

        for folder in folders(&app) {
            let lists = folder.join("lists");
            let base = lists.join(format!("{name}.yml"));
            if !paths.iter().any(|(key, _)| key == "default") && base.is_file() {
                paths.push(("default".to_owned(), base));
            }

            let Ok(entries) = std::fs::read_dir(&lists) else {
                continue;
            };
            let mut variants: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
            variants.sort();
            for path in variants {
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                let Some(key) = stem.strip_prefix(&format!("{name}--")) else {
                    continue;
                };
                if key.is_empty() || paths.iter().any(|(known, _)| known == key) {
                    continue;
                }
                paths.push((key.to_owned(), path));
            }
        }

        for (key, path) in paths {
            let title = parse(&path).and_then(|config| config.get("title").and_then(Value::as_str).map(str::to_owned)).unwrap_or_else(|| key.clone());
            let key = if Some(&app) == plain.as_ref() { key } else { format!("{app}::{key}") };
            if !views.iter().any(|(known, _)| *known == key) {
                views.push((key, title));
            }
        }
    }

    views
}
