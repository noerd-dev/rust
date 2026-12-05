//! The chrome of a page or detail — page bar, tabs, form blocks, fields,
//! actions, embedded lists, widgets and the relation box — as plain data for
//! the client (PHP `DetailPresenter`). Every decision that reads server state
//! is taken here; the client only lays the result out.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::fields::{self, FieldType};
use crate::i18n::translate;
use crate::screens::{BoxFuture, Cx, object, scalar_string};
use crate::theme::{self, Theme};

/// What a screen adds to its form: the options and placeholders the YAML names
/// by method (`picklistField`, `optionsMethod`, `placeholdersMethod`), and
/// props of screen-rendered fields of its own.
pub trait Hooks: Send + Sync {
    /// Option rows `(value, label)` of the method $method.
    fn options<'a>(&'a self, cx: &'a Cx, method: &'a str) -> BoxFuture<'a, laravel::Result<Vec<(String, String)>>> {
        let _ = (cx, method);
        Box::pin(async { Ok(Vec::new()) })
    }

    /// The insertable placeholders of a rich-text field: token → label.
    fn placeholders(&self, cx: &Cx, method: &str) -> Vec<(String, String)> {
        let _ = (cx, method);
        Vec::new()
    }

    /// Mount params of a screen-rendered field the screen fills itself
    /// (`stageProgress`); `None` uses the field type's own.
    fn field_props<'a>(&'a self, cx: &'a Cx, field: &'a Value) -> BoxFuture<'a, laravel::Result<Option<Map<String, Value>>>> {
        let _ = (cx, field);
        Box::pin(async { Ok(None) })
    }

    /// URLs the YAML actions name by key (`url: pdf`).
    fn action_urls(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        Map::new()
    }
}

pub struct NoHooks;

impl Hooks for NoHooks {}

/// The value at the dotted $path of $data (`billingAddress.country_code`).
pub fn data_get(data: &Value, path: &str) -> Value {
    path.split('.').try_fold(data, |value, key| match value {
        Value::Object(map) => map.get(key),
        Value::Array(list) => key.parse::<usize>().ok().and_then(|index| list.get(index)),
        _ => None,
    })
    .cloned()
    .unwrap_or(Value::Null)
}

/// Set the value at the dotted $path of $data, creating objects on the way.
pub fn data_set(data: &mut Value, path: &str, value: Value) {
    let mut current = data;
    let keys: Vec<&str> = path.split('.').collect();
    for (index, key) in keys.iter().enumerate() {
        if !current.is_object() {
            *current = Value::Object(Map::new());
        }
        let map = current.as_object_mut().expect("an object");
        if index == keys.len() - 1 {
            map.insert((*key).to_owned(), value);
            return;
        }
        current = map.entry((*key).to_owned()).or_insert_with(|| Value::Object(Map::new()));
    }
}

fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// $map as JSON, the empty map as `[]` (what PHP sends for an empty array).
pub fn map_value(map: Map<String, Value>) -> Value {
    if map.is_empty() { json!([]) } else { Value::Object(map) }
}

/// The YAML `$modelId` / `$property` placeholders of $arguments, resolved.
pub fn arguments(cx: &Cx, arguments: Option<&Value>, model_id: &Value) -> Map<String, Value> {
    let Some(Value::Object(map)) = arguments else {
        return Map::new();
    };

    map.iter()
        .map(|(key, value)| {
            let resolved = match value.as_str().and_then(|text| text.strip_prefix('$')) {
                Some("modelId") => model_id.clone(),
                Some(property) => cx.state.get(property).cloned().unwrap_or_else(|| value.clone()),
                None => value.clone(),
            };
            (key.clone(), resolved)
        })
        .collect()
}

/// The structured `showIf` / `showIfNot` conditions of an entry.
pub fn conditions(entry: &Value) -> Value {
    let mut conditions = Vec::new();
    let clean = |path: &str| path.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').collect::<String>();

    for (key, negate) in [("showIf", false), ("showIfNot", true)] {
        match entry.get(key) {
            Some(Value::String(path)) if !path.is_empty() => conditions.push(json!({ "path": clean(path), "value": null, "negate": negate })),
            Some(condition @ Value::Object(_)) if condition.get("field").is_some() => conditions.push(json!({
                "path": clean(&scalar_string(&condition["field"])),
                "value": scalar_string(condition.get("value").unwrap_or(&Value::Null)),
                "negate": negate,
            })),
            _ => {}
        }
    }

    if conditions.is_empty() { Value::Null } else { Value::Array(conditions) }
}

