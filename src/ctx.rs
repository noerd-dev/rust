//! What a request knows about the person working: who they are, the tenant
//! and app they work in, their language, and whether the page renders as a
//! frame (a modal or an embedded tab) above another page.

use laravel::db::{self, col};
use laravel::http::Request;
use laravel::session::Session;
use serde_json::{Map, Value};

use crate::models::NoerdUser;

pub const SELECTED_TENANT: &str = "noerd.selected_tenant_id";
pub const SELECTED_APP: &str = "noerd.selected_app";
pub const INTENDED_URL: &str = "url.intended";

/// The home of the apps launcher: the app selected while no app is open.
pub const HOME_APP: &str = "noerd-apps";

/// The header a frame request names its kind in.
pub const FRAME_HEADER: &str = "x-noerd-frame";

#[derive(Clone)]
pub struct Ctx {
    pub session: Session,
    pub user: Option<NoerdUser>,
    pub locale: String,
    pub method: String,
    pub path: String,
    pub query: Map<String, Value>,
    /// The name of the route the request matched (`customers.index`).
    pub route: Option<String>,
    /// `modal` or `embed` while the page renders as a frame.
    pub frame: Option<&'static str>,
    pub referer: Option<String>,
    pub origin: String,
    /// The request expects JSON and is no Inertia visit (an action a page posts).
    pub expects_data: bool,
    /// The browser runs on a Mac: shortcut badges show ⌘ and ⌥.
    pub mac: bool,
    /// The selected tenant: the person's setting, the session's while an impersonation pins it.
    selected_tenant: std::sync::Arc<std::sync::RwLock<Option<i64>>>,
}

impl Ctx {
    pub async fn from(request: &Request) -> laravel::Result<Self> {
        let session = request.session()?.clone();
        let user = request.user::<NoerdUser>().await?;
        let locale = match &user {
            Some(user) => {
                let tenant = crate::tenancy::selected_tenant_id(&session, Some(user)).await?;
                offered_locale(&user.locale().await?, crate::tenancy::current().or(tenant)).await?
            }
            None => app_locale(),
        };
        let method = request.method().as_str().to_owned();
        let route = request.current_route().and_then(|route| crate::routes::name_of(&method, route.uri()));
        let frame = match request.header(FRAME_HEADER) {
            Some("modal") => Some("modal"),
            Some("embed") => Some("embed"),
            _ => None,
        };
        let expects_data = request.wants_json() && request.header("x-inertia").is_none();
        let selected_tenant = crate::tenancy::selected_tenant_id(&session, user.as_ref()).await?;

        Ok(Self {
            session,
            user,
            locale,
            method,
            path: request.path().to_owned(),
            query: crate::routes::parse_query(request.uri().query().unwrap_or_default()),
            route,
            frame,
            referer: request.header("referer").map(str::to_owned),
            origin: request.origin(),
            expects_data,
            mac: request.header("user-agent").is_some_and(|agent| agent.contains("Mac")),
            selected_tenant: std::sync::Arc::new(std::sync::RwLock::new(selected_tenant)),
        })
    }

    /// The context of an API request (PHP `ActAsResourceApiUser`): the person behind the token in the tenant
    /// the token or their setting names, in their own language.
    pub async fn for_api(request: &Request, user: NoerdUser, tenant_id: i64) -> laravel::Result<Self> {
        let session = request.session()?.clone();
        let locale = offered_locale(&user.locale().await?, Some(tenant_id)).await?;
        let method = request.method().as_str().to_owned();
        let route = request.current_route().and_then(|route| crate::routes::name_of(&method, route.uri()));
        Ok(Self {
            session,
            user: Some(user),
            locale,
            method,
            path: request.path().to_owned(),
            query: crate::routes::parse_query(request.uri().query().unwrap_or_default()),
            route,
            frame: None,
            referer: None,
            origin: request.origin(),
            expects_data: true,
            mac: false,
            selected_tenant: std::sync::Arc::new(std::sync::RwLock::new(Some(tenant_id))),
        })
    }

    /// $key in the person's language.
    pub fn t(&self, key: &str) -> String {
        crate::i18n::translate(&self.locale, key)
    }

    /// $key in the person's language with its `:name` placeholders replaced.
    pub fn t_with(&self, key: &str, replacements: &[(&str, String)]) -> String {
        crate::i18n::translate_with(&self.locale, key, replacements)
    }

    /// The tenant the request works in: an explicit context first, else the selected tenant (PHP `currentTenantId`).
    pub fn tenant_id(&self) -> Option<i64> {
        crate::tenancy::current().or_else(|| *self.selected_tenant.read().expect("selected tenant"))
    }

    pub fn selected_app(&self) -> Option<String> {
        crate::tenancy::selected_app(&self.session)
    }

    pub fn select_app(&self, app: Option<&str>) {
        crate::tenancy::select_app(&self.session, app);
    }

