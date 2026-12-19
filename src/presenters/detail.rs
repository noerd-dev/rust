//! The `detail` prop of a resource's form (PHP `DetailPresenter`, `ResourceForm::detail()`).

use serde_json::{Map, Value, json};

use crate::cells::{self, Formatting};
use crate::ctx::Ctx;
use crate::link::{self, data_get, data_set};
use crate::resources::call::Call;
use crate::resources::definition::Operation;
use crate::resources::layout;
use crate::resources::{Record, ResourceError, gateway};
use crate::theme::{self, Theme};

pub const DISPLAY_THEME: &str = "display";

/// The URLs of a form; `base` is the route name the others hang off.
#[derive(Clone, Default)]
pub struct Urls {
    pub base: Option<String>,
    pub entries: Map<String, Value>,
}

fn text_of(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// The names of the fields a form writes (PHP `DetailPresenter::writableFields()`).
pub fn writable_fields(fields: &[Value]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    layout::walk(fields, &mut |field| {
        if let Some(name) = layout::field_name(field)
            && !layout::is_computed(field)
            && !link::truthy(field.get("readOnly"))
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    });
    names
}

/// PHP `DetailPresenter::offers()`.
pub async fn offers(call: &Call, operation: Operation) -> laravel::Result<bool> {
    call.offers(operation).await
}

fn stacked(mut block: Value) -> Value {
    block["theme"] = json!(theme::FALLBACK);
    block["cols"] = json!(12);
    let fields: Vec<Value> = block
        .get("fields")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|field| {
            if !field.is_object() {
                return field;
            }
            let mut field = if field.get("type").and_then(Value::as_str) == Some("block") { stacked(field) } else { field };
            field["span"] = json!(12);
            field
        })
        .collect();
    block["fields"] = Value::Array(fields);
    block
}

/// The form of a quick create: required fields and those marked `quickCreate`, one tab (PHP `quickCreate()`).
pub fn quick_create(layout: &Value) -> Value {
    let fields: Vec<Value> = layout
        .get("fields")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|field| field.get("required") == Some(&Value::Bool(true)) || field.get("quickCreate") == Some(&Value::Bool(true)))
        .cloned()
        .collect();
    let mut with_fields = layout.clone();
    with_fields["fields"] = Value::Array(fields);
    let mut stacked = stacked(with_fields);
    let fields: Vec<Value> = stacked["fields"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut field| {
            field["tab"] = json!(1);
            field
        })
        .collect();
    stacked["fields"] = Value::Array(fields);
    stacked["tabs"] = json!([]);
    stacked["actions"] = json!([]);
    stacked["relations"] = json!([]);
    stacked
}

fn undot(values: &Map<String, Value>) -> Map<String, Value> {
    let mut nested = Map::new();
    for (key, value) in values {
        data_set(&mut nested, key, value.clone());
    }
    nested
}

