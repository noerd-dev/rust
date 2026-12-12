//! The props of a detail (PHP `DetailPresenter`): the page around the form,
//! its tabs and panels of fields, the record and the URLs it writes to.

use laravel::db::{self, col};
use laravel::inertia::ValidationErrors;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::link::{data_get, truthy};

/// The prefix a layout may bind its field names with.
const ROOT: &str = "detailData.";
const UNBOUND_TYPES: [&str; 2] = ["button", "spacer"];

pub fn unbind(name: &str) -> &str {
    name.strip_prefix(ROOT).unwrap_or(name)
}

fn fields(layout: &Value) -> Vec<Value> {
    layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Every field of $fields, nested blocks included.
fn walk(fields: &[Value], visit: &mut dyn FnMut(&Value)) {
    for field in fields.iter().filter(|field| field.is_object()) {
        if field.get("type").and_then(Value::as_str) == Some("block") {
            walk(field.get("fields").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), visit);
        } else {
            visit(field);
        }
    }
}

/// The names a form sends back (PHP `writableFields`).
pub fn writable_fields(layout: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();

    walk(&fields(layout), &mut |field| {
        let kind = field.get("type").and_then(Value::as_str).unwrap_or_default();
        let Some(name) = field.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()) else {
            return;
        };
        if UNBOUND_TYPES.contains(&kind) || truthy(field.get("readonly")) || name.starts_with("computedValues.") {
            return;
        }
        let name = unbind(name).to_owned();
        if !names.contains(&name) {
            names.push(name);
        }
    });

    names
}

/// The errors of $data against the rules of $layout's fields: `required`
/// and the format of an `email` field, in Laravel's English messages.
pub fn validate(ctx: &Ctx, layout: &Value, data: &Map<String, Value>) -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    let data = Value::Object(data.clone());

    walk(&fields(layout), &mut |field| {
        let Some(name) = field.get("name").and_then(Value::as_str).map(unbind) else {
            return;
        };
        let label = ctx.t(&field.get("label").map(crate::routes::scalar).unwrap_or_else(|| name.replace('_', " ")));
        let value = data_get(&data, name);
        let empty = match value {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.trim().is_empty(),
            Some(Value::Array(items)) => items.is_empty(),
            _ => false,
        };

        if truthy(field.get("required")) && empty {
            errors.add(name, format!("The {label} field is required."));
            return;
        }

        if field.get("type").and_then(Value::as_str) == Some("email")
            && let Some(Value::String(text)) = value
            && !text.trim().is_empty()
            && !is_email(text.trim())
        {
            errors.add(name, format!("The {label} field must be a valid email address."));
        }
    });

    errors
}

fn is_email(text: &str) -> bool {
    match text.split_once('@') {
        Some((local, domain)) => !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !text.contains(char::is_whitespace),
        None => false,
    }
}