    /// Select the tenant $tenant_id (and remember it for the person's next sign-in).
    pub async fn select_tenant(&self, tenant_id: Option<i64>) -> laravel::Result<()> {
        crate::tenancy::select_tenant(&self.session, self.user.as_ref(), tenant_id).await?;
        *self.selected_tenant.write().expect("selected tenant") = tenant_id;
        Ok(())
    }

    /// Whether an administrator acts as the person.
    pub fn impersonating(&self) -> bool {
        crate::impersonation::active(&self.session)
    }

    /// The tenants the person may work in — while someone acts as them only
    /// the tenant the impersonation started in.
    pub async fn accessible_tenant_ids(&self) -> laravel::Result<Vec<i64>> {
        let Some(user) = &self.user else {
            return Ok(Vec::new());
        };
        let ids = user.accessible_tenant_ids().await?;

        Ok(match self.pinned_tenant(user) {
            Some(pinned) => ids.into_iter().filter(|id| *id == pinned).collect(),
            None => ids,
        })
    }

    /// Whether the person may work in the tenant $tenant_id.
    pub async fn can_access_tenant(&self, tenant_id: i64) -> laravel::Result<bool> {
        let Some(user) = &self.user else {
            return Ok(false);
        };
        if let Some(pinned) = self.pinned_tenant(user)
            && pinned != tenant_id
        {
            return Ok(false);
        }

        user.can_access_tenant(tenant_id).await
    }

    /// The tenant an impersonation pins the memberships of $user to.
    fn pinned_tenant(&self, user: &crate::NoerdUser) -> Option<i64> {
        (!user.super_admin && crate::impersonation::is_impersonated(&self.session, user.id))
            .then(|| crate::impersonation::pinned_tenant_id(&self.session).unwrap_or(0))
    }

    pub fn user_id(&self) -> Option<i64> {
        self.user.as_ref().map(|user| user.id)
    }

    pub fn is_super_admin(&self) -> bool {
        self.user.as_ref().is_some_and(|user| user.super_admin)
    }

    /// Whether the person administers the selected tenant (PHP `isAdmin()`).
    pub async fn is_admin(&self) -> laravel::Result<bool> {
        let Some(user) = &self.user else {
            return Ok(false);
        };

        if user.super_admin {
            return Ok(true);
        }

        Ok(self.profile().await?.as_deref() == Some("ADMIN"))
    }

    /// The profile of the person in the selected tenant (`ADMIN`, `USER`, `READ_ONLY`).
    pub async fn profile(&self) -> laravel::Result<Option<String>> {
        let (Some(user), Some(tenant_id)) = (&self.user, self.tenant_id()) else {
            return Ok(None);
        };

        if let Some(pinned) = self.pinned_tenant(user)
            && pinned != tenant_id
        {
            return Ok(None);
        }

        user.profile_in(tenant_id).await
    }

    /// The query parameter $key as text.
    pub fn query_string(&self, key: &str) -> Option<String> {
        match self.query.get(key)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }

    /// The page shows in a frame or answers a request of the page's own: a
    /// write is answered with JSON instead of a redirect.
    pub fn answers_with_data(&self) -> bool {
        self.frame.is_some() || self.expects_data
    }

    /// $url without scheme and host while it lies in this application.
    pub fn relative(&self, url: &str) -> String {
        match url.strip_prefix(&self.origin) {
            Some("") => "/".to_owned(),
            Some(rest) if rest.starts_with('/') || rest.starts_with('?') => rest.to_owned(),
            _ => url.to_owned(),
        }
    }
}

/// The interface language of the person $user_id (their settings, `en` without one).
pub async fn locale_of(user_id: i64) -> laravel::Result<String> {
    let locale: Option<Option<String>> = db::table("noerd_user_settings").filter(col("user_id").eq(user_id)).value("locale").await?;

    Ok(locale.flatten().filter(|locale| !locale.is_empty()).unwrap_or_else(|| "en".to_owned()))
}

/// The locale of the application (`APP_LOCALE`, `en`).
pub fn app_locale() -> String {
    std::env::var("APP_LOCALE").ok().filter(|locale| !locale.is_empty()).unwrap_or_else(|| "en".to_owned())
}

/// $locale while the tenant offers it, else the tenant's first active
/// language (PHP `SetUserLocale::offered`).
pub async fn offered_locale(locale: &str, tenant_id: Option<i64>) -> laravel::Result<String> {
    let Some(tenant_id) = tenant_id else {
        return Ok(locale.to_owned());
    };
    let codes: Vec<String> = db::table("noerd_languages")
        .filter(col("tenant_id").eq(tenant_id) & col("is_active").eq(true))
        .order_by(col("is_default").desc())
        .order_by("sort_order")
        .order_by("id")
        .pluck("code")
        .await?;

    Ok(if codes.is_empty() || codes.iter().any(|code| code == locale) { locale.to_owned() } else { codes[0].clone() })
}
