//! The error page (`noerd/Error`) of what the router finds nowhere.

use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::inertia;
use serde_json::json;

pub fn page(status: StatusCode) -> Response {
    (status, inertia::render("noerd/Error", json!({ "status": status.as_u16() }))).into_response()
}

/// A URL no route answers: beneath the core's prefix the error page of noerd, rendered without a session for nobody;
/// elsewhere the plain 404 of the application (PHP `bootErrorPages`).
pub async fn not_found(request: Request) -> Response {
    if request.wants_json() {
        let route = request.path().trim_start_matches('/');
        return (StatusCode::NOT_FOUND, laravel::axum::Json(json!({ "message": format!("The route {route} could not be found.") }))).into_response();
    }
    if !crate::routes::owns_path(request.path()) {
        return plain(StatusCode::NOT_FOUND, "Not Found");
    }

    let mac = request.header("user-agent").is_some_and(|agent| agent.contains("Mac"));
    let mut props = crate::shared::anonymous(mac);
    props.insert("status", json!(404));
    (StatusCode::NOT_FOUND, inertia::render("noerd/Error", props)).into_response()
}

/// The application's own error page, outside noerd.
pub fn plain(status: StatusCode, message: &str) -> Response {
    let code = status.as_u16();
    let html = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{message}</title></head>\n<body><h1>{code}</h1><div>{message}</div></body>\n</html>\n"
    );

    (status, [("content-type", "text/html; charset=utf-8")], html).into_response()
}

/// PHP `abort($status)`: an empty JSON message for a request that wants JSON, else the error page.
pub fn abort(request: &Request, status: StatusCode) -> Response {
    if request.wants_json() {
        return (status, laravel::axum::Json(json!({ "message": "" }))).into_response();
    }
    page(status)
}