/// The detail props of the record $record of the resource $key.
pub async fn present(ctx: &Ctx, key: &str, layout: &Value, record: Map<String, Value>, model_id: Option<&str>, urls: Value, read_only: bool) -> laravel::Result<Value> {
    let layout = if read_only { displayed(layout.clone()) } else { layout.clone() };
    let exists = model_id.is_some_and(|id| !id.is_empty());
    let writes = ctx.profile().await?.as_deref() != Some("READ_ONLY") || ctx.is_super_admin();
    let can_save = !read_only && writes;
    let can_delete = !read_only && exists && writes;
    let theme = crate::theme::of_layout(&layout);
    let record = if exists { record } else { with_defaults(&layout, record) };
    let values = json!({ "modelId": model_id, "record": record });

    let mut shortcuts = Map::new();
    if can_save {
        shortcuts.insert("save".to_owned(), json!(crate::config::shortcut("save")));
    }
    if can_delete {
        shortcuts.insert("delete".to_owned(), json!(crate::config::shortcut("delete")));
    }

    let record_value = Value::Object(record.clone());
    let tabs = tabs(ctx, &layout, model_id, &values);
    let panels = panels(ctx, &layout, model_id, &record_value, !can_save).await?;

    Ok(json!({
        "page": {
            "id": format!("{key}-{}", if exists { model_id.unwrap_or_default() } else { "new" }),
            "resource": key,
            "modelId": if exists { model_id } else { None },
            "readOnly": read_only,
            "canSave": can_save,
            "canDelete": can_delete,
            "showSave": can_save,
            "showDelete": can_delete,
            "deleteLabel": null,
            "deleteMessage": ctx.t("Are you sure you want to delete this entry?"),
            "shortcuts": shortcuts,
            "theme": theme,
            "modalTitle": ctx.t(&layout.get("title").map(crate::routes::scalar).unwrap_or_default()),
            "actions": actions(ctx, &layout, model_id, &values),
        },
        "form": {
            "tabs": tabs,
            "panels": panels,
            "fields": if read_only { Vec::new() } else { writable_fields(&layout) },
            "currency": currency(),
            "language": language(ctx).await?,
        },
        "version": record.get("version").cloned().unwrap_or(Value::Null),
        "record": if record.is_empty() { json!([]) } else { Value::Object(record) },
        "urls": urls,
    }))
}

/// The form props of a settings page (PHP `FormPresenter::present`).
pub async fn present_form(ctx: &Ctx, key: &str, layout: &Value, values: Map<String, Value>, save_url: Option<String>, can_save: bool) -> laravel::Result<Value> {
    let record = Value::Object(values.clone());
    let panels = panels(ctx, layout, None, &record, !can_save).await?;
    let mut shortcuts = Map::new();
    if can_save {
        shortcuts.insert("save".to_owned(), json!(crate::config::shortcut("save")));
    }

    Ok(json!({
        "page": {
            "id": key,
            "resource": "",
            "modelId": null,
            "canSave": can_save,
            "canDelete": false,
            "showSave": can_save,
            "showDelete": false,
            "deleteLabel": null,
            "deleteMessage": "",
            "shortcuts": shortcuts,
            "theme": crate::theme::of_layout(layout),
            "modalTitle": ctx.t(&layout.get("title").map(crate::routes::scalar).unwrap_or_default()),
            "actions": [],
        },
        "form": {
            "tabs": [],
            "panels": panels,
            "fields": writable_fields(layout),
            "currency": currency(),
            "language": language(ctx).await?,
        },
        "version": null,
        "record": values,
        "urls": { "save": save_url, "destroy": null, "index": null },
    }))
}

fn displayed(mut layout: Value) -> Value {
    if let Some(map) = layout.as_object_mut() {
        map.insert("theme".to_owned(), json!("display"));
        if let Some(Value::Array(fields)) = map.get_mut("fields") {
            for field in fields.iter_mut().filter(|field| field.is_object()) {
                *field = displayed(field.clone());
            }
        }
    }
    layout
}

/// A new record starts with the defaults its fields declare.
fn with_defaults(layout: &Value, record: Map<String, Value>) -> Map<String, Value> {
    let mut defaults = Map::new();

    walk(&fields(layout), &mut |field| {
        let Some(name) = field.get("name").and_then(Value::as_str).map(unbind) else {
            return;
        };
        if let Some(default) = field.get("default") {
            crate::link::data_set(&mut defaults, name, default.clone());
        } else if field.get("type").and_then(Value::as_str) == Some("select")
            && field.get("placeholder").is_none()
            && let Some(first) = field.get("options").and_then(Value::as_array).and_then(|options| options.first())
        {
            let value = first.get("value").cloned().unwrap_or_else(|| first.clone());
            crate::link::data_set(&mut defaults, name, value);
        }
    });

    for (key, value) in record {
        defaults.insert(key, value);
    }
    defaults
}

