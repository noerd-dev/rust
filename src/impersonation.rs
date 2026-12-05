//! Signing in as another user ("Login as user" of Setup → Users) and back.

use laravel::model::create;

use crate::models::{NoerdLogin, NoerdUser};
use crate::screens::Cx;

/// The session key of the administrator behind an impersonation.
pub const IMPERSONATOR: &str = "noerd.impersonator";

/// Whether the session impersonates a user.
pub fn active(cx: &Cx) -> bool {
    cx.session.get::<i64>(IMPERSONATOR).is_some()
}

/// Sign in as $target, remembering the signed-in administrator.
pub async fn start(cx: &mut Cx, target: &NoerdUser) -> laravel::Result<()> {
    let auth = cx.auth.clone().ok_or_else(|| crate::error(500, "Impersonation needs a session guard."))?;
    let Some(admin) = cx.user.clone() else {
        laravel::abort!(403);
    };

    if !active(cx) {
        cx.session.put(IMPERSONATOR, admin.id);
    }
    auth.login(target).await?;
    create!(NoerdLogin { user_id: target.id, impersonated_by_id: Some(admin.id), remember: false }).await?;

    let settings = target.settings().await?;
    cx.session.put(crate::i18n::LOCALE, &settings.locale);
    cx.user = Some(target.clone());
    Ok(())
}

/// Sign back in as the administrator.
pub async fn stop(cx: &mut Cx) -> laravel::Result<()> {
    let Some(admin_id) = cx.session.pull::<i64>(IMPERSONATOR) else {
        return Ok(());
    };
    let auth = cx.auth.clone().ok_or_else(|| crate::error(500, "Impersonation needs a session guard."))?;
    if let Some(admin) = NoerdUser::find(admin_id).await? {
        auth.login(&admin).await?;
        let settings = admin.settings().await?;
        cx.session.put(crate::i18n::LOCALE, &settings.locale);
        cx.user = Some(admin);
    }
    Ok(())
}