fn tab_renders(tab: &Value, model_id: &Value) -> bool {
    !(tab.get("requiresId").and_then(Value::as_bool) == Some(true) && blank(model_id))
        && tab.get("viewExists").and_then(Value::as_str).is_none_or(crate::screens::exists)
}

fn modal_route(config: &Value) -> Option<String> {
    text_of(config, "modalRoute").filter(|route| crate::screens::route(route).is_some())
}

/// The route URL of the named screen route $name, filled with $params.
fn route_url(cx: &Cx, name: &str, params: &Map<String, Value>) -> Option<String> {
    crate::screens::route_url(name, params).map(|path| cx.url(&path))
}

/// The capabilities of the screen behind the chrome.
#[derive(Clone, Copy)]
pub struct Abilities {
    pub can_save: bool,
    pub can_delete: bool,
    pub has_store: bool,
    pub has_delete: bool,
    pub list_host: bool,
}

impl Default for Abilities {
    fn default() -> Self {
        Self { can_save: true, can_delete: true, has_store: true, has_delete: true, list_host: false }
    }
}

pub struct Presenter<'a> {
    cx: &'a Cx,
    hooks: &'a dyn Hooks,
    child_keys: HashMap<String, usize>,
    write_denied: bool,
}

impl<'a> Presenter<'a> {
    pub fn new(cx: &'a Cx, hooks: &'a dyn Hooks) -> Self {
        Self { cx, hooks, child_keys: HashMap::new(), write_denied: false }
    }

    pub fn write_denied(mut self, denied: bool) -> Self {
        self.write_denied = denied;
        self
    }

    fn t(&self, key: &str) -> String {
        translate(self.cx, key)
    }

    /// The page chrome (`x-noerd::page` + the delete/save bar).
    pub async fn chrome(&mut self, layout: &Value, abilities: Abilities) -> laravel::Result<Value> {
        let cx = self.cx;
        let read_blocked = cx.bool("objectReadBlocked");
        let mut shortcuts = Map::new();
        if abilities.has_store && abilities.can_save && !read_blocked {
            shortcuts.insert("save".to_owned(), json!("ctrl+enter"));
        }
        if !read_blocked {
            shortcuts.insert("delete".to_owned(), json!("ctrl+backspace"));
        }

        let theme = theme::get(Some(theme::of_layout(layout)));
        let model_id = cx.get("modelId").clone();
        let quick_create = cx.bool("quickCreate");
        let embedded = cx.bool("embedded");
        let actions = if read_blocked || quick_create || embedded { Vec::new() } else { self.actions(layout, &model_id) };
        let settings = settings(cx).await;

        Ok(json!({
            "id": cx.id,
            "embedded": embedded,
            "disableModal": cx.bool("disableModal"),
            "objectReadBlocked": read_blocked,
            "quickCreate": quick_create,
            "modelId": model_id,
            "canSave": abilities.can_save,
            "canDelete": abilities.can_delete,
            "canWrite": true,
            "canCreate": true,
            "shortcuts": shortcuts,
            "deleteMessage": self.t("Are you sure you want to delete this entry?"),
            "theme": theme.name,
            "buttonClasses": theme.button_classes,
            "modalTitle": self.t(&text_of(layout, "title").unwrap_or_default()),
            "bodyPadding": !abilities.list_host,
            "hasCurrentTab": cx.state.contains_key("currentTab"),
            "positions": {
                "theme": theme.positions(),
                "currency": settings.as_ref().map_or("EUR".to_owned(), |settings| settings.currency.clone()),
                "locale": settings.as_ref().and_then(|settings| settings.locale.clone()).unwrap_or_else(|| "en-US".to_owned()),
            },
            "showDelete": !blank(&model_id),
            "showSave": true,
            "deleteLabel": null,
            "actions": actions,
        }))
    }

