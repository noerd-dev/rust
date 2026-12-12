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
}

impl Ctx {
    pub async fn from(request: &Request) -> laravel::Result<Self> {
        let session = request.session()?.clone();
        let user = request.user::<NoerdUser>().await?;
        let locale = match &user {
            Some(user) => locale_of(user.id).await?,
            None => "en".to_owned(),
        };
        let method = request.method().as_str().to_owned();
        let route = request.current_route().and_then(|route| crate::routes::name_of(&method, route.uri()));
        let frame = match request.header(FRAME_HEADER) {
            Some("modal") => Some("modal"),
            Some("embed") => Some("embed"),
            _ => None,
        };
        let expects_data = request.wants_json() && request.header("x-inertia").is_none();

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

    pub fn tenant_id(&self) -> Option<i64> {
        self.session.get::<i64>(SELECTED_TENANT)
    }

    pub fn selected_app(&self) -> Option<String> {
        self.session.get::<String>(SELECTED_APP)
    }

    pub fn select_app(&self, app: Option<&str>) {
        match app {
            Some(app) if app.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') => self.session.put(SELECTED_APP, app),
            Some(_) => {}
            None => self.session.forget(SELECTED_APP),
        }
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
