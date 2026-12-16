//! Who may open a screen, by the `apps:` and `access:` of its YAML (PHP `ScreenAccessService`, `ResourceRoutes::opens`).

use laravel::db::{self, col};

use crate::access::Actor;
use crate::app_configs::access::{self as yaml_access, ScreenAccess};
use crate::app_configs::{channels, loader, naming};
use crate::ctx::Ctx;
use crate::routes::{self, Screen, ScreenKind};

const LIST_PAGES: [&str; 4] = ["index", "export", "bulk", "reorder"];
const DETAIL_PAGES: [&str; 7] = ["create", "store", "show", "edit", "update", "destroy", "changed"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Missing,
    NotMember,
    NotAdmin,
    AppNotAssigned,
    AppAccessDenied,
}

impl Verdict {
    pub fn allowed(self) -> bool {
        self == Self::Allowed
    }
}

/// The path of a component's YAML, read in the app its namespace names.
pub fn path_of(view_type: &str, component: Option<&str>) -> Option<std::path::PathBuf> {
    let component = component?;
    let owner = naming::owner_app(component)?;

    loader::resolve_path(&owner, view_type, component)
}

/// The rule of a YAML; `None` when it is missing or names no valid rule.
pub fn rule_of(view_type: &str, component: Option<&str>) -> Option<ScreenAccess> {
    let path = path_of(view_type, component)?;

    ScreenAccess::of(&loader::parse_file(&path).ok()?)
}

/// The rule of a resource screen: its own YAML first, the other one when it has none.
pub fn resource_rule(screen: &Screen, list: bool) -> Option<ScreenAccess> {
    let list_yaml = ("list", screen.list_yaml.as_deref());
    let detail_yaml = ("detail", screen.detail_yaml.as_deref());
    let order = if list { [list_yaml, detail_yaml] } else { [detail_yaml, list_yaml] };

    order
        .into_iter()
        .find(|(view_type, component)| path_of(view_type, *component).is_some())
        .and_then(|(view_type, component)| rule_of(view_type, component))
}

pub fn rules_of(screen: &Screen) -> Vec<Option<ScreenAccess>> {
    match screen.kind {
        ScreenKind::List | ScreenKind::Detail if screen.of_resource() => vec![resource_rule(screen, screen.kind == ScreenKind::List)],
        kind => vec![rule_of(kind.as_str(), component_of(screen))],
    }
}

/// The YAML a screen names its rule in.
pub fn component_of(screen: &Screen) -> Option<&str> {
    if screen.of_resource() {
        return screen.list_yaml.as_deref().or(screen.detail_yaml.as_deref());
    }

    screen.component.as_deref()
}

/// The app folder a screen belongs to (the namespace of its YAML).
pub fn owner_app_of(screen: &Screen) -> Option<String> {
    component_of(screen).and_then(naming::owner_app)
}

pub async fn verdict(ctx: &Ctx, rule: Option<&ScreenAccess>, tenant_id: Option<i64>) -> laravel::Result<Verdict> {
    let Some(rule) = rule else {
        return Ok(Verdict::Missing);
    };
    let (Some(user), Some(tenant_id)) = (&ctx.user, tenant_id) else {
        return Ok(Verdict::NotMember);
    };
    if !ctx.can_access_tenant(tenant_id).await? {
        return Ok(Verdict::NotMember);
    }

    let actor = Actor { id: user.id, super_admin: user.super_admin };
    if rule.admin && !crate::access::is_admin(&actor, tenant_id).await? {
        return Ok(Verdict::NotAdmin);
    }
    if rule.apps.is_empty() {
        return Ok(Verdict::Allowed);
    }

    let assigned: Vec<String> = db::table("noerd_tenant_app")
        .join("noerd_apps", col("noerd_apps.id").eq(col("noerd_tenant_app.tenant_app_id")))
        .filter(col("noerd_tenant_app.tenant_id").eq(tenant_id))
        .pluck("noerd_apps.name")
        .await?;
    if !rule.apps.iter().any(|app| assigned.iter().any(|name| name.to_uppercase() == *app)) {
        return Ok(Verdict::AppNotAssigned);
    }

    Ok(if crate::access::can_use_app(&actor, tenant_id, &rule.apps).await? { Verdict::Allowed } else { Verdict::AppAccessDenied })
}

/// The first verdict that refuses, `Allowed` when none does; no rule at all is a missing rule.
pub async fn verdict_of_all(ctx: &Ctx, rules: &[Option<ScreenAccess>], tenant_id: Option<i64>) -> laravel::Result<Verdict> {
    if rules.is_empty() {
        return verdict(ctx, None, tenant_id).await;
    }

    for rule in rules {
        let verdict = verdict(ctx, rule.as_ref(), tenant_id).await?;
        if !verdict.allowed() {
            return Ok(verdict);
        }
    }

    Ok(Verdict::Allowed)
}

/// Whether the person may open the route `name`: its screen's rule, else what its middleware asks.
pub async fn allows_route(ctx: &Ctx, name: &str) -> laravel::Result<bool> {
    let Some(route) = routes::find(name) else {
        return Ok(true);
    };

    if let Some(screen) = &route.screen {
        return Ok(verdict_of_all(ctx, &rules_of(screen), ctx.tenant_id()).await?.allowed());
    }

    for guard in &route.guards {
        match guard {
            routes::Guard::AppAccess(apps) => {
                if !crate::shell::can_use_app(ctx, apps).await? {
                    return Ok(false);
                }
            }
            routes::Guard::Setup => {
                if !ctx.is_admin().await? {
                    return Ok(false);
                }
            }
        }
    }

    Ok(true)
}

/// Whether the route `name` leads to a screen that exists on the screen channel (PHP `ResourceRoutes::opens`).
pub fn opens(name: &str) -> bool {
    let Some(screen) = routes::find(name).and_then(|route| route.screen) else {
        return true;
    };

    if !screen.of_resource() {
        return opens_on_screen(&screen);
    }

    let is_list = LIST_PAGES.contains(&screen.page.as_str());
    if !is_list && !DETAIL_PAGES.contains(&screen.page.as_str()) {
        return true;
    }

    let (view_type, component) = if is_list { ("list", screen.list_yaml.as_deref()) } else { ("detail", screen.detail_yaml.as_deref()) };

    component.and_then(|component| loader::opens_on(view_type, component, channels::SCREEN, None)) != Some(false)
}

/// Whether a screen of another kind than a resource's exists on the screen channel.
pub fn opens_on_screen(screen: &Screen) -> bool {
    if screen.of_resource() {
        let (view_type, component) =
            if screen.kind == ScreenKind::List { ("list", screen.list_yaml.as_deref()) } else { ("detail", screen.detail_yaml.as_deref()) };
        return component.and_then(|component| loader::opens_on(view_type, component, channels::SCREEN, None)) != Some(false);
    }

    let Some(path) = path_of(screen.kind.as_str(), screen.component.as_deref()) else {
        return false;
    };

    loader::parse_file(&path)
        .ok()
        .and_then(|config| channels::of(&config, &path.display().to_string()).ok())
        .is_some_and(|names| names.contains(&channels::SCREEN))
}

/// Whether a YAML names who may use it at all (`apps:` or `access:`).
pub fn names_rule(view_type: &str, component: &str) -> bool {
    path_of(view_type, Some(component))
        .and_then(|path| loader::parse_file(&path).ok())
        .is_some_and(|config| yaml_access::named_in(&config))
}
