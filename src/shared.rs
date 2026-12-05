//! The props noerd shares with every page: `noerd` and `noerdTranslations`.

use laravel::http::Request;
use laravel::inertia::{self, Props, props};
use serde_json::{Value, json};

use crate::screens::{Cx, FRAME_PATH};

/// The shared props of a noerd page. Call it from the application's
/// `HandleInertiaRequests::share`.
pub async fn shared_props(request: &Request) -> laravel::Result<Props> {
    let cx = Cx::root(request).await?;
    let locale = crate::i18n::locale(&cx.session);

    Ok(props! {
        errors => json!({}),
        noerd => inertia::lazy(async move || noerd(cx).await),
        noerdTranslations => inertia::once(async move || Value::Object(crate::i18n::catalogue(&locale))),
    })
}

async fn noerd(cx: Cx) -> laravel::Result<Value> {
    let shell = crate::shell::shell(&cx).await?;

    Ok(json!({
        "locale": crate::i18n::locale(&cx.session),
        "authenticated": cx.user.is_some(),
        "appName": laravel::config().app.name.clone(),
        "branding": {
            "logo": null,
            "authBackgroundImage": null,
            "authBackgroundVideo": null,
            "authBackgroundVideoType": null,
        },
        "shell": shell,
        "shortcuts": {
            "search_focus": { "shortcut": "s", "badge": "s" },
            "new_entry": { "shortcut": "n", "badge": "n" },
            "save": { "shortcut": "ctrl+enter", "badge": "Ctrl+↵" },
            "delete": { "shortcut": "ctrl+backspace", "badge": "Ctrl+⌫" },
        },
        "modal": crate::modal::shared_state(&cx.session),
        "upload": { "maxFileSize": 102_400 },
        "paths": { "screen": FRAME_PATH },
    }))
}
