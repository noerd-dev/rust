//! What modules contribute to the platform (PHP `ShellRegistry`,
//! `ProfileRegistryService`, `ActionPermissionRegistryService`,
//! `DynamicNavigationRegistryService`, `DemoSeederRegistryService`,
//! `TenantDeletionService::registerBlocker`). Register in a service
//! provider's `register`; everything here lives for the process.
//!
//! A shell contribution gets the [`Ctx`] of the request and answers its props,
//! `None` to stay away. A contribution that fails is reported and left out,
//! never failing the page.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::Value;

use crate::ctx::Ctx;
use crate::models::{NoerdTenant, NoerdUser, Profile};
use crate::shell::BoxFuture;

type Props = Arc<dyn Fn(Ctx) -> BoxFuture<'static, laravel::Result<Option<Value>>> + Send + Sync>;

fn props<F, Fut>(props: F) -> Props
where
    F: Fn(Ctx) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
{
    Arc::new(move |ctx| Box::pin(props(ctx)))
}

#[derive(Clone)]
struct Entry {
    key: String,
    props: Props,
    apps: Vec<String>,
    sort: i64,
}

/// The tenant-creation link of the shell's tenant switcher.
type TenantCreation = Arc<dyn Fn(Ctx, NoerdUser) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync>;

#[derive(Default)]
struct Shell {
    quick_menu: Vec<Entry>,
    top_bar: Vec<Entry>,
    login: Vec<Entry>,
    dashboard_widgets: Vec<Entry>,
    header_tools: Vec<Entry>,
    tenant_creation: Option<TenantCreation>,
}

static SHELL: LazyLock<RwLock<Shell>> = LazyLock::new(Default::default);

fn upsert(entries: &mut Vec<Entry>, entry: Entry) {
    match entries.iter_mut().find(|known| known.key == entry.key) {
        Some(known) => *known = entry,
        None => entries.push(entry),
    }
}

/// The shell's contributions (PHP `ShellRegistry`).
pub mod shell {
    use super::*;

    /// A quick-menu entry `key` (shown where `app-configs/quick-menu.yml`
    /// lists it), only while the tenant uses one of `apps`.
    pub fn quick_menu<F, Fut>(key: &str, apps: &[&str], callback: F)
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
    {
        let entry = Entry { key: key.to_owned(), props: props(callback), apps: apps.iter().map(|app| (*app).to_owned()).collect(), sort: 0 };
        upsert(&mut SHELL.write().expect("shell registry").quick_menu, entry);
    }

    pub fn has_quick_menu(key: &str) -> bool {
        SHELL.read().expect("shell registry").quick_menu.iter().any(|entry| entry.key == key)
    }

    /// The props of the quick-menu entry `key`, `None` to leave it out.
    pub async fn quick_menu_props(ctx: &Ctx, key: &str) -> laravel::Result<Option<Value>> {
        let entry = SHELL.read().expect("shell registry").quick_menu.iter().find(|entry| entry.key == key).cloned();
        let Some(entry) = entry else {
            return Ok(None);
        };
        if !entry.apps.is_empty() && !crate::shell::can_use_app(ctx, &entry.apps).await? {
            return Ok(None);
        }

        Ok(guarded((entry.props)(ctx.clone()).await))
    }

    /// An element of the shell's top bar (a notification bell), by `sort`.
    pub fn top_bar<F, Fut>(key: &str, apps: &[&str], sort: i64, callback: F)
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
    {
        let entry = Entry { key: key.to_owned(), props: props(callback), apps: apps.iter().map(|app| (*app).to_owned()).collect(), sort };
        upsert(&mut SHELL.write().expect("shell registry").top_bar, entry);
    }

    /// The top-bar entries the request shows: `[{key, props}]`.
    pub async fn top_bar_entries(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
        let entries = sorted(SHELL.read().expect("shell registry").top_bar.clone());
        let mut shown = Vec::new();
        for entry in entries {
            if !entry.apps.is_empty() && !crate::shell::can_use_app(ctx, &entry.apps).await? {
                continue;
            }
            if let Some(props) = guarded((entry.props)(ctx.clone()).await) {
                shown.push(serde_json::json!({ "key": entry.key, "props": props }));
            }
        }
        Ok(shown)
    }