fn currency() -> Value {
    json!({ "code": "EUR", "symbol": "€", "decimal_separator": ",", "thousands_separator": ".", "symbol_position": "after" })
}

/// The content language a form edits translatable fields in: the tenant's default language.
/// The content language a person works in: the one chosen in the session,
/// otherwise the tenant's default (PHP `SetupLanguage::selectedCode`).
pub async fn content_language(ctx: &Ctx) -> laravel::Result<String> {
    if let Some(code) = ctx.session.get::<String>("selectedLanguage") {
        return Ok(code);
    }
    Ok(language(ctx).await?.as_str().unwrap_or("en").to_owned())
}

pub async fn language(ctx: &Ctx) -> laravel::Result<Value> {
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(Value::Null);
    };

    let code: Option<String> = db::table("setup_languages")
        .filter(col("tenant_id").eq(tenant_id) & col("is_default").eq(true))
        .order_by("sort_order")
        .value("code")
        .await?;

    Ok(code.map_or(Value::Null, Value::String))
}

/// The visibility conditions of $entry (`showIf`, `showIfNot`).
pub fn conditions(entry: &Value) -> Value {
    let mut conditions = Vec::new();

    for (key, negate) in [("showIf", false), ("showIfNot", true)] {
        match entry.get(key) {
            Some(Value::String(path)) if !path.is_empty() => conditions.push(json!({ "path": clean_path(path), "value": null, "negate": negate })),
            Some(condition @ Value::Object(_)) if condition.get("field").is_some() => conditions.push(json!({
                "path": clean_path(&crate::routes::scalar(&condition["field"])),
                "value": condition.get("value").map(crate::routes::scalar).unwrap_or_default(),
                "negate": negate,
            })),
            _ => {}
        }
    }

    if conditions.is_empty() { Value::Null } else { Value::Array(conditions) }
}

fn clean_path(path: &str) -> String {
    let cleaned: String = path.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').collect();
    unbind(&cleaned).to_owned()
}

fn renders(tab: &Value, model_id: Option<&str>) -> bool {
    if truthy(tab.get("requiresId")) && model_id.is_none_or(str::is_empty) {
        return false;
    }

    tab.get("routeExists").and_then(Value::as_str).is_none_or(crate::routes::has)
}

fn actions(ctx: &Ctx, layout: &Value, model_id: Option<&str>, values: &Value) -> Vec<Value> {
    layout
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|action| action.is_object())
        .filter(|action| model_id.is_some() || action.get("requiresId") == Some(&Value::Bool(false)))
        .filter_map(|action| {
            let link = crate::link::from_yaml(action, values, "")?;
            Some(json!({
                "label": ctx.t(&action.get("label").map(crate::routes::scalar).unwrap_or_default()),
                "heroicon": action.get("heroicon").cloned().unwrap_or(Value::Null),
                "show": conditions(action),
                "link": link,
                "confirm": action.get("confirm").filter(|confirm| truthy(Some(confirm))).map(|confirm| ctx.t(&crate::routes::scalar(confirm))),
            }))
        })
        .collect()
}

