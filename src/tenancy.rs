//! The tenant a request or a job works in (PHP `TenantHelper`,
//! `TenantContextService`, `Tenancy`).
//!
//! A request keeps the selected tenant and app in its session
//! (`noerd.selected_tenant_id`, `noerd.selected_app`); code without a
//! request — a job, a listener, a command — runs in an explicit context with
//! [`run`], which [`current`] reads.

use std::future::Future;
use std::sync::{Arc, LazyLock, RwLock};

use laravel::session::Session;

use crate::ctx::{SELECTED_APP, SELECTED_TENANT};
use crate::models::NoerdUser;
use crate::shell::BoxFuture;

pub use crate::middleware::{ensure_tenant_membership, follow_tenant_selection, noerd_authenticate, redirect_if_noerd_authenticated};

/// The app of the setup area.
pub const SETUP_APP: &str = "SETUP";
/// The app of the profile pages.
pub const PROFILE_APP: &str = "PROFILE";

tokio::task_local! {
    static CONTEXT: Option<i64>;
}

/// Run $future in the context of the tenant $tenant_id (PHP `TenantContextService::run`).
pub async fn run<F: Future>(tenant_id: i64, future: F) -> F::Output {
    CONTEXT.scope(Some(tenant_id), future).await
}

/// Run $future outside every tenant (PHP `TenantContextService::system`).
pub async fn system<F: Future>(future: F) -> F::Output {
    CONTEXT.scope(None, future).await
}

/// The tenant of the surrounding [`run`], `None` outside one.
pub fn current() -> Option<i64> {
    CONTEXT.try_with(|tenant| *tenant).ok().flatten()
}

const PIN_KEY: &str = "noerd.selected_tenant_pinned";

/// The selected tenant: the signed-in person's setting, the session's while nobody is signed in or the tenant is
/// pinned (PHP `TenantHelper::getSelectedTenantId`).
pub async fn selected_tenant_id(session: &Session, user: Option<&NoerdUser>) -> laravel::Result<Option<i64>> {
    match user {
        Some(user) if !pinned(session) => {
            let id: Option<Option<i64>> = laravel::db::table("noerd_user_settings")
                .filter(laravel::db::col("user_id").eq(user.id))
                .value("selected_tenant_id")
                .await?;
            Ok(id.flatten().filter(|id| *id > 0))
        }
        _ => Ok(session_tenant_id(session)),
    }
}

fn session_tenant_id(session: &Session) -> Option<i64> {
    session.get::<i64>(SELECTED_TENANT).filter(|id| *id > 0)
}

/// Pin the session to the tenant $tenant_id: the person's setting no longer counts (PHP `TenantHelper::pin`).
pub fn pin(session: &Session, tenant_id: i64) {
    session.put(SELECTED_TENANT, tenant_id);
    session.put(PIN_KEY, true);
}

/// Whether the session works in a pinned tenant: an impersonation or an explicit pin.
pub fn pinned(session: &Session) -> bool {
    crate::impersonation::active(session) || session.has(PIN_KEY)
}

/// Select the tenant $tenant_id in $session and remember it for $user's next
/// sign-in — unless someone acts as them (PHP `TenantHelper::setSelectedTenantId`).
pub async fn select_tenant(session: &Session, user: Option<&NoerdUser>, tenant_id: Option<i64>) -> laravel::Result<()> {
    match tenant_id {
        Some(id) => session.put(SELECTED_TENANT, id),
        None => session.put(SELECTED_TENANT, serde_json::Value::Null),
    }

    if let Some(user) = user
        && !pinned(session)
    {
        user.select_tenant(tenant_id).await?;
    }

    Ok(())
}

pub fn selected_app(session: &Session) -> Option<String> {
    session.get::<String>(SELECTED_APP)
}

/// Select the app $app (letters, digits, `_` and `-` only); `None` clears it.
pub fn select_app(session: &Session, app: Option<&str>) {
    match app {
        Some(app) if !app.is_empty() && app.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') => session.put(SELECTED_APP, app),
        Some(_) => {}
        None => session.put(SELECTED_APP, serde_json::Value::Null),
    }
}

/// Forget the selected tenant and app.
pub fn clear(session: &Session) {
    session.forget(SELECTED_TENANT);
    session.forget(PIN_KEY);
    session.forget(SELECTED_APP);
}

/// Whether the installation holds several tenants (`NOERD_MULTIPLE_TENANTS`).
pub fn multiple() -> bool {
    crate::config::tenants_multiple()
}

/// Whether $user may create tenants (PHP `Tenancy::mayCreateTenant`).
pub fn may_create_tenant(is_admin: bool) -> bool {
    multiple() && is_admin
}

type AppListener = Arc<dyn Fn(i64, String) -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;

static APP_LISTENERS: LazyLock<RwLock<Vec<AppListener>>> = LazyLock::new(Default::default);

/// Run $listener whenever a tenant gets an app (before [`crate::events::TenantAppAssigned`]).
pub fn on_app_assigned<F, Fut>(listener: F)
where
    F: Fn(i64, String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<()>> + Send + 'static,
{
    let listener: AppListener = Arc::new(move |tenant_id, app| Box::pin(listener(tenant_id, app)));
    APP_LISTENERS.write().expect("app listeners").push(listener);
}

/// The tenant $tenant_id got the app $app.
pub async fn app_assigned(tenant_id: i64, app: &str) -> laravel::Result<()> {
    let listeners: Vec<AppListener> = APP_LISTENERS.read().expect("app listeners").clone();
    for listener in listeners {
        listener(tenant_id, app.to_owned()).await?;
    }
    Ok(())
}

/// Where work in the tenant $tenant_id starts: the selected app's page while the tenant has it, else the apps
/// (PHP `TenantStartPage::url`).
pub async fn start_page(ctx: &crate::ctx::Ctx, tenant_id: i64) -> laravel::Result<String> {
    let home = crate::routes::url("noerd.apps", &Default::default()).unwrap_or_else(|| "/noerd/apps".to_owned());
    let Some(selected) = ctx.selected_app() else {
        return Ok(home);
    };

    let app = crate::models::apps_of(tenant_id)
        .await?
        .into_iter()
        .find(|app| app.app.name.eq_ignore_ascii_case(&selected));

    Ok(app
        .filter(|app| app.app.is_installed())
        .and_then(|app| crate::routes::url(app.app.route.as_deref().unwrap_or_default(), &Default::default()))
        .unwrap_or(home))
}
