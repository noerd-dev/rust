//! The middleware of the noerd pages (PHP `NoerdAuthenticate`, `NoerdRedirectIfAuthenticated`,
//! `EnsureTenantMembership`, `FollowTenantSelection`).

use laravel::http::{IntoResponse, Next, Redirect, Request, Response, StatusCode, middleware};
use serde_json::json;

use crate::ctx::{Ctx, FRAME_HEADER, INTENDED_URL};
use crate::models::NoerdUser;

/// The header the client names the tenant its page was rendered in.
pub const TENANT_HEADER: &str = "x-noerd-tenant";

/// Send guests to the login page, remembering where they were going. A frame, and an Inertia write, get a 401: the
/// client keeps the page and what was entered on it.
#[middleware]
pub async fn noerd_authenticate(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        return Ok(next.run(request).await);
    }

    let safe = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    if frame_of(&request).is_some() || (request.header("x-inertia").is_some() && !safe) {
        laravel::abort!(401);
    }
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok((StatusCode::UNAUTHORIZED, laravel::http::Json(json!({ "message": "Unauthenticated." }))).into_response());
    }

    let login = crate::routes::url("noerd.login", &Default::default()).unwrap_or_else(|| "/noerd/login".to_owned());
    if request.method().as_str() == "GET" {
        request.session()?.put(INTENDED_URL, request.full_url());
    }

    Ok(Redirect::to(login).into_response())
}

/// Send signed-in people away from the guest pages.
#[middleware]
pub async fn redirect_if_noerd_authenticated(request: Request, next: Next) -> laravel::Result<Response> {
    if request.user::<NoerdUser>().await?.is_some() {
        let home = crate::routes::url("noerd.apps", &Default::default()).unwrap_or_else(|| "/noerd/apps".to_owned());
        return Ok(Redirect::to(home).into_response());
    }

    Ok(next.run(request).await)
}

/// A selected tenant the person may no longer work in gives way to their first.
#[middleware]
pub async fn ensure_tenant_membership(request: Request, next: Next) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;

    if let (Some(_), Some(selected)) = (&ctx.user, ctx.tenant_id())
        && !ctx.can_access_tenant(selected).await?
    {
        let first = ctx.accessible_tenant_ids().await?.first().copied();
        ctx.select_tenant(first).await?;
        ctx.select_app(None);
    }

    Ok(next.run(request).await)
}

/// A page rendered in another tenant than the selected one: a visit goes to the start page of the selected tenant,
/// a write is refused (PHP `FollowTenantSelection`).
#[middleware]
pub async fn follow_tenant_selection(request: Request, next: Next) -> laravel::Result<Response> {
    let sent = request.header(TENANT_HEADER).map(str::to_owned).filter(|sent| !sent.is_empty());
    let ctx = Ctx::from(&request).await?;
    let current = ctx.tenant_id();

    let (Some(sent), Some(current)) = (sent, current) else {
        return Ok(next.run(request).await);
    };
    if sent.parse::<i64>().ok() == Some(current) {
        return Ok(next.run(request).await);
    }

    let visit = request.header("x-inertia").is_some();
    let safe = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    if !visit && safe {
        return Ok(next.run(request).await);
    }

    let company: Option<String> = laravel::db::table("noerd_tenants").filter(laravel::db::col("id").eq(current)).value("name").await?;
    let company = company.unwrap_or_default();
    let message = if safe {
        ctx.t_with("You now work in :company.", &[("company", company)])
    } else {
        ctx.t_with("You switched to :company in the meantime — nothing was saved.", &[("company", company)])
    };
    let location = crate::tenancy::start_page(&ctx, current).await?;
    laravel::inertia::flash("error", message.clone())?;

    if visit || (!request.wants_json() && frame_of(&request).is_none()) {
        return Ok(laravel::inertia::location(&location)?.into_response());
    }

    Ok((StatusCode::CONFLICT, laravel::http::Json(json!({ "message": message, "conflict": true, "location": location }))).into_response())
}

/// `modal` or `embed` when the request renders a frame (PHP `Frame::kind`).
pub fn frame_of(request: &Request) -> Option<&'static str> {
    match request.header(FRAME_HEADER) {
        Some("modal") => Some("modal"),
        Some("embed") => Some("embed"),
        _ => None,
    }
}

/// The path and query a request was sent with, before [`normalize_query`] rewrote the query.
#[derive(Clone, Debug)]
pub struct RequestUri(pub String);

/// The URI as the client sent it (PHP `Request::getRequestUri()`).
pub fn request_uri(request: &Request) -> String {
    match request.extension::<RequestUri>() {
        Some(uri) => uri.0.clone(),
        None => request.uri().path_and_query().map_or_else(|| request.uri().path().to_owned(), |uri| uri.as_str().to_owned()),
    }
}