fn tabs(ctx: &Ctx, layout: &Value, model_id: Option<&str>, values: &Value) -> Vec<Value> {
    let mut tabs = Vec::new();

    for (index, tab) in layout.get("tabs").and_then(Value::as_array).into_iter().flatten().enumerate() {
        if !tab.is_object() || !renders(tab, model_id) {
            continue;
        }
        let mut entry = json!({
            "key": format!("tab-{index}"),
            "label": ctx.t(&tab.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "show": conditions(tab),
        });

        if tab.get("modalRoute").is_some() || tab.get("route").is_some() {
            if let Some(link) = crate::link::from_yaml(tab, values, "") {
                let modal = link.get("modal").and_then(Value::as_bool).unwrap_or(false);
                entry["kind"] = json!(if modal { "embed" } else { "link" });
                entry["url"] = link["url"].clone();
                tabs.push(entry);
            }
        } else if let Some(number) = tab.get("number").and_then(Value::as_i64) {
            entry["kind"] = json!("panel");
            entry["number"] = json!(number);
            tabs.push(entry);
        }
    }

    tabs
}

async fn panels(ctx: &Ctx, layout: &Value, model_id: Option<&str>, record: &Value, readonly: bool) -> laravel::Result<Vec<Value>> {
    let tabs = match layout.get("tabs").and_then(Value::as_array) {
        Some(tabs) if !tabs.is_empty() => tabs.clone(),
        _ => vec![json!({ "number": 1 })],
    };
    let all = fields(layout);
    let mut panels = Vec::new();

    for tab in tabs {
        let Some(number) = tab.get("number").and_then(Value::as_i64) else {
            continue;
        };
        if tab.get("modalRoute").is_some() || tab.get("route").is_some() || !renders(&tab, model_id) {
            continue;
        }

        let mut panel = layout.as_object().cloned().unwrap_or_default();
        panel.insert(
            "fields".to_owned(),
            Value::Array(all.iter().filter(|field| field.is_object() && field.get("tab").and_then(Value::as_i64).unwrap_or(1) == number).cloned().collect()),
        );
        panel.remove("title");
        panel.remove("description");

        panels.push(json!({
            "number": number,
            "show": conditions(&tab),
            "block": block(ctx, &Value::Object(panel), model_id, record, readonly, None).await?,
        }));
    }

    Ok(panels)
}

fn block<'a>(ctx: &'a Ctx, layout: &'a Value, model_id: Option<&'a str>, record: &'a Value, readonly: bool, inherited: Option<&'a str>) -> crate::shell::BoxFuture<'a, laravel::Result<Value>> {
    Box::pin(async move {
        let theme_name = layout.get("theme").and_then(Value::as_str).or(inherited);
        let theme = crate::theme::get(theme_name);
        let cols = layout.get("cols").map(crate::routes::scalar).unwrap_or_else(|| "12".to_owned());
        let mut numbered = 0;
        let mut entries = Vec::new();

        for (index, field) in fields(layout).into_iter().enumerate() {
            if !field.is_object() || field.get("show").is_some_and(|show| !truthy(Some(show))) {
                continue;
            }

            if field.get("type").and_then(Value::as_str) == Some("block") {
                let nested = json!({
                    "title": field.get("title"),
                    "description": field.get("description"),
                    "fields": field.get("fields").cloned().unwrap_or(json!([])),
                    "cols": field.get("cols").cloned().unwrap_or(json!(cols)),
                    "theme": field.get("theme").cloned().unwrap_or(json!(theme.name)),
                });
                entries.push(json!({
                    "kind": "block",
                    "key": format!("block-{index}"),
                    "span": if theme.full_width_rows { json!("full") } else { json!(field.get("colspan").and_then(Value::as_i64).unwrap_or(12)) },
                    "show": conditions(&field),
                    "block": block(ctx, &nested, model_id, record, readonly, None).await?,
                }));
                continue;
            }

            let field_theme = crate::theme::get(field.get("theme").and_then(Value::as_str).or(Some(theme.name)));
            let mut field = field;
            if field_theme.numbers_rows && field.get("type").and_then(Value::as_str) != Some("spacer") {
                numbered += 1;
                if field.get("number").is_none() {
                    field["number"] = json!(numbered);
                }
            }
            if readonly {
                field["readonly"] = json!(true);
            }

            entries.push(crate::fields::present(ctx, field, field_theme, model_id, record, &index.to_string()).await?);
        }

        Ok(json!({
            "title": layout.get("title").filter(|title| !title.is_null()).map(|title| ctx.t(&crate::routes::scalar(title))),
            "description": layout.get("description").map(crate::routes::scalar).filter(|text| !text.is_empty()).map(|text| ctx.t(&text)),
            "theme": theme.name,
            "cols": cols,
            "fields": entries,
        }))
    })
}