/// PHP `array_replace_recursive($base, $over)`.
fn replace_recursive(mut base: Map<String, Value>, over: &Map<String, Value>) -> Map<String, Value> {
    for (key, value) in over {
        match (base.get_mut(key), value) {
            (Some(Value::Object(inner)), Value::Object(given)) => {
                let merged = replace_recursive(std::mem::take(inner), given);
                *inner = merged;
            }
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    base
}

/// The options of the choice fields whose YAML names none (PHP `DetailPresenter::choiceOptions()`), and the
/// entries of a setup collection select (PHP `enrich()`), resolved ahead because both may ask the database.
pub async fn choice_options(ctx: &Ctx, fields: &[Value], call: Option<&Call>) -> laravel::Result<Vec<Value>> {
    let mut resolved = Vec::with_capacity(fields.len());
    for field in fields {
        let mut field = field.clone();
        if !field.is_object() {
            resolved.push(field);
            continue;
        }
        if field.get("type").and_then(Value::as_str) == Some("block") {
            let children = field.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
            field["fields"] = Value::Array(Box::pin(choice_options(ctx, &children, call)).await?);
            resolved.push(field);
            continue;
        }
        let kind = field.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
        if kind == "setupCollectionSelect" || crate::field_types::get(&kind).is_some_and(|ty| ty.target.ends_with("setup-collection-select")) {
            let (key, label, value) = layout::collection(&field).unwrap_or_else(|| (String::new(), "name".into(), None));
            let rows = crate::picklists::collection_options(ctx, &key, &label, value.as_deref()).await?;
            field[COLLECTION_OPTIONS] = Value::Array(rows.into_iter().map(|option| json!({ "value": option.get("value").map(crate::routes::scalar).unwrap_or_default(), "label": option.get("label").cloned().unwrap_or(Value::Null) })).collect());
        }
        if !matches!(kind.as_str(), "select" | "picklist" | "belongsToMany") || layout::option_rows(&field).is_some() {
            resolved.push(field);
            continue;
        }
        let options = match layout::picklist(&field) {
            Some(name) if crate::picklists::has(name) => crate::picklists::options(name, crate::picklists::PicklistCall::new(ctx)).await?.map(|rows| crate::picklists::normalize(&Value::Array(rows))),
            _ => match layout::field_name(&field).and_then(|name| call.and_then(|call| call.field(name))) {
                Some(declared) => declared.options_for(ctx).await?,
                None => None,
            },
        };
        if let Some(options) = options {
            field["options"] = Value::Array(options.into_iter().map(|option| json!({ "value": option.get("value").map(crate::routes::scalar).unwrap_or_default(), "label": option.get("label").cloned().unwrap_or(Value::Null) })).collect());
        }
        resolved.push(field);
    }
    Ok(resolved)
}

/// Where `choice_options` leaves the entries of a setup collection select for `enrich`.
const COLLECTION_OPTIONS: &str = "__collectionOptions";

/// Where `resolve_extras` leaves the extra props of a field type that reads the database for `field_entry`.
const RESOLVED_EXTRA: &str = "__extra";

/// The extra props of the fields whose type reads the database, resolved ahead of the synchronous presenting.
pub async fn resolve_extras(ctx: &Ctx, fields: &[Value], record: &Map<String, Value>) -> laravel::Result<Vec<Value>> {
    let mut resolved = Vec::with_capacity(fields.len());
    for field in fields {
        let mut field = field.clone();
        if field.get("type").and_then(Value::as_str) == Some("block") {
            let children = field.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
            field["fields"] = Value::Array(Box::pin(resolve_extras(ctx, &children, record)).await?);
        } else if let Some(resolver) = field.get("type").and_then(Value::as_str).and_then(crate::field_types::get).and_then(|definition| definition.async_resolver) {
            let extra = resolver(ctx, &field, record).await?;
            field[RESOLVED_EXTRA] = Value::Object(extra);
        }
        resolved.push(field);
    }
    Ok(resolved)
}

#[allow(clippy::too_many_arguments)]
pub async fn present(
    ctx: &Ctx,
    call: &Call,
    layout_yaml: Value,
    record: Map<String, Value>,
    model_id: Option<&str>,
    urls: Urls,
    read_only: bool,
    stored: Option<&Record>,
) -> Result<Value, ResourceError> {
    let mut layout = layout_yaml;
    // The YAML selects among the declared fields, it never unlocks one.
    layout["fields"] = Value::Array(layout::filter_fields(fields_of(&layout), &|field| layout::field_name(field).is_none_or(|name| call.declares(name))));
    if read_only {
        layout["theme"] = json!(DISPLAY_THEME);
    }
    let exists = model_id.is_some_and(|id| !id.is_empty());
    let quick = !exists && !read_only && layout.get("quickCreate") == Some(&Value::Bool(true));
    if quick {
        layout = quick_create(&layout);
    }
    let reachable = call.reaches(None).await?;
    let writable = !read_only && layout.get("readOnly") != Some(&Value::Bool(true));
    let can_save = writable && reachable && call.offers(if exists { Operation::Update } else { Operation::Create }).await?;
    let mut can_delete = writable && exists && reachable && call.offers(Operation::Delete).await?;
    if can_delete && let Some(stored) = stored {
        can_delete = call.resource.deletion_blocker(call, stored).await?.is_none();
    }
    if layout.get("theme").is_none_or(Value::is_null) {
        layout["theme"] = json!(theme::FALLBACK);
    }
    let theme_name = layout["theme"].clone();
    let fields = choice_options(ctx, layout.get("fields").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), Some(call)).await?;
    layout["fields"] = Value::Array(fields.clone());

    let mut record = record;
    if !exists {
        record = replace_recursive(undot(&layout::defaults(&fields)), &record);
    }
    for field in call.fields().iter().filter(|field| field.kind == "map") {
        let prefix = format!("{}.", field.name);
        if writable_fields(&fields).iter().any(|name| name.starts_with(&prefix)) {
            let value = match record.get(&field.name) {
                Some(Value::Object(map)) => Value::Object(map.clone()),
                _ => json!({}),
            };
            record.insert(field.name.clone(), value);
        }
    }

    let fields = resolve_extras(ctx, &fields, &record).await?;
    layout["fields"] = Value::Array(fields.clone());

    let mut shortcuts = Map::new();
    if can_save {
        shortcuts.insert("save".into(), json!(crate::config::shortcut("save")));
    }
    if can_delete {
        shortcuts.insert("delete".into(), json!(crate::config::shortcut("delete")));
    }
    let id = if exists { model_id.map(str::to_owned) } else { None };
    let offered = if read_only { None } else { Some(offered_actions(call, urls.entries.get("action").and_then(Value::as_str), urls.entries.get("dialog").and_then(Value::as_str)).await?) };
    let lookups = if exists { call.offered_lookups(true).await? } else { Vec::new() };
    let actions = actions(ctx, &layout, id.as_deref(), &record, offered.as_ref(), &lookups, urls.base.as_deref());
    let formatting = crate::formatting::of(ctx).await?;
    let relations = if exists { relations(ctx, call, &layout, id.as_deref().unwrap_or_default(), &record).await? } else { Vec::new() };
    let mut url_entries = urls.entries.clone();
    url_entries.remove("base");

    let t = |key: &str| ctx.t(key);
    Ok(json!({
        "page": {
            "id": format!("{}-{}", call.key(), id.clone().unwrap_or_else(|| "new".to_owned())),
            "resource": call.key(),
            "modelId": id,
            "readOnly": read_only,
            "quickCreate": quick,
            "canSave": can_save,
            "canDelete": can_delete,
            "showSave": can_save,
            "showDelete": can_delete,
            "saveLabel": text_of(layout.get("saveLabel")).map(|label| t(&label)),
            "saveConfirm": text_of(layout.get("saveConfirm")).map(|confirm| t(&confirm)),
            "deleteLabel": layout.get("deleteLabel").and_then(Value::as_str).map(t),
            "deleteMessage": t(layout.get("deleteMessage").and_then(Value::as_str).unwrap_or("Are you sure you want to delete this entry?")),
            "shortcuts": shortcuts,
            "theme": theme_name,
            "modalTitle": t(&layout.get("title").map(crate::routes::scalar).unwrap_or_default()),
            "description": text_of(layout.get("description")).map(|description| t(&description)),
            "actions": actions,
            "tools": Value::Array(Vec::new()),
            "poll": crate::presenters::list::poll_seconds(layout.get("poll")),
        },
        "form": {
            "tabs": tabs(ctx, &layout, id.as_deref(), &record),
            "panels": panels(ctx, &formatting, &layout, id.as_deref(), &record, !can_save),
            "relations": relations,
            "fields": if read_only { Vec::new() } else { writable_fields(&fields) },
            "currency": crate::presenters::currency_config(ctx).await?,
            "language": match layout.get("language").and_then(Value::as_str) {
                Some(language) => json!(language),
                None => json!(crate::presenters::selected_language(ctx).await?),
            },
        },
        "version": record.get("version").cloned().unwrap_or(Value::Null),
        // An empty PHP array: a new record without defaults.
        "record": if record.is_empty() { json!([]) } else { Value::Object(record.clone()) },
        "urls": url_entries,
    }))
}

/// The steps a form offers by name: URL, confirmation, whether it opens a dialog (PHP `offeredActions()`).
pub async fn offered_actions(call: &Call, action_template: Option<&str>, dialog_template: Option<&str>) -> laravel::Result<Map<String, Value>> {
    let mut offered = Map::new();
    let Some(action_template) = action_template else {
        return Ok(offered);
    };
    for action in call.actions() {
        let template = if action.opens_dialog() { dialog_template } else { Some(action_template) };
        if let Some(template) = template
            && action.needs_record
            && call.reaches(None).await?
            && call.permitted_for(action.permission).await?
        {
            let name = form_urlencoded::byte_serialize(action.name.as_bytes()).collect::<String>().replace('+', "%20");
            offered.insert(action.name.to_owned(), json!({ "url": template.replace(":action", &name).replace(":dialog", &name), "confirm": action.confirm, "dialog": action.opens_dialog() }));
        }
    }
    Ok(offered)
}

/// The buttons of a form (PHP `DetailPresenter::actions()`).
#[allow(clippy::too_many_arguments)]
pub fn actions(ctx: &Ctx, layout: &Value, model_id: Option<&str>, record: &Map<String, Value>, offered: Option<&Map<String, Value>>, lookups: &[String], base: Option<&str>) -> Vec<Value> {
    let values = json!({ "modelId": model_id, "record": record });
    let mut presented = Vec::new();
    for action in layout.get("actions").and_then(Value::as_array).into_iter().flatten() {
        if !action.is_object() || (model_id.is_none() && action.get("requiresId") != Some(&Value::Bool(false))) {
            continue;
        }
        let step = if action.get("route").is_some() { None } else { layout::step_name(action) };
        let mut url: Option<String> = None;
        let mut link_value: Option<Value> = None;
        if action.get("lookup").and_then(Value::as_str).is_some() {
            link_value = link::of_lookup(action, lookups, base, model_id, &values, &Map::new());
        } else if let Some(step) = step {
            let entry = offered.and_then(|offered| offered.get(step));
            url = if model_id.is_some() { entry.and_then(|entry| entry.get("url")).and_then(Value::as_str).map(str::to_owned) } else { None };
            if url.is_some() && entry.and_then(|entry| entry.get("dialog")) == Some(&Value::Bool(true)) {
                link_value = url.take().map(|url| json!({ "url": url, "modal": true, "newTab": false }));
            }
        } else {
            link_value = link::from_yaml(action, &values, "modal");
        }
        if link_value.is_none() && url.is_none() {
            continue;
        }
        let confirm = match step {
            Some(step) if url.is_some() => offered.and_then(|offered| offered.get(step)).and_then(|entry| entry.get("confirm")).cloned(),
            Some(_) => None,
            None => action.get("confirm").cloned(),
        };
        let confirm = confirm.filter(|confirm| link::truthy(Some(confirm))).map(|confirm| json!(ctx.t(&crate::routes::scalar(&confirm))));
        presented.push(json!({
            "label": ctx.t(&action.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "icon": action.get("icon").cloned().unwrap_or(Value::Null),
            "show": layout::conditions(action),
            "link": link_value,
            "url": url,
            "confirm": confirm,
        }));
    }
    presented
}

/// The tiles of related records (PHP `DetailPresenter::relations()`).
async fn relations(ctx: &Ctx, call: &Call, layout: &Value, model_id: &str, record: &Map<String, Value>) -> Result<Vec<Value>, ResourceError> {
    let tiles: Vec<&Value> = layout.get("relations").and_then(Value::as_array).into_iter().flatten().filter(|tile| tile.is_object()).collect();
    let mut presented = Vec::new();
    let values = json!({ "modelId": model_id, "record": record });
    for tile in tiles {
        let Some(route) = tile.get("route").and_then(Value::as_str).filter(|route| !route.is_empty()) else { continue };
        if crate::routes::has(route) && !crate::screen_access::allows_route(ctx, route).await? {
            continue;
        }
        let entry = json!({ "route": route, "arguments": tile.get("arguments").cloned().unwrap_or_else(|| json!([])) });
        let Some(target) = link::from_yaml(&entry, &values, "modal") else { continue };
        let count = match (tile.get("count"), tile.get("relation").and_then(Value::as_str)) {
            (Some(count), _) => crate::counts::resolve(ctx, Some(call), count, &values).await?,
            (None, Some(relation)) => relation_count(call, model_id, relation).await?.map_or(Value::Null, Value::from),
            (None, None) => Value::Null,
        };
        let key = tile.get("key").and_then(Value::as_str).map_or_else(|| format!("relation-{}", presented.len()), str::to_owned);
        presented.push(json!({
            "key": key,
            "label": ctx.t(&tile.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "icon": text_of(tile.get("icon")),
            "count": count,
            "url": target["url"],
            "show": layout::conditions(tile),
        }));
    }
    Ok(presented)
}

/// The number of related records of a has-many relation of the model (PHP `Resource::relationCount()`).
async fn relation_count(call: &Call, model_id: &str, relation: &str) -> laravel::Result<Option<i64>> {
    let Some(relation) = call.model.relation_named(relation).filter(|relation| relation.kind == crate::resources::RelationKind::HasMany) else {
        return Ok(None);
    };
    let mut query = laravel::db::table(relation.table.clone()).filter(laravel::db::col(relation.foreign_key.clone()).eq(model_id.parse::<i64>().unwrap_or_default()));
    if relation.tenant_scoped {
        query = query.filter(laravel::db::col("tenant_id").eq(call.tenant_id()));
    }
    Ok(Some(query.count().await? as i64))
}

fn fields_of(layout: &Value) -> &[Value] {
    layout.get("fields").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn tab_number(entry: &Value, key: &str) -> i64 {
    entry.get(key).and_then(|number| crate::format::numeric(number)).map_or(1, |number| number as i64)
}

fn hides_tab(tab: &Value, layout: &Value, model_id: Option<&str>) -> bool {
    if model_id.is_none() && link::truthy(tab.get("requiresId")) {
        return true;
    }
    let number = tab_number(tab, "number");
    number > 1 && tab.get("route").is_none() && !fields_of(layout).iter().any(|field| field.is_object() && tab_number(field, "tab") == number)
}

/// PHP `DetailPresenter::tabs()`.
pub fn tabs(ctx: &Ctx, layout: &Value, model_id: Option<&str>, record: &Map<String, Value>) -> Vec<Value> {
    let values = json!({ "modelId": model_id, "record": record });
    let mut tabs = Vec::new();
    for (index, tab) in layout.get("tabs").and_then(Value::as_array).into_iter().flatten().enumerate() {
        if !tab.is_object() || hides_tab(tab, layout, model_id) {
            continue;
        }
        let mut entry = json!({
            "key": format!("tab-{index}"),
            "label": ctx.t(&tab.get("label").map(crate::routes::scalar).unwrap_or_default()),
            "show": layout::conditions(tab),
            "count": Value::Null,
        });
        if tab.get("route").is_some() {
            if let Some(target) = link::from_yaml(tab, &values, "modal") {
                entry["kind"] = json!(if target["modal"] == json!(true) { "embed" } else { "link" });
                entry["url"] = target["url"].clone();
                tabs.push(entry);
            }
        } else if tab.get("number").is_some() {
            entry["kind"] = json!("panel");
            entry["number"] = json!(tab_number(tab, "number"));
            tabs.push(entry);
        }
    }
    tabs
}

/// PHP `DetailPresenter::panels()`.
pub fn panels(ctx: &Ctx, formatting: &Formatting, layout: &Value, model_id: Option<&str>, record: &Map<String, Value>, readonly: bool) -> Vec<Value> {
    let declared = layout.get("tabs").and_then(Value::as_array).filter(|tabs| !tabs.is_empty()).cloned().unwrap_or_else(|| vec![json!({ "number": 1 })]);
    let mut panels = Vec::new();
    for tab in &declared {
        if !tab.is_object() || tab.get("number").is_none() || tab.get("route").is_some() || hides_tab(tab, layout, model_id) {
            continue;
        }
        let number = tab_number(tab, "number");
        let mut panel = layout.clone();
        panel["fields"] = Value::Array(fields_of(layout).iter().filter(|field| field.is_object() && tab_number(field, "tab") == number).cloned().collect());
        if let Some(map) = panel.as_object_mut() {
            map.shift_remove("title");
            map.shift_remove("description");
        }
        panels.push(json!({
            "number": number,
            "show": layout::conditions(tab),
            "block": block(ctx, formatting, &panel, model_id, record, readonly),
        }));
    }
    panels
}

/// PHP `DetailPresenter::block()`.
pub fn block(ctx: &Ctx, formatting: &Formatting, layout: &Value, model_id: Option<&str>, record: &Map<String, Value>, readonly: bool) -> Value {
    let theme = theme::get(layout.get("theme").and_then(Value::as_str));
    let cols = layout.get("cols").map(crate::routes::scalar).unwrap_or_else(|| "12".to_owned());
    let mut numbered = 0;
    let mut entries = Vec::new();
    for (index, field) in fields_of(layout).iter().enumerate() {
        if !field.is_object() || field.get("show").is_some_and(|show| !link::truthy(Some(show))) {
            continue;
        }
        if field.get("type").and_then(Value::as_str) == Some("block") {
            let nested = json!({
                "title": field.get("title").cloned().unwrap_or(Value::Null),
                "description": field.get("description").cloned().unwrap_or(Value::Null),
                "fields": field.get("fields").cloned().unwrap_or_else(|| json!([])),
                "cols": field.get("cols").cloned().unwrap_or_else(|| json!(cols)),
                "theme": theme.name,
            });
            entries.push(json!({
                "kind": "block",
                "key": format!("block-{index}"),
                "span": if theme.full_width_rows { json!("full") } else { json!(span_of(field, 12)) },
                "show": layout::conditions(field),
                "block": block(ctx, formatting, &nested, model_id, record, readonly),
            }));
            continue;
        }
        let mut field = field.clone();
        if theme.numbers_rows && field.get("type").and_then(Value::as_str) != Some("spacer") {
            numbered += 1;
            if field.get("number").is_none_or(Value::is_null) {
                field["number"] = json!(numbered);
            }
        }
        if readonly {
            field["readOnly"] = json!(true);
        }
        entries.push(field_entry(ctx, formatting, field, theme, model_id, record, &index.to_string()));
    }
    let title = match layout.get("title") {
        Some(Value::Null) | None => Value::Null,
        Some(title) => json!(ctx.t(&crate::routes::scalar(title))),
    };
    let description = match layout.get("description") {
        Some(Value::Null) | None => Value::Null,
        Some(description) if description == &json!("") => Value::Null,
        Some(description) => json!(ctx.t(&crate::routes::scalar(description))),
    };
    json!({ "title": title, "description": description, "theme": theme.name, "cols": cols, "fields": entries })
}

fn span_of(field: &Value, default: i64) -> i64 {
    field.get("span").and_then(|span| crate::format::numeric(span)).map_or(default, |span| span as i64)
}

fn field_entry(ctx: &Ctx, formatting: &Formatting, mut field: Value, theme: &Theme, model_id: Option<&str>, record: &Map<String, Value>, index: &str) -> Value {
    let kind = field.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = layout::field_name(&field).map(str::to_owned);
    field["name"] = name.clone().map_or(Value::Null, Value::String);
    field["label"] = match field.get("label") {
        Some(Value::Null) | None => Value::Null,
        Some(label) => json!(ctx.t(&crate::routes::scalar(label))),
    };
    let highlighted = link::truthy(field.get("highlight"));
    let definition = crate::field_types::get(&kind);
    let resolved = match field.as_object_mut().and_then(|map| map.shift_remove(RESOLVED_EXTRA)) {
        Some(Value::Object(extra)) => Some(extra),
        _ => None,
    };
    let extra = resolved.or_else(|| definition.as_ref().and_then(|definition| definition.resolver.as_ref().map(|resolve| resolve(&field, record, model_id)))).unwrap_or_default();
    let element = definition.as_ref().map_or_else(|| "input".to_owned(), |definition| definition.element_name().to_owned());
    let module = definition.as_ref().map_or("noerd", |definition| if definition.target.contains("::") { definition.module() } else { "noerd" }).to_owned();
    let help = field.get("helpText").and_then(Value::as_str).filter(|help| !help.trim().is_empty()).map(|help| ctx.t(help));
    json!({
        "kind": "field",
        "key": format!("{}-{index}", name.clone().unwrap_or_else(|| kind.clone())),
        "type": kind,
        "name": name,
        "theme": theme.name,
        "span": if theme.full_width_rows { json!("full") } else { json!(span_of(&field, 3)) },
        "highlighted": highlighted,
        "show": layout::conditions(&field),
        "context": { "helpText": help, "translatable": kind.starts_with("translatable"), "highlighted": highlighted },
        "element": element,
        "module": module,
        "field": enrich(ctx, formatting, field, &element, theme, record),
        "extra": extra,
    })
}

fn enrich(ctx: &Ctx, formatting: &Formatting, mut field: Value, element: &str, theme: &Theme, record: &Map<String, Value>) -> Value {
    let kind = field.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut resolved = Map::new();
    if let Some(options) = field.as_object_mut().and_then(|map| map.shift_remove(COLLECTION_OPTIONS)) {
        resolved.insert("options".into(), options);
    }
    let rows = layout::option_rows(&field);
    if let Some(map) = field.as_object_mut() {
        map.shift_remove("options");
    }
    if let Some(rows) = rows {
        let translated = match rows {
            Value::Array(items) => Value::Array(items.into_iter().map(|option| translate_option(ctx, option)).collect()),
            Value::Object(items) => Value::Object(items.into_iter().map(|(key, option)| (key, translate_option(ctx, option))).collect()),
            other => other,
        };
        field["options"] = translated;
    }
    let _ = element;
    resolved.insert(
        "step".into(),
        match field.get("step") {
            Some(step) if kind == "number" && !step.is_null() && step != &json!("") => json!(crate::routes::scalar(step)),
            _ => Value::Null,
        },
    );
    if theme.text_only {
        let options = resolved.get("options").or_else(|| field.get("options")).cloned().unwrap_or_else(|| json!([]));
        resolved.insert("display".into(), display(ctx, formatting, &field, &options, record));
    }
    field["resolved"] = Value::Object(resolved);
    if let Some(placeholder) = field.get("placeholder").and_then(Value::as_str).map(str::to_owned) {
        field["placeholder"] = json!(ctx.t(&placeholder));
    }
    field
}

fn translate_option(ctx: &Ctx, option: Value) -> Value {
    match option {
        Value::Object(mut map) if map.contains_key("label") => {
            let label = crate::routes::scalar(&map["label"]);
            map.insert("label".into(), json!(ctx.t(&label)));
            Value::Object(map)
        }
        other => other,
    }
}

fn no_titles(_field: &str, _value: &Value) -> Option<String> {
    None
}

/// A field as text (PHP `DetailPresenter::display()`).
fn display(ctx: &Ctx, formatting: &Formatting, field: &Value, options: &Value, record: &Map<String, Value>) -> Value {
    let kind = field.get("type").and_then(Value::as_str).unwrap_or("text");
    let source = Value::Object(record.clone());
    let mut value = field.get("field").and_then(Value::as_str).and_then(|path| data_get(&source, path)).cloned().unwrap_or(Value::Null);
    if kind.starts_with("translatable") && let Value::Object(entries) = &value {
        value = entries.get(&formatting.content_language).cloned().unwrap_or(Value::Null);
    }
    let format = match kind {
        "currency" => "currency",
        "checkbox" => "boolean",
        "select" | "picklist" | "setupCollectionSelect" => "select",
        "textarea" | "translatableTextarea" => "multiline",
        "phone" | "email" | "date" | "time" | "number" => kind,
        "datetime" => "datetime",
        _ => "text",
    };
    let typed = |kind: &str| {
        let mut column = Map::new();
        column.insert("type".into(), json!(kind));
        cells::format(&value, &column, formatting, &no_titles)
    };
    let text = match format {
        "currency" | "date" | "datetime" | "time" => typed(format),
        "boolean" => typed("bool"),
        "select" => ctx.t(&cells::badge_label(&value, options)),
        _ => cells::text(&value),
    };
    let phone = if format == "phone" {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() { String::new() } else { format!("{}{digits}", if text.trim().starts_with('+') { "+" } else { "" }) }
    } else {
        String::new()
    };
    json!({ "format": format, "text": text, "phone": phone })
}

/// The `detail` prop of a resource form page (PHP `ResourceForm::detail()`).
pub async fn of_form(ctx: &Ctx, call: &Call, route: &str, model_id: Option<&str>, read_only: bool, scope: &Map<String, Value>, query: &Map<String, Value>) -> Result<Value, ResourceError> {
    let (record, stored) = match model_id {
        None => {
            let mut given = query.clone();
            given.extend(scope.clone());
            let mut record = call.resource.defaults(call, &given).await?;
            record.extend(scope.clone());
            (record, None)
        }
        Some(id) => {
            let identifier = gateway::id_identifier(id);
            let stored = gateway::get(call, &identifier).await?;
            (gateway::shape(call, &stored).await?, Some(stored))
        }
    };
    let urls = form_urls(route, model_id, scope, read_only);
    let layout = call.context.layout.clone().unwrap_or_else(|| call.detail_config());
    let mut detail = present(ctx, call, layout, record, model_id, urls, read_only, stored.as_ref()).await?;
    detail["answer"] = Value::Null;
    let watch: Vec<&str> = if read_only { Vec::new() } else { call.resource.reactions() };
    detail["form"]["watch"] = json!(watch);
    detail["urls"]["change"] = if watch.is_empty() { Value::Null } else { link::url(&format!("{route}.changed"), scope).map_or(Value::Null, Value::String) };
    Ok(detail)
}

/// PHP `ResourceForm::urls()`.
pub fn form_urls(route: &str, model_id: Option<&str>, scope: &Map<String, Value>, read_only: bool) -> Urls {
    let with = |extra: &[(&str, &str)]| {
        let mut arguments = Map::new();
        if let Some(id) = model_id {
            arguments.insert("modelId".into(), json!(id));
        }
        for (key, value) in extra {
            arguments.insert((*key).into(), json!(value));
        }
        arguments.extend(scope.clone());
        arguments
    };
    let url = |name: &str, arguments: Map<String, Value>| link::url(&format!("{route}.{name}"), &arguments).map_or(Value::Null, Value::String);
    let mut entries = Map::new();
    entries.insert("action".into(), if read_only || model_id.is_none() { Value::Null } else { url("action", with(&[("action", ":action")])) });
    entries.insert("dialog".into(), if read_only || model_id.is_none() { Value::Null } else { url("dialog", with(&[("dialog", ":dialog")])) });
    entries.insert(
        "save".into(),
        match (read_only, model_id) {
            (true, _) => Value::Null,
            (false, None) => url("store", scope.clone()),
            (false, Some(_)) => url("update", with(&[])),
        },
    );
    entries.insert("destroy".into(), if read_only || model_id.is_none() { Value::Null } else { url("destroy", with(&[])) });
    entries.insert("index".into(), url("index", scope.clone()));
    Urls { base: Some(route.to_owned()), entries }
}