/// Put the query string in the form Laravel reports it (Symfony `HeaderUtils::normalizeQueryString()`): the
/// parameters sorted by name, encoded per RFC 3986. The `url` of an Inertia page is read off it.
#[middleware]
pub async fn normalize_query(request: Request, next: Next) -> laravel::Result<Response> {
    let Some(query) = request.uri().query().filter(|query| !query.is_empty()) else {
        return Ok(next.run(request).await);
    };
    let query = query.to_owned();
    let normalized = normalize_query_string(&query);
    if normalized == query {
        return Ok(next.run(request).await);
    }
    let mut http = request.into_http();
    let path = http.uri().path().to_owned();
    http.extensions_mut().insert(RequestUri(format!("{path}?{query}")));
    let target = if normalized.is_empty() { path } else { format!("{path}?{normalized}") };
    if let Ok(uri) = target.parse::<laravel::axum::http::Uri>() {
        http.extensions_mut().insert(laravel::axum::extract::OriginalUri(uri.clone()));
        *http.uri_mut() = uri;
    }
    Ok(next.run(Request::from_http(http)).await)
}

#[derive(Debug)]
enum QueryNode {
    Value(String),
    Nested(indexmap::IndexMap<String, QueryNode>),
}

/// Symfony `HeaderUtils::parseQuery()` + `ksort()` + `http_build_query(…, PHP_QUERY_RFC3986)`.
pub fn normalize_query_string(query: &str) -> String {
    let mut root: indexmap::IndexMap<String, QueryNode> = indexmap::IndexMap::new();
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        let (name, rest) = match key.find('[') {
            Some(at) if at > 0 && key[at..].contains(']') => (key[..at].to_owned(), Some(key[at..].to_owned())),
            _ => (key.to_string(), None),
        };
        let Some(rest) = rest else {
            root.insert(name, QueryNode::Value(value.into_owned()));
            continue;
        };
        let mut segments = Vec::new();
        let mut remaining = rest.as_str();
        while let Some(stripped) = remaining.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            segments.push(stripped[..end].to_owned());
            remaining = &stripped[end + 1..];
        }
        let mut node = root.entry(name).or_insert_with(|| QueryNode::Nested(indexmap::IndexMap::new()));
        for (index, segment) in segments.iter().enumerate() {
            if !matches!(node, QueryNode::Nested(_)) {
                *node = QueryNode::Nested(indexmap::IndexMap::new());
            }
            let QueryNode::Nested(map) = node else { unreachable!() };
            let key = if segment.is_empty() {
                map.keys().filter_map(|key| key.parse::<i64>().ok()).max().map_or(0, |max| max + 1).to_string()
            } else {
                segment.clone()
            };
            if index + 1 == segments.len() {
                map.insert(key, QueryNode::Value(value.to_string()));
                break;
            }
            node = map.entry(key).or_insert_with(|| QueryNode::Nested(indexmap::IndexMap::new()));
        }
    }
    root.sort_keys();
    let mut parts = Vec::new();
    for (key, node) in &root {
        build_query(&encode_rfc3986(key), node, &mut parts);
    }
    parts.join("&")
}

fn build_query(prefix: &str, node: &QueryNode, parts: &mut Vec<String>) {
    match node {
        QueryNode::Value(value) => parts.push(format!("{prefix}={}", encode_rfc3986(value))),
        QueryNode::Nested(map) => {
            for (key, child) in map {
                build_query(&format!("{prefix}%5B{}%5D", encode_rfc3986(key)), child, parts);
            }
        }
    }
}

fn encode_rfc3986(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod query_tests {
    use super::normalize_query_string;

    #[test]
    fn sorts_and_encodes_like_symfony() {
        assert_eq!(normalize_query_string("sort=name&filter[tenant_id]=none"), "filter%5Btenant_id%5D=none&sort=name");
        assert_eq!(normalize_query_string("search=a+b&page=2"), "page=2&search=a%20b");
        assert_eq!(normalize_query_string("cf[]=x&cf[]=y"), "cf%5B0%5D=x&cf%5B1%5D=y");
    }
}

/// The setup area (PHP `SetupMiddleware`): a tenant selected, an administrator, and the setup app unless the page
/// stays in the app the person works in.
#[middleware]
pub async fn setup(request: Request, next: Next) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    if ctx.user.is_none() {
        return Ok(Redirect::to(&crate::routes::url_with("noerd.login", &[]).unwrap_or_default()).into_response());
    }
    if ctx.tenant_id().is_none() {
        let Some(first) = ctx.accessible_tenant_ids().await?.first().copied() else {
            return Ok(Redirect::to(&crate::routes::url_with("noerd.no-tenant", &[]).unwrap_or_default()).into_response());
        };
        ctx.select_tenant(Some(first)).await?;
    }
    let ctx = Ctx::from(&request).await?;
    if !ctx.is_admin().await? {
        return Ok(crate::errors::page(StatusCode::FORBIDDEN));
    }
    let stays = match ctx.tenant_id() {
        Some(tenant_id) => crate::screens::stays_on(&ctx, tenant_id).await?,
        None => false,
    };
    if !stays {
        ctx.select_app(Some(crate::tenancy::SETUP_APP));
    }
    Ok(next.run(request).await)
}
