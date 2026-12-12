//! The error page (`noerd/Error`) of what the router finds nowhere.

use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::inertia;
use serde_json::{Value, json};

pub fn page(status: StatusCode) -> Response {
    (status, inertia::render("noerd/Error", json!({ "status": status.as_u16() }))).into_response()
}

/// A URL no route answers: noerd-php renders it without a session, for nobody.
pub async fn not_found(request: Request) -> Response {
    let mac = request.header("user-agent").is_some_and(|agent| agent.contains("Mac"));
    let mut props = crate::shared::anonymous(mac);
    if let Value::Object(map) = &mut props {
        map.insert("status".to_owned(), json!(404));
    }
    (StatusCode::NOT_FOUND, inertia::render("noerd/Error", props)).into_response()
}