    /// The tab bar, the panels with their form block, or the quick-create block.
    pub async fn form(&mut self, layout: &Value, model_id: &Value, quick_create: bool) -> laravel::Result<Value> {
        let settings = settings(self.cx).await;
        let currency = settings.as_ref().map_or("EUR".to_owned(), |settings| settings.currency.clone());
        let mut form = object(json!({
            "quickCreate": quick_create,
            "tabs": [],
            "panels": [],
            "quickBlock": null,
            "currency": currency_config(&currency),
            "language": crate::setup::selected_language(self.cx).await,
        }));

        let fields = layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();

        if quick_create {
            let quick: Vec<Value> = fields
                .iter()
                .filter(|field| field.get("required").and_then(Value::as_bool) == Some(true) || field.get("quickCreate").and_then(Value::as_bool) == Some(true))
                .map(|field| {
                    let mut field = field.clone();
                    field["colspan"] = json!(12);
                    field
                })
                .collect();
            let mut quick_layout = layout.as_object().cloned().unwrap_or_default();
            quick_layout.insert("fields".to_owned(), json!(quick));
            quick_layout.insert("cols".to_owned(), json!(12));
            for key in ["tabs", "title", "description"] {
                quick_layout.remove(key);
            }
            form.insert("quickBlock".to_owned(), self.block(&Value::Object(quick_layout), model_id, true, None).await?);

            return Ok(Value::Object(form));
        }

        form.insert("tabs".to_owned(), json!(self.tabs(layout, model_id)));

        let tabs = layout.get("tabs").and_then(Value::as_array).filter(|tabs| !tabs.is_empty()).cloned().unwrap_or_else(|| vec![json!({ "number": 1 })]);
        let mut panels = Vec::new();
        for tab in tabs {
            if tab.get("modalRoute").is_some() || tab.get("modalComponent").is_some() || tab.get("number").is_none() || !tab_renders(&tab, model_id) {
                continue;
            }

            let number = crate::screens::as_int(&tab["number"]).unwrap_or(1);
            let tab_fields: Vec<Value> = fields.iter().filter(|field| field.get("tab").and_then(crate::screens::as_int).unwrap_or(1) == number).cloned().collect();
            let mut tab_layout = layout.as_object().cloned().unwrap_or_default();
            tab_layout.insert("fields".to_owned(), json!(tab_fields));
            if number != 1 {
                tab_layout.remove("title");
                tab_layout.remove("description");
            }

            panels.push(json!({
                "number": number,
                "show": conditions(&tab),
                "block": self.block(&Value::Object(tab_layout), model_id, number == 1, None).await?,
            }));
        }
        form.insert("panels".to_owned(), json!(panels));

        Ok(Value::Object(form))
    }

    pub fn tabs(&self, layout: &Value, model_id: &Value) -> Vec<Value> {
        let cx = self.cx;
        let mut tabs = Vec::new();

        for tab in layout.get("tabs").and_then(Value::as_array).into_iter().flatten() {
            if !tab_renders(tab, model_id) {
                continue;
            }

            let entry = json!({ "label": self.t(&text_of(tab, "label").unwrap_or_default()), "show": conditions(tab) });
            let mut entry = entry.as_object().cloned().unwrap_or_default();
            let args = arguments(cx, tab.get("arguments"), model_id);

            if tab.get("modalRoute").is_some() || tab.get("modalComponent").is_some() {
                let route = modal_route(tab);
                let component = text_of(tab, "modalComponent");
                if route.is_none() && component.is_none() {
                    continue;
                }
                let route_params = match tab.get("routeParameters") {
                    Some(params @ Value::Object(_)) => arguments(cx, Some(params), model_id),
                    _ => args.iter().filter(|(key, _)| *key == "modelId").map(|(key, value)| (key.clone(), value.clone())).collect(),
                };

                entry.insert("kind".to_owned(), json!("modal"));
                entry.insert("modalRoute".to_owned(), json!(route));
                entry.insert("modalComponent".to_owned(), json!(component));
                entry.insert("arguments".to_owned(), map_value(args));
                entry.insert("href".to_owned(), json!(route.as_deref().and_then(|route| route_url(cx, route, &route_params))));
            } else if let Some(route) = text_of(tab, "route") {
                let href = route_url(cx, &route, &Map::new());
                let active = crate::screens::route(&route).is_some_and(|screen_route| screen_route.uri.trim_end_matches('/') == cx.page_path.trim_end_matches('/'));
                entry.insert("kind".to_owned(), json!("route"));
                entry.insert("href".to_owned(), json!(href));
                entry.insert("active".to_owned(), json!(active));
            } else if let Some(number) = tab.get("number").and_then(crate::screens::as_int) {
                entry.insert("kind".to_owned(), json!("panel"));
                entry.insert("number".to_owned(), json!(number));
            } else {
                continue;
            }

            tabs.push(Value::Object(entry));
        }

        tabs
    }

