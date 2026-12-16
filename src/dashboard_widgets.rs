//! The widgets of the apps page (PHP `DashboardWidgets`): what `app-configs/dashboard-widgets.yml` lists and a module
//! registered.

use serde_json::{Value, json};

use crate::app_configs::loader;
use crate::ctx::Ctx;

pub async fn present(ctx: &Ctx) -> laravel::Result<Vec<Value>> {
    let config = loader::root_file("dashboard-widgets");
    let mut widgets = Vec::new();

    for (index, widget) in config.get("widgets").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let Some(element) = widget.get("element").and_then(Value::as_str).filter(|element| !element.is_empty()) else {
            continue;
        };

        let mut apps: Vec<String> = widget.get("app").map(crate::routes::scalar).into_iter().collect();
        apps.extend(widget.get("apps").and_then(Value::as_array).into_iter().flatten().map(crate::routes::scalar));

        if let Some(policy) = widget.get("policy").map(crate::routes::scalar)
            && !crate::access::passes_gate(ctx, &policy).await?
        {
            continue;
        }
        if !apps.is_empty() && !crate::shell::can_use_app(ctx, &apps).await? {
            continue;
        }
        let Some(props) = crate::registry::shell::dashboard_widget_props(ctx, element).await? else {
            continue;
        };

        let size = |key: &str| widget.get(key).and_then(Value::as_i64).unwrap_or(1).max(1);
        widgets.push(json!({
            "key": format!("{index}-{element}"),
            "element": element,
            "width": size("width"),
            "height": size("height"),
            "props": props,
        }));
    }

    Ok(widgets)
}
