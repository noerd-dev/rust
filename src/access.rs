//! Who may do what (PHP `AccessHelper`): use an app, read, write, create or
//! delete the records of a model, run an action.
//!
//! A module gives a check a meaning by registering a gate
//! (`register_gate(OBJECT_READ, …)`, the plus module's roles do so). Without
//! a gate the profile of the membership decides: an administrator may do
//! everything, so may a member with no profile or a built-in one (`ADMIN`,
//! `USER`); a profile no gate knows allows nothing.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use laravel::db::{self, col};

pub const APP_GATE: &str = "noerd.access-app";
pub const OBJECT_READ: &str = "noerd.object-read";
pub const OBJECT_WRITE: &str = "noerd.object-write";
pub const OBJECT_CREATE: &str = "noerd.object-create";
pub const OBJECT_DELETE: &str = "noerd.object-delete";
pub const ACTION_GATE: &str = "noerd.action";

const BUILT_IN_PROFILES: [&str; 2] = ["ADMIN", "USER"];

/// The person a check is made for.
#[derive(Clone, Debug)]
pub struct Actor {
    pub id: i64,
    pub super_admin: bool,
}

/// A gate: whether the actor may do the ability with the subject (a model
/// class, an app name, an action key) in the tenant.
pub type Gate = Arc<dyn Fn(&Actor, i64, &str) -> crate::shell::BoxFuture<'static, laravel::Result<bool>> + Send + Sync>;

static GATES: LazyLock<RwLock<HashMap<&'static str, Gate>>> = LazyLock::new(Default::default);

/// Give the ability $ability a meaning (the last registration wins).
pub fn register_gate(ability: &'static str, gate: Gate) {
    GATES.write().expect("gates").insert(ability, gate);
}

fn gate(ability: &str) -> Option<Gate> {
    GATES.read().expect("gates").get(ability).cloned()
}

/// The profile of $actor's membership in $tenant_id; `None` without one.
pub async fn profile(user_id: i64, tenant_id: i64) -> laravel::Result<Option<String>> {
    let key: Option<Option<String>> = db::table("noerd_users_tenants")
        .filter(col("user_id").eq(user_id))
        .filter(col("tenant_id").eq(tenant_id))
        .value("profile_key")
        .await?;
    Ok(key.flatten())
}

/// Whether $actor is a member of $tenant_id (a super admin of every tenant).
pub async fn can_access_tenant(actor: &Actor, tenant_id: i64) -> laravel::Result<bool> {
    if actor.super_admin {
        return db::table("noerd_tenants").filter(col("id").eq(tenant_id)).exists().await;
    }
    db::table("noerd_users_tenants").filter(col("user_id").eq(actor.id)).filter(col("tenant_id").eq(tenant_id)).exists().await
}

/// Whether $actor administers $tenant_id (PHP `isAdmin`).
pub async fn is_admin(actor: &Actor, tenant_id: i64) -> laravel::Result<bool> {
    if actor.super_admin {
        return Ok(true);
    }
    Ok(profile(actor.id, tenant_id).await?.as_deref() == Some("ADMIN"))
}

async fn baseline(actor: &Actor, tenant_id: i64) -> laravel::Result<bool> {
    if is_admin(actor, tenant_id).await? {
        return Ok(true);
    }
    Ok(match profile(actor.id, tenant_id).await? {
        None => true,
        Some(key) if BUILT_IN_PROFILES.contains(&key.as_str()) => true,
        Some(key) => {
            tracing::warn!("The profile [{key}] is no built-in profile and no gate gives it a meaning: nothing is allowed.");
            false
        }
    })
}

/// Whether $actor passes the gate $ability for $subject in $tenant_id.
pub async fn allows(actor: &Actor, tenant_id: i64, ability: &str, subject: &str) -> laravel::Result<bool> {
    match gate(ability) {
        Some(gate) => gate(actor, tenant_id, subject).await,
        None => baseline(actor, tenant_id).await,
    }
}

/// Whether $actor may use the app $app in $tenant_id (the app gate, the profile otherwise).
pub async fn can_access_app(actor: &Actor, tenant_id: i64, app: &str) -> laravel::Result<bool> {
    let app = app.trim().to_uppercase();
    if app.is_empty() {
        return Ok(false);
    }
    allows(actor, tenant_id, APP_GATE, &app).await
}

/// Whether the tenant holds one of $apps and $actor may use it (PHP `canUseAppAs`).
pub async fn can_use_app(actor: &Actor, tenant_id: i64, apps: &[String]) -> laravel::Result<bool> {
    if !can_access_tenant(actor, tenant_id).await? {
        return Ok(false);
    }
    let assigned: Vec<String> = db::table("noerd_tenant_app")
        .join("noerd_apps", col("noerd_apps.id").eq(col("noerd_tenant_app.tenant_app_id")))
        .filter(col("noerd_tenant_app.tenant_id").eq(tenant_id))
        .pluck("noerd_apps.name")
        .await?;
    for app in apps {
        let app = app.trim().to_uppercase();
        if assigned.iter().any(|name| name.to_uppercase() == app) && can_access_app(actor, tenant_id, &app).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether $actor may do $ability (an object gate) with the model $model in $tenant_id.
pub async fn object(actor: &Actor, tenant_id: i64, ability: &str, model: &str) -> laravel::Result<bool> {
    if !can_access_tenant(actor, tenant_id).await? {
        return Ok(false);
    }
    allows(actor, tenant_id, ability, model).await
}

/// Whether $actor may run the action $key (no key: always).
pub async fn can_perform_action(actor: &Actor, tenant_id: i64, key: Option<&str>) -> laravel::Result<bool> {
    match key.filter(|key| !key.is_empty()) {
        None => Ok(true),
        Some(key) => {
            if !can_access_tenant(actor, tenant_id).await? {
                return Ok(false);
            }
            allows(actor, tenant_id, ACTION_GATE, key).await
        }
    }
}

/// Whether the signed-in person passes the gate $ability; without such a gate nobody does (PHP
/// `AccessHelper::canPassGate`).
pub async fn passes_gate(ctx: &crate::ctx::Ctx, ability: &str) -> laravel::Result<bool> {
    let (Some(user), Some(gate)) = (&ctx.user, gate(ability)) else {
        return Ok(false);
    };
    let actor = Actor { id: user.id, super_admin: user.super_admin };

    gate(&actor, ctx.tenant_id().unwrap_or_default(), "").await
}