    /// One form block: its head, the grid and every visible field.
    pub fn block<'s>(&'s mut self, layout: &'s Value, model_id: &'s Value, _header_actions: bool, inherited: Option<&'s str>) -> BoxFuture<'s, laravel::Result<Value>> {
        Box::pin(async move {
            let theme_name = theme::get(layout.get("theme").and_then(Value::as_str).or(inherited)).name;
            let definition = theme::get(Some(theme_name));
            let cols = layout.get("cols").map(scalar_string).unwrap_or_else(|| "12".to_owned());
            let mut numbered = 0;
            let mut fields = Vec::new();

            for (index, field) in layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().enumerate() {
                if !field.is_object() {
                    continue;
                }
                if field.get("show").is_some_and(|show| !crate::screens::as_bool(show)) {
                    continue;
                }
                if field.get("viewExists").and_then(Value::as_str).is_some_and(|view| !crate::screens::exists(view)) {
                    continue;
                }

                if field.get("type").and_then(Value::as_str) == Some("block") {
                    let nested = json!({
                        "title": field.get("title").cloned().unwrap_or(Value::Null),
                        "description": field.get("description").cloned().unwrap_or(Value::Null),
                        "fields": field.get("fields").cloned().unwrap_or(json!([])),
                        "cols": field.get("cols").cloned().unwrap_or(json!(cols)),
                        "theme": field.get("theme").cloned().unwrap_or(json!(theme_name)),
                    });
                    let span = if definition.full_width_rows { json!("full") } else { json!(field.get("colspan").and_then(crate::screens::as_int).unwrap_or(12)) };
                    let block = self.block(&nested, model_id, false, None).await?;
                    fields.push(json!({ "kind": "block", "key": format!("block-{index}"), "span": span, "show": conditions(&field), "block": block }));
                    continue;
                }

                let field_theme = theme::get(field.get("theme").and_then(Value::as_str).or(Some(theme_name)));
                if field.get("hideIfEmpty").and_then(Value::as_bool) == Some(true) && field_theme.text_only {
                    let name = text_of(&field, "name").unwrap_or_default();
                    if blank(&self.state_value(&name)) {
                        continue;
                    }
                }

                let mut field = field;
                field["theme"] = json!(field_theme.name);
                if field_theme.numbers_rows && field.get("type").and_then(Value::as_str) != Some("spacer") {
                    numbered += 1;
                    if field.get("number").is_none() {
                        field["number"] = json!(numbered);
                    }
                }
                if self.write_denied {
                    field["readonly"] = json!(true);
                }

                fields.push(self.field(field, field_theme, model_id, &index.to_string()).await?);
            }

            Ok(json!({
                "title": layout.get("title").filter(|title| !title.is_null()).map(|title| self.t(&scalar_string(title))),
                "description": layout.get("description").filter(|text| !text.is_null()).map(|text| self.t(&scalar_string(text))),
                "theme": theme_name,
                "gridClasses": definition.grid_classes,
                "cols": cols,
                "headerActions": [],
                "fields": fields,
            }))
        })
    }

    /// A screen state value by its full field name (`detailData.name`).
    fn state_value(&self, name: &str) -> Value {
        let (root, rest) = name.split_once('.').unwrap_or((name, ""));
        let value = self.cx.get(root);

        if rest.is_empty() { value.clone() } else { data_get(value, rest) }
    }

