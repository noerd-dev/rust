//! The YAML app configs (`app-configs/{app}/…`): navigation, lists, details.
//!
//! A package ships its configs in its own `app-configs` folder; the host
//! application's `app-configs` folder wins over them, file by file.

use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};

use serde_json::Value;

static ROOTS: LazyLock<RwLock<Vec<PathBuf>>> = LazyLock::new(|| RwLock::new(vec![PathBuf::from("app-configs")]));

/// Add a package's `app-configs` folder (searched after the host's).
pub fn add_root(path: impl Into<PathBuf>) {
    let path = path.into();
    let mut roots = ROOTS.write().expect("app config roots");

    if !roots.contains(&path) {
        roots.push(path);
    }
}

/// The config `{app}/{sub_path}` (`customer/lists/customers-list.yml`), as JSON.
pub fn load(app: &str, sub_path: &str) -> Option<Value> {
    let roots = ROOTS.read().expect("app config roots").clone();

    roots.iter().find_map(|root| {
        let path = root.join(app.to_lowercase()).join(sub_path);
        let text = std::fs::read_to_string(&path).ok()?;

        match serde_yaml::from_str::<Value>(&text) {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "Invalid noerd app config");
                None
            }
        }
    })
}

/// The config `{kind}/{name}.yml` of a namespaced component: the app the
/// namespace names first, then every app (`noerd::tenant-detail` lives in
/// the `setup` app).
fn component(kind: &str, component: &str) -> Value {
    let (app, name) = split(component);
    let sub_path = format!("{kind}/{name}.yml");

    if let Some(config) = load(app, &sub_path) {
        return config;
    }

    let roots = ROOTS.read().expect("app config roots").clone();
    for root in roots {
        let Ok(apps) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut apps: Vec<_> = apps.flatten().map(|entry| entry.path()).filter(|path| path.join(&sub_path).is_file()).collect();
        apps.sort();
        if let Some(found) = apps.first().and_then(|dir| dir.file_name()).and_then(|name| name.to_str()).and_then(|app| load(app, &sub_path)) {
            return found;
        }
    }

    Value::Null
}

/// A list config of a namespaced component: `customer::customers-list`.
pub fn list(name: &str) -> Value {
    component("lists", name)
}

/// A detail config of a namespaced component: `customer::customer-detail`.
pub fn detail(name: &str) -> Value {
    component("details", name)
}

/// A page config (`pages/{name}.yml`): `crm::account-page`.
pub fn page(name: &str) -> Value {
    component("pages", name)
}

/// A settings page config (`settings/{name}.yml`): `crm::crm-settings-page`.
pub fn settings(name: &str) -> Value {
    component("settings", name)
}

pub fn navigation(app: &str) -> Value {
    load(app, "navigation.yml").unwrap_or(Value::Null)
}

/// `customer::customers-list` → (`customer`, `customers-list`).
pub fn split(component: &str) -> (&str, &str) {
    component.split_once("::").unwrap_or(("noerd", component))
}

/// A resource definition (`resources/{key}.yml`): `crm_account`.
pub fn resource(key: &str) -> Value {
    component("resources", key)
}

/// The `app-configs` folders, the host's first.
pub fn roots() -> Vec<PathBuf> {
    ROOTS.read().expect("app config roots").clone()
}
