//! The middleware of the noerd pages: guests to the login, signed-in people
//! away from it, and a tenant the person may work in.

use std::future::Future;

use laravel::http::{IntoResponse, Next, Redirect, Request, Response, middleware};

use crate::ctx::{FRAME_HEADER, INTENDED_URL, SELECTED_APP, SELECTED_TENANT};
use crate::models::NoerdUser;
use crate::shell::BoxFuture;

/// Send guests to the login page, remembering where they were going. A frame
/// gets a 401: the page beneath decides what to do.
#[middleware]
pub async fn noerd_authenticate(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        return Ok(next.run(request).await);
    }

    if request.header(FRAME_HEADER).is_some() {
        laravel::abort!(401);
    }

    let login = crate::routes::url("noerd.login", &Default::default()).unwrap_or_else(|| "/noerd/login".to_owned());

    if request.method() == laravel::http::Method::GET && !request.wants_json() {
        request.session()?.put(INTENDED_URL, request.full_url());
    }

    if request.header("x-inertia").is_some() {
        return Ok(laravel::inertia::location(&login)?.into_response());
    }

    Ok(Redirect::to(login).into_response())
}

/// Send signed-in people away from the guest pages.
#[middleware]
pub async fn redirect_if_noerd_authenticated(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        return Ok(Redirect::to("/noerd/apps").into_response());
    }

    Ok(next.run(request).await)
}

/// A selected tenant the person may no longer work in gives way to their
/// first (PHP `EnsureTenantMembership`).
#[middleware]
pub async fn ensure_tenant_membership(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(user) = request.user::<NoerdUser>().await? {
        let session = request.session()?;

        let valid = match session.get::<i64>(SELECTED_TENANT) {
            Some(selected) => user.can_access_tenant(selected).await?,
            None => false,
        };
        if !valid {
            match user.accessible_tenant_ids().await?.first().copied() {
                Some(first) => {
                    session.put(SELECTED_TENANT, first);
                    user.select_tenant(Some(first)).await?;
                }
                None => session.forget(SELECTED_TENANT),
            }
            session.forget(SELECTED_APP);
        }
    }

    Ok(next.run(request).await)
}

type AppListener = std::sync::Arc<dyn Fn(i64, String) -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;

static APP_LISTENERS: std::sync::LazyLock<std::sync::RwLock<Vec<AppListener>>> = std::sync::LazyLock::new(Default::default);

/// Run $listener whenever a tenant gets an app (PHP `TenantAppAssigned`).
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