    /// The YAML `actions:` buttons above the form.
    pub fn actions(&self, layout: &Value, model_id: &Value) -> Vec<Value> {
        let cx = self.cx;
        let urls = self.hooks.action_urls(cx);
        let button_classes = theme::get(Some(theme::of_layout(layout))).button_classes.clone();
        let mut actions = Vec::new();

        for action in layout.get("actions").and_then(Value::as_array).into_iter().flatten() {
            if !action.is_object() {
                continue;
            }
            if blank(model_id) && action.get("requiresId").and_then(Value::as_bool) != Some(false) {
                continue;
            }
            if action.get("viewExists").and_then(Value::as_str).is_some_and(|view| !crate::screens::exists(view)) {
                continue;
            }
            if action.get("modalComponent").and_then(Value::as_str) == Some("noerd::audit-modal") {
                continue;
            }

            let declares_modal = action.get("modalRoute").is_some() || action.get("modalComponent").is_some();
            let route = modal_route(action);
            let component = text_of(action, "modalComponent");
            let opens = route.is_some() || component.is_some();
            if if declares_modal { !opens } else { action.get("url").is_none() && blank(action.get("action").unwrap_or(&Value::Null)) } {
                continue;
            }

            let url = action.get("url").and_then(Value::as_str).filter(|url| !url.is_empty()).and_then(|url| {
                if url.starts_with("http://") || url.starts_with("https://") || url.starts_with('/') {
                    Some(url.to_owned())
                } else {
                    urls.get(url).and_then(Value::as_str).filter(|url| !url.is_empty()).map(str::to_owned)
                }
            });
            if action.get("url").is_some() && !declares_modal && url.is_none() {
                continue;
            }

            let args = arguments(cx, action.get("arguments"), model_id);
            let modal = opens.then(|| json!({ "route": route, "component": component, "arguments": map_value(args) }));
            let (method, params) = if modal.is_none() && url.is_none() { parse_call(&text_of(action, "action").unwrap_or_default()) } else { (None, Vec::new()) };

            actions.push(json!({
                "label": self.t(&text_of(action, "label").unwrap_or_default()),
                "heroicon": action.get("heroicon").cloned().unwrap_or(Value::Null),
                "show": conditions(action),
                "url": if modal.is_none() { json!(url) } else { Value::Null },
                "newTab": action.get("newTab").and_then(Value::as_bool).unwrap_or(true),
                "modal": modal,
                "method": method,
                "params": params,
                "confirm": text_of(action, "confirm").map(|confirm| self.t(&confirm)),
                "loading": method.as_ref().and(text_of(action, "loading")).map(|loading| self.t(&loading)),
                "buttonClasses": button_classes,
            }));
        }

        actions
    }