    /// A further way in on the login page (a single sign-on button), by `sort`.
    pub fn login<F, Fut>(key: &str, sort: i64, callback: F)
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
    {
        let entry = Entry { key: key.to_owned(), props: props(callback), apps: Vec::new(), sort };
        upsert(&mut SHELL.write().expect("shell registry").login, entry);
    }

    /// The login entries: `[{key, props}]`.
    pub async fn login_entries(ctx: &Ctx) -> Vec<Value> {
        let entries = sorted(SHELL.read().expect("shell registry").login.clone());
        let mut shown = Vec::new();
        for entry in entries {
            if let Some(props) = guarded((entry.props)(ctx.clone()).await) {
                shown.push(serde_json::json!({ "key": entry.key, "props": props }));
            }
        }
        shown
    }

    /// The props of the dashboard widget `element` (named in
    /// `app-configs/dashboard-widgets.yml`).
    pub fn dashboard_widget<F, Fut>(element: &str, apps: &[&str], callback: F)
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
    {
        let entry = Entry { key: element.to_owned(), props: props(callback), apps: apps.iter().map(|app| (*app).to_owned()).collect(), sort: 0 };
        upsert(&mut SHELL.write().expect("shell registry").dashboard_widgets, entry);
    }

    /// The props of the widget `element`: `[]` for an element nobody
    /// registered, `None` to leave it out.
    pub async fn dashboard_widget_props(ctx: &Ctx, element: &str) -> laravel::Result<Option<Value>> {
        let entry = SHELL.read().expect("shell registry").dashboard_widgets.iter().find(|entry| entry.key == element).cloned();
        let Some(entry) = entry else {
            return Ok(Some(Value::Array(Vec::new())));
        };
        if !entry.apps.is_empty() && !crate::shell::can_use_app(ctx, &entry.apps).await? {
            return Ok(None);
        }

        Ok(guarded((entry.props)(ctx.clone()).await))
    }

    /// A tool of the header of a list or detail: the callback answers
    /// `{label, icon, url, modal}` or `None`.
    pub fn header_tool<F, Fut>(key: &str, sort: i64, callback: F)
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Value>>> + Send + 'static,
    {
        let entry = Entry { key: key.to_owned(), props: props(callback), apps: Vec::new(), sort };
        upsert(&mut SHELL.write().expect("shell registry").header_tools, entry);
    }

    /// The header tools of the request: `[{key, label, icon, link}]`.
    pub async fn header_tools(ctx: &Ctx) -> Vec<Value> {
        let entries = sorted(SHELL.read().expect("shell registry").header_tools.clone());
        let mut shown = Vec::new();
        for entry in entries {
            let Some(tool) = guarded((entry.props)(ctx.clone()).await) else {
                continue;
            };
            let Some(url) = tool.get("url").and_then(Value::as_str).filter(|url| !url.is_empty()) else {
                continue;
            };
            shown.push(serde_json::json!({
                "key": entry.key,
                "label": tool.get("label").map(crate::routes::scalar).unwrap_or_default(),
                "icon": tool.get("icon").and_then(Value::as_str),
                "link": { "url": url, "modal": tool.get("modal").and_then(Value::as_bool).unwrap_or(true), "newTab": false },
            }));
        }
        shown
    }

    /// Where the tenant switcher's "New tenant" leads (a module's page).
    pub fn tenant_creation<F, Fut>(callback: F)
    where
        F: Fn(Ctx, NoerdUser) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<String>>> + Send + 'static,
    {
        let callback: TenantCreation = Arc::new(move |ctx, user| Box::pin(callback(ctx, user)));
        SHELL.write().expect("shell registry").tenant_creation = Some(callback);
    }

