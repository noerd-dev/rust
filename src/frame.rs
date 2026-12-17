//! The frame protocol (PHP `Noerd\Http\Frame`): a page the client shows in a modal or embeds sends
//! `X-Noerd-Frame: modal|embed`. Writes of a frame (and of a JSON client that is no Inertia visit) are answered with
//! data, `{redirect, flash}`, instead of a redirect.

use laravel::http::{IntoResponse, Json, Redirect, Request, Response};
use laravel::inertia::Inertia;
use serde_json::{Map, Value, json};

pub use crate::middleware::frame_of as kind;

pub fn active(request: &Request) -> bool {
    kind(request).is_some()
}

/// Whether a write is answered with `{redirect, flash}` (PHP `Frame::expectsData`).
pub fn expects_data(request: &Request) -> bool {
    active(request) || (request.wants_json() && request.header("x-inertia").is_none())
}

/// Finish a write by going to $target with $flash (PHP `Frame::answer` behind a redirect). A frame gets
/// `{redirect, flash}`, `redirect` null when $target is the page it came from; any other visit the redirect, the
/// flash data on the page it leads to.
pub fn answer(inertia: &Inertia, request: &Request, target: &str, flash: Map<String, Value>) -> Response {
    let safe = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS" | "TRACE");

    if safe || !expects_data(request) {
        for (key, value) in flash {
            inertia.flash(key, value);
        }
        return Redirect::to(target).into_response();
    }

    let root = root_of(request);
    let previous = request.header("referer").unwrap_or_default();
    let redirect = (target != previous && relative(&root, target) != relative(&root, previous)).then(|| relative(&root, target));

    Json(json!({
        "redirect": redirect,
        "flash": if flash.is_empty() { Value::Null } else { Value::Object(flash) },
    }))
    .into_response()
}

fn root_of(request: &Request) -> String {
    let scheme = request.header("x-forwarded-proto").unwrap_or("http");
    let host = request.header("host").unwrap_or_default();
    format!("{scheme}://{host}")
}

fn relative(root: &str, url: &str) -> String {
    if url == root {
        return "/".to_owned();
    }
    url.strip_prefix(&format!("{root}/")).map_or_else(|| url.to_owned(), |path| format!("/{path}"))
}

/// Answer a failed validation (PHP `ValidationException`): data `{message, errors}` with 422 when $data, else back
/// to the page with the errors.
pub fn invalid(ctx: &crate::ctx::Ctx, inertia: &Inertia, data: bool, errors: indexmap::IndexMap<String, Vec<String>>) -> Response {
    if data {
        let messages: Vec<&String> = errors.values().flatten().collect();
        let mut message = messages.first().map(|message| (*message).clone()).unwrap_or_default();
        if messages.len() > 1 {
            let more = messages.len() - 1;
            let text = if more == 1 { "(and :count more error)" } else { "(and :count more errors)" };
            message = format!("{message} {}", ctx.t_with(text, &[("count", more.to_string())]));
        }
        return (laravel::http::StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message, "errors": errors }))).into_response();
    }
    let mut bag = laravel::inertia::ValidationErrors::new();
    for (field, messages) in errors {
        for message in messages {
            bag.add(field.clone(), message);
        }
    }
    inertia.back_with_errors(bag).into_response()
}

/// Finish a page of the setup (PHP `SetupController::done()`): a frame or JSON client gets
/// `{flash, redirect, close}`, a visit the flash and the redirect (else back).
pub fn done(inertia: &Inertia, request: &Request, message: Option<String>, redirect: Option<String>, close: bool) -> Response {
    if active(request) || request.wants_json() {
        return Json(json!({
            "flash": message.as_ref().map(|message| json!({ "message": message })),
            "redirect": redirect,
            "close": close,
        }))
        .into_response();
    }
    if let Some(message) = message {
        inertia.flash("message", Value::String(message));
    }
    match redirect {
        Some(target) => Redirect::to(&target).into_response(),
        None => Redirect::back().into_response(),
    }
}