    /// The embedded lists of a detail, mounted lazily by the client.
    pub fn lists(&self, layout: &Value, model_id: &Value) -> Vec<Value> {
        if blank(model_id) {
            return Vec::new();
        }

        layout
            .get("lists")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|list| {
                let component = text_of(list, "component")?;
                let mut params = arguments(self.cx, list.get("arguments"), model_id);
                params.insert("disableModal".to_owned(), json!(true));
                params.insert("compact".to_owned(), json!(true));

                Some(json!({
                    "key": format!("detail-list-{component}-{}", scalar_string(model_id)),
                    "title": text_of(list, "title").map(|title| self.t(&title)),
                    "description": text_of(list, "description").map(|text| self.t(&text)),
                    "component": component,
                    "params": params,
                }))
            })
            .collect()
    }

    /// The widget sidebar of a page.
    pub fn widgets(&self, layout: &Value, model_id: &Value) -> Vec<Value> {
        if blank(model_id) {
            return Vec::new();
        }

        layout
            .get("widgets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|widget| {
                let component = text_of(widget, "component")?;
                let args = arguments(self.cx, widget.get("arguments"), model_id);
                let mut params = args.clone();
                params.insert("disableModal".to_owned(), json!(true));
                params.insert("minimal".to_owned(), json!(true));
                params.insert("minimalColumns".to_owned(), widget.get("columns").cloned().unwrap_or(json!([])));
                params.insert("showMoreComponent".to_owned(), json!(text_of(widget, "showMoreModalComponent").unwrap_or_else(|| component.clone())));
                params.insert("showMoreRoute".to_owned(), json!(text_of(widget, "showMoreModalRoute")));
                params.insert("showMoreArguments".to_owned(), map_value(args));

                Some(json!({
                    "key": format!("detail-widget-{component}-{}", scalar_string(model_id)),
                    "title": text_of(widget, "title").map(|title| self.t(&title)),
                    "component": component,
                    "params": params,
                }))
            })
            .collect()
    }

    /// The relation box of a page: the mount params of `noerd::relation-box`.
    pub fn relation_box(&self, layout: &Value, model_id: &Value, model: Option<&str>) -> Value {
        let relations = layout.get("relations").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(model) = model else {
            return Value::Null;
        };
        if blank(model_id) || relations.is_empty() {
            return Value::Null;
        }

        json!({
            "key": format!("relation-box-{}", scalar_string(model_id)),
            "component": "noerd::relation-box",
            "params": { "modelClass": model, "modelId": model_id, "relations": relations },
        })
    }

    /// Mount a nested screen with a key unique within this render.
    pub async fn child(&mut self, key: &str, name: &str, params: Map<String, Value>) -> laravel::Result<Value> {
        let count = {
            let count = self.child_keys.entry(key.to_owned()).or_insert(0);
            *count += 1;
            *count
        };
        let key = if count > 1 { format!("{key}#{count}") } else { key.to_owned() };

        self.cx.child(&key, name, params).await
    }

    async fn field(&mut self, field: Value, theme: &'static Theme, model_id: &Value, index: &str) -> laravel::Result<Value> {
        let field_type = text_of(&field, "type").unwrap_or_default();
        let name = text_of(&field, "name");
        let highlighted = field.get("highlight").and_then(Value::as_bool).unwrap_or(false);
        let help = text_of(&field, "helpText").filter(|text| !text.trim().is_empty()).map(|text| self.t(&text));

        let mut entry = object(json!({
            "kind": "field",
            "key": format!("{}-{index}", name.clone().unwrap_or_else(|| field_type.clone())),
            "type": field_type,
            "name": name,
            "theme": theme.name,
            "span": if theme.full_width_rows { json!("full") } else { json!(field.get("colspan").and_then(crate::screens::as_int).unwrap_or(3)) },
            "highlighted": highlighted,
            "show": conditions(&field),
            "hasPreviousValue": field.get("previousValue").is_some(),
            "previousValue": field.get("previousValue").map(|previous| if blank(previous) { json!("—") } else { json!(scalar_string(previous)) }),
            "context": { "helpText": help, "translatable": field_type.starts_with("translatable"), "highlighted": highlighted },
            "renderer": "include",
            "target": null,
            "element": null,
            "chrome": "none",
            "field": field,
            "extra": [],
            "child": null,
        }));
        let mut field = field;
        if let Some(label) = text_of(&field, "label") {
            field["label"] = json!(self.t(&label));
        }

        match fields::get(&field_type) {
            None => {
                if field_type == "relation" || field_type.ends_with("Relation") {
                    return Err(crate::error(500, format!("Relation field type [{field_type}] is not registered.")));
                }
                let target = theme::resolve_element("input", theme.name).unwrap_or_else(|| "themes::default.input".to_owned());
                let element = target.rsplit('.').next().unwrap_or("input").to_owned();
                entry.insert("field".to_owned(), self.enrich(field, &element, theme).await?);
                entry.insert("target".to_owned(), json!(target));
                entry.insert("element".to_owned(), json!(element));
            }
            Some(FieldType::Screen { target, props }) => {
                let own = self.hooks.field_props(self.cx, &field).await?;
                // Props the screen fills itself (the steps of a stage bar) are part of the key:
                // other steps mount a fresh child.
                let signature = own.as_ref().map(|own| format!("-{}", crate::screens::short_hash(&Value::Object(own.clone()).to_string()))).unwrap_or_default();
                let params = own.unwrap_or_else(|| props(&field, self.cx, model_id));
                let key = format!("{field_type}-{}-{}{signature}", name.clone().unwrap_or_else(|| "relation".to_owned()), if blank(model_id) { "new".to_owned() } else { scalar_string(model_id) });
                entry.insert("renderer".to_owned(), json!("screen"));
                entry.insert("target".to_owned(), json!(target));
                entry.insert("element".to_owned(), json!(target.rsplit("::").next().unwrap_or(target)));
                entry.insert("field".to_owned(), field);
                entry.insert("child".to_owned(), self.child(&key, target, params).await?);
            }
            Some(FieldType::Include { target }) => {
                let element = target.rsplit('.').next().unwrap_or(target);
                let resolved = theme::resolve_element(element, theme.name).unwrap_or_else(|| target.to_owned());
                let element = resolved.rsplit('.').next().unwrap_or(element).to_owned();
                let uses_theme_element = resolved.starts_with(&format!("themes::{}.", theme.name)) || field_type == "spacer" || field_type == "checkbox";
                let chrome = if !uses_theme_element && theme.numbers_rows {
                    "numbered"
                } else if !uses_theme_element && theme.name == "compact" {
                    "compact"
                } else {
                    "none"
                };

                let field = self.resolve_include(field, &field_type).await?;
                entry.insert("target".to_owned(), json!(resolved));
                entry.insert("element".to_owned(), json!(element));
                entry.insert("chrome".to_owned(), json!(chrome));
                entry.insert("field".to_owned(), self.enrich(field, &element, theme).await?);
            }
        }

        Ok(Value::Object(entry))
    }

    /// What a built-in field type's resolver adds to the field (select
    /// options of a method, rich-text placeholders).
    async fn resolve_include(&self, mut field: Value, field_type: &str) -> laravel::Result<Value> {
        match field_type {
            "select" => {
                if let Some(method) = text_of(&field, "optionsMethod") {
                    let options = self.hooks.options(self.cx, &method).await?;
                    field["options"] = json!(options.into_iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>());
                }
            }
            "richText" => {
                if let Some(method) = text_of(&field, "placeholdersMethod")
                    && field.get("readonly").and_then(Value::as_bool) != Some(true)
                {
                    let placeholders: Map<String, Value> = self.hooks.placeholders(self.cx, &method).into_iter().map(|(token, label)| (token, json!(label))).collect();
                    field["placeholders"] = Value::Object(placeholders);
                }
            }
            _ => {}
        }

        Ok(field)
    }

    /// The server data an element reads while rendering, under `resolved`.
    async fn enrich(&self, mut field: Value, element: &str, theme: &Theme) -> laravel::Result<Value> {
        let field_type = text_of(&field, "type").unwrap_or_default();
        let mut resolved = Map::new();

        if field_type == "picklist" || element == "picklist" {
            let method = text_of(&field, "picklistField").unwrap_or_default();
            let options = self.hooks.options(self.cx, &method).await?;
            resolved.insert("options".to_owned(), option_list(options));
        }

        if field_type == "setupCollectionSelect" || element == "setup-collection-select" {
            let options = crate::setup::select_options(
                self.cx,
                &text_of(&field, "collectionKey").unwrap_or_default(),
                &text_of(&field, "displayField").unwrap_or_else(|| "name".to_owned()),
                text_of(&field, "valueField").as_deref(),
            )
            .await?;
            resolved.insert("options".to_owned(), option_list(options));
        }

        if field_type == "belongsToMany" {
            let method = text_of(&field, "optionsMethod").unwrap_or_default();
            let options = if method.is_empty() { Vec::new() } else { self.hooks.options(self.cx, &method).await? };
            resolved.insert("options".to_owned(), option_list(options));
        }

        if field_type == "image" {
            let value = self.state_value(&text_of(&field, "name").unwrap_or_default());
            let preview = value.as_str().filter(|url| !url.is_empty()).map(str::to_owned);
            resolved.insert("previewUrl".to_owned(), json!(preview));
            resolved.insert("mediaAvailable".to_owned(), json!(false));
        }

        if field_type == "file" || field_type == "image" {
            resolved.insert("uploadChunk".to_owned(), json!({ "files": 20, "bytes": 8 * 1024 * 1024 }));
        }

        if field_type == "spacer" || element == "spacer" {
            resolved.insert("spacerClass".to_owned(), json!(theme.spacer_class));
        }

        let step = (field_type == "number").then(|| field.get("step").filter(|step| !blank(step)).map(scalar_string)).flatten();
        resolved.insert("step".to_owned(), json!(step));

        if field_type == "button" {
            let method = if field.get("readonly").and_then(Value::as_bool) == Some(true) {
                String::new()
            } else {
                text_of(&field, "name").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect()
            };
            resolved.insert("method".to_owned(), json!(method));
        }

        if theme.text_only {
            let value = self.state_value(&text_of(&field, "name").unwrap_or_default());
            let format = match field_type.as_str() {
                "currency" => "currency",
                "checkbox" => "boolean",
                "select" | "picklist" | "setupCollectionSelect" => "select",
                "textarea" => "multiline",
                "phone" => "phone",
                "email" => "email",
                "date" => "date",
                "datetime" | "datetime-local" => "datetime",
                "number" => "number",
                _ => "text",
            };
            let text = match format {
                "boolean" => if crate::screens::as_bool(&value) { "Yes" } else { "No" }.to_owned(),
                "select" => {
                    let options = resolved.get("options").or_else(|| field.get("options")).cloned().unwrap_or(json!([]));
                    let wanted = scalar_string(&value);
                    options
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|option| scalar_string(option.get("value").unwrap_or(&Value::Null)) == wanted)
                        .map(|option| scalar_string(option.get("label").unwrap_or(&Value::Null)))
                        .unwrap_or(wanted)
                }
                _ => scalar_string(&value),
            };
            let digits: String = if format == "phone" { text.chars().filter(char::is_ascii_digit).collect() } else { String::new() };
            let phone = if digits.is_empty() { String::new() } else { format!("{}{digits}", if text.trim().starts_with('+') { "+" } else { "" }) };
            resolved.insert("display".to_owned(), json!({ "format": format, "text": text, "phone": phone }));
        }

        resolved.insert("controlClasses".to_owned(), json!(theme.control_classes));
        field["resolved"] = Value::Object(resolved);

        Ok(field)
    }
}