    pub fn has_tenant_creation() -> bool {
        SHELL.read().expect("shell registry").tenant_creation.is_some()
    }

    pub async fn tenant_creation_url(ctx: &Ctx, user: &NoerdUser) -> Option<String> {
        let callback = SHELL.read().expect("shell registry").tenant_creation.clone()?;
        match callback(ctx.clone(), user.clone()).await {
            Ok(url) => url.filter(|url| !url.is_empty()),
            Err(error) => {
                laravel::report(error);
                None
            }
        }
    }

    fn sorted(mut entries: Vec<Entry>) -> Vec<Entry> {
        entries.sort_by_key(|entry| entry.sort);
        entries
    }

    fn guarded(result: laravel::Result<Option<Value>>) -> Option<Value> {
        result.unwrap_or_else(|error| {
            laravel::report(error);
            None
        })
    }
}

/// The profiles a membership may hold (PHP `ProfileRegistryService`): the
/// built-in `ADMIN` / `USER` and what modules add (`READ_ONLY`).
pub struct Profiles {
    added: Vec<(String, String)>,
}

static PROFILES: LazyLock<RwLock<Vec<(String, String)>>> = LazyLock::new(Default::default);

/// Add the profile `key` with the English label `label` (translated when shown).
pub fn register_profile(key: &str, label: &str) {
    let mut profiles = PROFILES.write().expect("profiles");
    match profiles.iter_mut().find(|(known, _)| known == key) {
        Some(known) => known.1 = label.to_owned(),
        None => profiles.push((key.to_owned(), label.to_owned())),
    }
}

pub fn profiles() -> Profiles {
    Profiles { added: PROFILES.read().expect("profiles").clone() }
}

impl Profiles {
    /// Key and English label of every profile, the built-ins first.
    pub fn all(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = Profile::ALL.iter().map(|profile| (profile.key().to_owned(), profile.label().to_owned())).collect();
        for (key, label) in &self.added {
            match all.iter_mut().find(|(known, _)| known == key) {
                Some(known) => known.1 = label.clone(),
                None => all.push((key.clone(), label.clone())),
            }
        }
        all
    }

    pub fn has(&self, key: &str) -> bool {
        self.all().iter().any(|(known, _)| known == key)
    }

    /// The label of `key` in `locale`.
    pub fn label(&self, key: &str, locale: &str) -> Option<String> {
        self.all().into_iter().find(|(known, _)| known == key).map(|(_, label)| crate::i18n::translate(locale, &label))
    }
}

static ACTIONS: LazyLock<RwLock<BTreeMap<String, String>>> = LazyLock::new(Default::default);

/// Name an action a profile may be allowed (PHP `ActionPermissionRegistryService`).
///
/// # Panics
///
/// Panics for a key that is not snake case (`[a-z0-9_]`).
pub fn register_action_permission(key: &str, label: &str) {
    assert!(
        !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
        "Action permission key [{key}] must be snake_case ([a-z0-9_])."
    );
    ACTIONS.write().expect("action permissions").insert(key.to_owned(), label.to_owned());
}

/// Every action permission by key (sorted) with its label.
pub fn action_permissions() -> BTreeMap<String, String> {
    ACTIONS.read().expect("action permissions").clone()
}

type Items = Arc<dyn Fn(Ctx) -> BoxFuture<'static, laravel::Result<Vec<Value>>> + Send + Sync>;

static DYNAMIC_NAVIGATION: LazyLock<RwLock<Vec<(String, Items)>>> = LazyLock::new(Default::default);

/// A provider of the entries of a navigation block with `dynamic: {kind}`
/// (PHP `DynamicNavigationRegistryService`). Each entry carries a `key` the
/// block's `only:` may name.
pub fn register_dynamic_navigation<F, Fut>(kind: &str, items: F)
where
    F: Fn(Ctx) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Vec<Value>>> + Send + 'static,
{
    let items: Items = Arc::new(move |ctx| Box::pin(items(ctx)));
    let mut providers = DYNAMIC_NAVIGATION.write().expect("dynamic navigation");
    providers.retain(|(known, _)| known != kind);
    providers.push((kind.to_owned(), items));
}

