//! The modal stack's endpoints (`/noerd-modal/open`, `/noerd-modal/fullscreen`).

use laravel::http::{Json, Request};
use laravel::session::Session;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::screens;

const FULLSCREEN: &str = "modal_fullscreen";
/// The session flash of a routed modal reopened over a page.
pub const OPEN: &str = "noerd-modal.open";

/// The arguments that never keep a modal from showing its route's URL.
const URL_NEUTRAL_ARGUMENTS: [&str; 5] = ["quickCreate", "embedded", "disableModal", "source", "context"];

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct OpenRequest {
    route: Option<String>,
    modal_component: Option<String>,
    arguments: Value,
    position: Option<String>,
    size: Option<String>,
    rewrite_url: Option<bool>,
    source: Option<String>,
}

/// The modal state shared with every page.
pub fn shared_state(session: &Session) -> Value {
    json!({
        "open": session.get::<Value>(OPEN).and_then(|flashed| flashed_modal(&flashed)),
        "fullscreen": session.get::<bool>(FULLSCREEN).unwrap_or(false),
        "position": "center",
    })
}

/// The flashed routed modal, resolved for the client stack: one id per page
/// response, so the client opens it once however often a page reports it.
fn flashed_modal(flashed: &Value) -> Option<Value> {
    let component = flashed.get("component").and_then(Value::as_str)?;
    if !screens::exists(component) {
        return None;
    }
    let arguments = match flashed.get("arguments") {
        Some(Value::Object(arguments)) if !arguments.is_empty() => Value::Object(arguments.clone()),
        _ => json!([]),
    };
    let url = flashed.get("url").and_then(Value::as_str);
    Some(json!({
        "id": screens::short_hash(&format!("{component}{:?}", laravel::now())),
        "component": component,
        "arguments": arguments,
        "position": "center",
        "size": "default",
        "url": url,
        "route": url.and(flashed.get("route").and_then(Value::as_str)),
        "urlParameters": [],
        "forceFullscreen": false,
        "source": null,
    }))
}

/// `POST /noerd-modal/open`: resolve a modal request (a component, or a page
/// route shown as a modal) into what the client stack opens.
pub async fn open(request: Request) -> laravel::Result<Json<Value>> {
    let body: OpenRequest = match request.content() {
        Some(bytes) if !bytes.is_empty() => serde_json::from_slice(&bytes)
            .map_err(|error| crate::error(400, format!("Invalid modal request: {error}")))?,
        _ => OpenRequest::default(),
    };

    let arguments = match body.arguments {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        Value::Array(items) if items.is_empty() => Map::new(),
        other => Map::from_iter([("modelId".to_owned(), other)]),
    };

    let mut component = body.modal_component.filter(|component| !component.is_empty());
    let mut url = None;
    let mut route_name = None;

    if let Some(route) = body.route.as_deref().and_then(screens::route) {
        if body.rewrite_url.unwrap_or(true) && url_is_truthful(route.uri, &arguments) {
            let mut params = arguments.clone();
            if params.get("modelId").is_none_or(|id| id.is_null() || id == "") && route.uri.contains("{modelId}") {
                params.insert("modelId".to_owned(), json!("new"));
            }
            url = screens::route_url(route.name, &params).map(|path| format!("{path}?modal=true"));
            route_name = url.as_ref().map(|_| route.name);
        }
        component = Some(route.screen.to_owned());
    }

    let Some(component) = component else {
        return Ok(Json(json!({ "modal": null })));
    };

    Ok(Json(json!({
        "modal": {
            "component": component,
            "arguments": if arguments.is_empty() { json!([]) } else { Value::Object(arguments) },
            "position": body.position.unwrap_or_else(|| "center".to_owned()),
            "size": body.size.unwrap_or_else(|| "default".to_owned()),
            "url": url,
            "route": route_name,
            "urlParameters": [],
            "forceFullscreen": false,
            "source": body.source,
        }
    })))
}

/// `POST /noerd-modal/fullscreen`: toggle the session's fullscreen preference.
pub async fn fullscreen(request: Request) -> laravel::Result<Json<Value>> {
    let session = request.session()?;
    let fullscreen = !session.get::<bool>(FULLSCREEN).unwrap_or(false);
    session.put(FULLSCREEN, fullscreen);

    Ok(Json(json!({ "fullscreen": fullscreen })))
}

/// Whether the route's URL tells the whole story of the arguments: every
/// filled argument is a route parameter or neutral.
fn url_is_truthful(uri: &str, arguments: &Map<String, Value>) -> bool {
    arguments.iter().all(|(key, value)| {
        let empty = matches!(value, Value::Null | Value::Bool(false))
            || value.as_str() == Some("")
            || value.as_array().is_some_and(Vec::is_empty);

        empty || uri.contains(&format!("{{{key}}}")) || URL_NEUTRAL_ARGUMENTS.contains(&key.as_str())
    })
}

/// Open a modal from a screen action (`Noerd::modalFor`): the route as a modal
/// when there is one, else the component.
pub fn dispatch(cx: &mut screens::Cx, route: Option<&str>, component: Option<&str>, arguments: Value) {
    let source = cx.name.clone();
    let rewrite = cx.parent.is_none() && !cx.frame;

    cx.dispatch(
        "noerdModal",
        json!({
            "route": route,
            "modalComponent": component,
            "arguments": arguments,
            "position": null,
            "size": null,
            "rewriteUrl": rewrite && route.is_some(),
            "source": source,
        }),
    );
}