/// The settings of the tenant of $cx.
pub async fn settings(cx: &Cx) -> Option<crate::models::NoerdSettings> {
    crate::models::NoerdSettings::for_tenant(cx.tenant_id?).await.ok()
}

/// `(value, label)` pairs as ordered option rows.
pub fn option_list(options: Vec<(String, String)>) -> Value {
    json!(options.into_iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>())
}

/// The currency settings the form formats amounts with.
pub fn currency_config(code: &str) -> Value {
    let symbol = match code {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "CHF" => "CHF",
        other => other,
    };

    json!({ "code": code, "symbol": symbol, "decimal_separator": ".", "thousands_separator": ",", "symbol_position": "before" })
}

/// A YAML `action:` — a method name, optionally with literal arguments
/// (`runResourceAction('close')`) — split into name and params.
pub fn parse_call(expression: &str) -> (Option<String>, Vec<Value>) {
    let expression = expression.trim();
    let (name, args) = match expression.split_once('(') {
        Some((name, rest)) => (name.trim(), rest.strip_suffix(')').unwrap_or(rest).trim()),
        None => (expression, ""),
    };

    if name.is_empty() || !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return (None, Vec::new());
    }

    let params = if args.is_empty() {
        Vec::new()
    } else {
        args.split(',')
            .map(|arg| {
                let arg = arg.trim();
                if let Ok(number) = arg.parse::<i64>() {
                    json!(number)
                } else if let Ok(number) = arg.parse::<f64>() {
                    json!(number)
                } else {
                    match arg {
                        "true" => json!(true),
                        "false" => json!(false),
                        "null" => Value::Null,
                        other => json!(other.trim_matches(|c| c == '"' || c == '\'')),
                    }
                }
            })
            .collect()
    };

    (Some(name.to_owned()), params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_and_writes_dotted_paths() {
        let mut data = json!({ "billingAddress": { "country_code": "DE" } });
        assert_eq!(data_get(&data, "billingAddress.country_code"), json!("DE"));
        data_set(&mut data, "billingAddress.locality", json!("Berlin"));
        data_set(&mut data, "other.key", json!(1));
        assert_eq!(data["billingAddress"]["locality"], json!("Berlin"));
        assert_eq!(data["other"]["key"], json!(1));
    }

    #[test]
    fn it_parses_yaml_calls() {
        assert_eq!(parse_call("runResourceAction('close')"), (Some("runResourceAction".to_owned()), vec![json!("close")]));
        assert_eq!(parse_call("export(2)"), (Some("export".to_owned()), vec![json!(2)]));
        assert_eq!(parse_call("store"), (Some("store".to_owned()), vec![]));
        assert_eq!(parse_call("1bad"), (None, vec![]));
    }

    #[test]
    fn it_structures_conditions() {
        assert_eq!(conditions(&json!({ "showIf": "detailData.is_company" })), json!([{ "path": "detailData.is_company", "value": null, "negate": false }]));
        assert_eq!(conditions(&json!({})), Value::Null);
    }
}
