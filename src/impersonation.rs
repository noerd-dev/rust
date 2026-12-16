//! Acting as another person of the tenant (PHP `ImpersonationService`).
//!
//! An administrator starts it from a user's page (the resource action
//! `loginAsUser` calls [`start`]); the shell then shows a banner whose button
//! posts to `noerd.impersonation.stop`. While it lasts the memberships of
//! the person acted as are pinned to the tenant it started in, the profile
//! pages refuse (`no-impersonation`) and the selected tenant is not
//! remembered for their next sign-in.

use laravel::auth::Auth;
use laravel::http::{IntoResponse, Redirect, Request, Response};
use laravel::session::Session;

use crate::models::NoerdUser;

const IMPERSONATOR: &str = "impersonating_from";
const TENANT: &str = "impersonating_tenant";
const TARGET: &str = "impersonating_target";

/// Whether someone acts as another person in $session.
pub fn active(session: &Session) -> bool {
    session.has(IMPERSONATOR)
}

/// The administrator acting as someone else.
pub fn impersonator_id(session: &Session) -> Option<i64> {
    session.get::<i64>(IMPERSONATOR)
}

/// The tenant the impersonation started in.
pub fn pinned_tenant_id(session: &Session) -> Option<i64> {
    session.get::<i64>(TENANT)
}

/// Whether $user is the person acted as.
pub fn is_impersonated(session: &Session, user_id: i64) -> bool {
    active(session) && session.get::<i64>(TARGET) == Some(user_id)
}

pub fn forget(session: &Session) {
    session.forget(IMPERSONATOR);
    session.forget(TENANT);
    session.forget(TARGET);
}

/// Whether $impersonator may act as $target in the tenant $tenant_id: an
/// administrator of it, a member of it who is no super admin and not
/// themselves, and no impersonation running.
pub async fn allows(session: &Session, impersonator: &NoerdUser, target: &NoerdUser, tenant_id: Option<i64>) -> laravel::Result<bool> {
    if active(session) {
        return Ok(false);
    }
    let tenant_id = match tenant_id {
        Some(tenant_id) => Some(tenant_id),
        None => crate::tenancy::selected_tenant_id(session, Some(impersonator)).await?,
    };
    let Some(tenant_id) = tenant_id else {
        return Ok(false);
    };
    if !impersonator.is_admin_of(tenant_id).await? || target.super_admin || target.id == impersonator.id {
        return Ok(false);
    }

    target.is_member_of(tenant_id).await
}

/// Act as $target in the selected tenant (403 when [`allows`] says no). The
/// caller redirects afterwards, usually to `noerd.apps`.
pub async fn start(auth: &Auth<NoerdUser>, request: &Request, target: &NoerdUser) -> laravel::Result<()> {
    let session = request.session()?;
    let Some(impersonator) = auth.user().await? else {
        laravel::abort!(403);
    };
    let tenant_id = crate::tenancy::selected_tenant_id(session, Some(&impersonator)).await?;
    if !allows(session, &impersonator, target, tenant_id).await? {
        laravel::abort!(403);
    }

    session.put(IMPERSONATOR, impersonator.id);
    session.put(TENANT, tenant_id);
    session.put(TARGET, target.id);

    sign_in(auth, request, target.id, tenant_id).await?;
    Ok(())
}

/// Return to the administrator (403 without an impersonation); signs out
/// when their account is gone.
pub async fn stop(auth: &Auth<NoerdUser>, request: &Request) -> laravel::Result<()> {
    let session = request.session()?;
    let Some(impersonator) = impersonator_id(session) else {
        laravel::abort!(403);
    };
    let tenant_id = pinned_tenant_id(session);

    forget(session);
    if !sign_in(auth, request, impersonator, tenant_id).await? {
        auth.logout().await?;
    }

    Ok(())
}

async fn sign_in(auth: &Auth<NoerdUser>, request: &Request, user_id: i64, tenant_id: Option<i64>) -> laravel::Result<bool> {
    let session = request.session()?;
    crate::tenancy::clear(session);

    let Some(user) = NoerdUser::find(user_id).await? else {
        return Ok(false);
    };
    crate::auth::sign_in(auth, request, &user, false).await?;

    if let Some(tenant_id) = tenant_id
        && user.can_access_tenant(tenant_id).await?
    {
        crate::tenancy::select_tenant(session, Some(&user), Some(tenant_id)).await?;
    }

    Ok(true)
}

/// `POST /noerd/impersonation/stop` (`noerd.impersonation.stop`).
pub async fn stop_route(auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    stop(&auth, &request).await?;

    Ok(Redirect::to(crate::routes::url("noerd.apps", &Default::default()).unwrap_or_else(|| "/noerd/apps".to_owned())).into_response())
}
