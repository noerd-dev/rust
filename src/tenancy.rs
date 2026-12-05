//! The tenant and the app a session works in.

use laravel::http::{IntoResponse, Next, Redirect, Request, Response, middleware};

use crate::models::NoerdUser;

pub const SELECTED_TENANT: &str = "noerd.selected_tenant_id";
pub const SELECTED_APP: &str = "noerd.selected_app";
pub const INTENDED_URL: &str = "url.intended";

/// Send guests to the login page, remembering where they were going.
#[middleware]
pub async fn noerd_authenticate(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        return Ok(next.run(request).await);
    }

    if request.method() == laravel::http::Method::GET && request.header("x-noerd-frame").is_none() {
        request.session()?.put(INTENDED_URL, request.full_url());
    }

    if request.header("x-inertia").is_some() {
        return Ok(laravel::inertia::location(crate::LOGIN_PATH)?.into_response());
    }

    Ok(Redirect::to(crate::LOGIN_PATH).into_response())
}

/// Send signed-in users away from the guest pages.
#[middleware]
pub async fn redirect_if_noerd_authenticated(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        return Ok(Redirect::to(crate::HOME_PATH).into_response());
    }

    Ok(next.run(request).await)
}

/// Select a tenant the user is a member of: the one of their settings, else
/// their first. A user without a tenant gets a 403.
#[middleware]
pub async fn ensure_tenant_membership(request: Request, next: Next) -> laravel::Result<Response> {
    let Some(user) = request.user::<NoerdUser>().await? else {
        return Ok(next.run(request).await);
    };

    let session = request.session()?;
    let selected = session.get::<i64>(SELECTED_TENANT);

    let valid = match selected {
        Some(tenant_id) => user.is_member_of(tenant_id).await?,
        None => false,
    };

    if !valid {
        let preferred = user.settings().await?.selected_tenant_id;
        let tenants = user.tenant_ids().await?;

        let tenant_id = preferred
            .filter(|tenant_id| tenants.contains(tenant_id))
            .or_else(|| tenants.first().copied());

        let Some(tenant_id) = tenant_id else {
            laravel::abort!(403, "You are not a member of any tenant.");
        };

        session.put(SELECTED_TENANT, tenant_id);
    }

    Ok(next.run(request).await)
}

type AppListener = std::sync::Arc<dyn Fn(i64, String) -> crate::screens::BoxFuture<'static, laravel::Result<()>> + Send + Sync>;

static APP_LISTENERS: std::sync::LazyLock<std::sync::RwLock<Vec<AppListener>>> = std::sync::LazyLock::new(Default::default);

/// Run $listener whenever a tenant gets an app (PHP `TenantAppAssigned`):
/// the tenant's id and the app's name (`CRM`).
pub fn on_app_assigned<F, Fut>(listener: F)
where
    F: Fn(i64, String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<()>> + Send + 'static,
{
    let listener: AppListener = std::sync::Arc::new(move |tenant_id, app| Box::pin(listener(tenant_id, app)));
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