/// The entries of the provider `kind`, `None` without a provider.
pub async fn dynamic_navigation(ctx: &Ctx, kind: &str) -> laravel::Result<Option<Vec<Value>>> {
    let provider = DYNAMIC_NAVIGATION.read().expect("dynamic navigation").iter().find(|(known, _)| known == kind).map(|(_, items)| items.clone());
    match provider {
        Some(items) => Ok(Some(items(ctx.clone()).await?)),
        None => Ok(None),
    }
}

/// A demo seeder of a module: it fills one tenant (or all) with sample records.
pub type DemoSeeder = Arc<dyn Fn() -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;

struct SeederGroup {
    package: String,
    seeders: Vec<(String, DemoSeeder)>,
    requires: Vec<String>,
}

static DEMO_SEEDERS: LazyLock<RwLock<Vec<SeederGroup>>> = LazyLock::new(Default::default);

/// Add the demo seeders of `package` (PHP `DemoSeederRegistryService::add`),
/// run after the packages it `requires`. A seeder is named so a second
/// registration of it is ignored.
pub fn add_demo_seeders(package: &str, seeders: Vec<(&str, DemoSeeder)>, requires: &[&str]) {
    let mut groups = DEMO_SEEDERS.write().expect("demo seeders");
    let index = match groups.iter().position(|group| group.package == package) {
        Some(index) => index,
        None => {
            groups.push(SeederGroup { package: package.to_owned(), seeders: Vec::new(), requires: Vec::new() });
            groups.len() - 1
        }
    };
    let group = &mut groups[index];
    for (name, seeder) in seeders {
        if !group.seeders.iter().any(|(known, _)| known == name) {
            group.seeders.push((name.to_owned(), seeder));
        }
    }
    for required in requires {
        if !group.requires.iter().any(|known| known == required) {
            group.requires.push((*required).to_owned());
        }
    }
}

/// Every demo seeder, a package after the packages it requires.
pub fn demo_seeders() -> Vec<(String, DemoSeeder)> {
    let groups = DEMO_SEEDERS.read().expect("demo seeders");
    let mut ordered: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();

    fn visit(package: &str, groups: &[SeederGroup], ordered: &mut Vec<String>, visiting: &mut Vec<String>) {
        if ordered.iter().any(|known| known == package) || visiting.iter().any(|known| known == package) {
            return;
        }
        let Some(group) = groups.iter().find(|group| group.package == package) else {
            return;
        };
        visiting.push(package.to_owned());
        for required in &group.requires {
            visit(required, groups, ordered, visiting);
        }
        ordered.push(package.to_owned());
    }

    for group in groups.iter() {
        visit(&group.package, &groups, &mut ordered, &mut visiting);
    }

    ordered
        .iter()
        .filter_map(|package| groups.iter().find(|group| group.package == *package))
        .flat_map(|group| group.seeders.iter().map(|(name, seeder)| (name.clone(), seeder.clone())))
        .collect()
}

type Blocker = Arc<dyn Fn(NoerdTenant) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync>;

static DELETION_BLOCKERS: LazyLock<RwLock<Vec<Blocker>>> = LazyLock::new(Default::default);

/// A reason a tenant may not be deleted (PHP `TenantDeletionService::registerBlocker`):
/// the callback answers the reason, `None` to allow it.
pub fn register_tenant_deletion_blocker<F, Fut>(blocker: F)
where
    F: Fn(NoerdTenant) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Option<String>>> + Send + 'static,
{
    let blocker: Blocker = Arc::new(move |tenant| Box::pin(blocker(tenant)));
    DELETION_BLOCKERS.write().expect("deletion blockers").push(blocker);
}

pub(crate) fn tenant_deletion_blockers() -> Vec<Blocker> {
    DELETION_BLOCKERS.read().expect("deletion blockers").clone()
}
