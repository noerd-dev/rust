//! Detail and page screens (PHP `NoerdDetail` / `NoerdPage`).
//!
//! A *detail* edits one record of a [`Resource`] in the `detailData` state
//! root, laid out by its YAML (`details/{name}.yml`). A *page* frames a record
//! (`pages/{name}.yml`): it embeds the detail its YAML names, shows widgets and
//! a relation box, and forwards saving to the embedded detail.

use std::collections::HashMap;
use std::sync::Arc;

use md5::{Digest, Md5};
use serde_json::{Map, Value, json};

use crate::fields;
use crate::presenter::{self, Abilities, Hooks, NoHooks, Presenter};
use crate::resource::{Resource, Saved, SharedResource};
use crate::screens::{self, BoxFuture, Cx, Screen, object, scalar_string};

/// The session key of the list preselections (`listFilters`).
pub const PRESELECT: &str = "listFilters";

/// How a detail or page relates to the rest of its app.
#[derive(Clone)]
pub struct DetailOptions {
    /// The list refreshed after a change; the paired list by default.
    pub list: Option<&'static str>,
    /// The `modelId` alias in the URL (`accountId`).
    pub url_alias: Option<&'static str>,
    /// A session key that remembers the open record.
    pub remember_as: Option<&'static str>,
    /// The model name a relation box knows the record by.
    pub model: Option<&'static str>,
    /// Whether records may be deleted from the screen.
    pub deletable: bool,
    /// Keys a new record adopts from the list preselection (`crm_account_id`).
    pub preselect: Vec<&'static str>,
    /// The preselection key this record becomes for related lists.
    pub preselect_as: Option<&'static str>,
    /// Whether the screen keeps the URL alias as the `detailPrimary` state root.
    pub primary_state: bool,
}

impl Default for DetailOptions {
    fn default() -> Self {
        Self { list: None, url_alias: None, remember_as: None, model: None, deletable: true, preselect: Vec::new(), preselect_as: None, primary_state: false }
    }
}

/// What a module's screen adds to the generic detail or page.
pub trait DetailHooks: Hooks + Send + Sync + 'static {
    /// The record opened without an id (the tenant detail opens the current tenant).
    fn default_model_id(&self, cx: &Cx) -> Option<i64> {
        let _ = cx;
        None
    }

    /// The layout of the screen when it is not its YAML (a setup collection's).
    fn layout(&self, cx: &Cx) -> Option<Value> {
        let _ = cx;
        None
    }

    /// Extra state roots, placed after `detailPrimary` (`initialRole`).
    fn state(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        Map::new()
    }

    /// Extra writable state roots.
    fn writable(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Extra bus events the screen answers (`accountSelected`).
    fn listeners(&self, cx: &Cx) -> Vec<String> {
        let _ = cx;
        Vec::new()
    }

    /// Runs once the record (or a new record's defaults) is in `detailData`.
    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = cx;
        Box::pin(async { Ok(()) })
    }

    /// Run the action $method; `false` leaves it to the generic screen.
    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        let _ = (cx, method, params);
        Box::pin(async { Ok(false) })
    }

    /// Add to (or override) the props of the view.
    fn present<'a>(&'a self, cx: &'a mut Cx, props: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, props);
        Box::pin(async { Ok(()) })
    }

    /// The browser changed the form field $key of `detailData` (`record_type_id`).
    fn data_updated<'a>(&'a self, cx: &'a mut Cx, key: &'a str) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, key);
        Box::pin(async { Ok(()) })
    }

    /// Bus events that save the form (`leadQualifyStore`): `call` sees them
    /// first and may refuse them; the record is then stored and
    /// [`Self::stored_by`] runs.
    fn store_events(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Bus events after which the form takes over what changed in the database
    /// elsewhere (`leadStageChanged`), like after `noerdRecordStored`.
    fn resync_events(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Runs after the store event $event saved the record without errors.
    fn stored_by<'a>(&'a self, cx: &'a mut Cx, event: &'a str) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, event);
        Box::pin(async { Ok(()) })
    }

    /// Runs after the record $id was saved.
    fn stored<'a>(&'a self, cx: &'a mut Cx, id: i64) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = (cx, id);
        Box::pin(async { Ok(()) })
    }

    /// Mount arguments a page hands its embedded detail.
    fn embedded_arguments(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        Map::new()
    }

    /// Overrides of the page chrome (`showDelete`, `deleteLabel`, …).
    fn chrome(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        Map::new()
    }
}

impl DetailHooks for NoHooks {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Detail,
    Page,
}

/// Register the detail $name over $resource.
pub fn register(name: &'static str, resource: impl Resource, options: DetailOptions) {
    register_with(name, resource, options, NoHooks);
}

/// Register the detail $name with the module hooks $hooks.
pub fn register_with(name: &'static str, resource: impl Resource, options: DetailOptions, hooks: impl DetailHooks) {
    register_shared(name, Some(Arc::new(resource)), options, hooks);
}

/// Register the detail $name over a shared resource (or none: a form only).
pub fn register_shared(name: &'static str, resource: Option<SharedResource>, options: DetailOptions, hooks: impl DetailHooks) {
    screens::register(name, DetailScreen { name, kind: Kind::Detail, resource, options, hooks: Arc::new(hooks) });
}

/// Register the page $name (`pages/{name}.yml`) over $resource.
pub fn register_page(name: &'static str, resource: Option<SharedResource>, options: DetailOptions, hooks: impl DetailHooks) {
    screens::register(name, DetailScreen { name, kind: Kind::Page, resource, options, hooks: Arc::new(hooks) });
}

/// A resource behind a shared pointer, for a page and its detail.
pub fn shared(resource: impl Resource) -> SharedResource {
    Arc::new(resource)
}

pub struct DetailScreen<H: DetailHooks> {
    name: &'static str,
    kind: Kind,
    resource: Option<SharedResource>,
    options: DetailOptions,
    hooks: Arc<H>,
}

/// `None` for a new record (`new`, empty), else the id.
pub fn model_id_of(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) if text == "new" || text.is_empty() => None,
        other => screens::as_int(other),
    }
}

/// The fingerprint of every top-level value of $data.
fn fingerprints(data: &Value) -> Value {
    match data {
        Value::Object(map) if !map.is_empty() => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let digest = Md5::digest(value.to_string().as_bytes());
                    (key.clone(), json!(hex::encode(digest)))
                })
                .collect(),
        ),
        _ => json!([]),
    }
}

impl<H: DetailHooks> DetailScreen<H> {
    fn config(&self) -> Value {
        match self.kind {
            Kind::Detail => {
                let detail = crate::app_config::detail(self.name);
                if !detail.is_null() {
                    return detail;
                }
                // A settings page lays its fields out in the settings theme.
                let mut settings = crate::app_config::settings(self.name);
                if settings.is_object() && settings.get("theme").is_none() {
                    settings["theme"] = json!("settings");
                }
                settings
            }
            Kind::Page => crate::app_config::page(self.name),
        }
    }

    fn list(&self) -> String {
        self.options.list.map(str::to_owned).unwrap_or_else(|| fields::paired_list(self.name))
    }

    /// The embedded detail a page's YAML names (`detail:`).
    fn embedded_detail(cx: &Cx) -> Option<String> {
        cx.get("pageLayout").get("detail").and_then(Value::as_str).filter(|detail| !detail.is_empty()).map(str::to_owned)
    }

    fn model_id(cx: &Cx) -> Option<i64> {
        model_id_of(cx.get("modelId"))
    }

    /// A save elsewhere changed the record: take over every field the person
    /// has not touched here, and the version — unless a field changed both
    /// here and in the database, so the next save still meets the conflict.
    async fn resync(&self, cx: &mut Cx) -> laravel::Result<()> {
        let (Some(resource), Some(id)) = (self.resource.clone(), Self::model_id(cx)) else { return Ok(()) };
        let Value::Object(mut prints) = cx.get("detailFingerprints").clone() else { return Ok(()) };
        let Some(stored) = resource.find(cx.tenant_id, id).await? else { return Ok(()) };
        let mut data = cx.object_of("detailData");
        let hash = |value: &Value| json!(hex::encode(Md5::digest(value.to_string().as_bytes())));
        let mut conflict = false;

        for (key, value) in &stored {
            let Some(loaded) = prints.get(key).cloned() else { continue };
            if key == "version" {
                continue;
            }
            let stored_hash = hash(value);
            let form_hash = hash(data.get(key).unwrap_or(&Value::Null));
            if stored_hash == loaded || stored_hash == form_hash {
                prints.insert(key.clone(), if stored_hash == form_hash { stored_hash } else { loaded });
            } else if form_hash == loaded {
                data[key.as_str()] = value.clone();
                prints.insert(key.clone(), stored_hash);
            } else {
                conflict = true;
            }
        }

        if !conflict && let Some(version) = stored.get("version") {
            data["version"] = version.clone();
            prints.insert("version".to_owned(), hash(version));
        }
        cx.set("detailData", data);
        cx.set("detailFingerprints", Value::Object(prints));
        Ok(())
    }

    async fn load(&self, cx: &mut Cx) -> laravel::Result<bool> {
        if let Some(resource) = self.resource.clone() {
            let data = match Self::model_id(cx) {
                Some(id) => match resource.find(cx.tenant_id, id).await? {
                    Some(data) => data,
                    None => {
                        if cx.frame || cx.parent.is_some() {
                            cx.set("modelId", Value::Null);
                            cx.dispatch("closeTopModal", json!([]));
                            return Ok(false);
                        }
                        laravel::abort!(404);
                    }
                },
                None => resource.blank(cx),
            };

            if let (Some(key), Some(id)) = (self.options.remember_as, Self::model_id(cx)) {
                cx.session.put(key, id);
            }

            cx.set("detailData", crate::presenter::map_value(data));
            if self.kind == Kind::Detail && Self::model_id(cx).is_some() {
                let prints = fingerprints(cx.get("detailData"));
                cx.set("detailFingerprints", prints);
            }

            self.preselect(cx).await?;
        }

        self.hooks.loaded(cx).await?;
        if self.kind == Kind::Detail && self.resource.is_some() {
            Self::apply_layout_defaults(cx);
        }
        self.apply_preselect_as(cx);

        Ok(true)
    }

    /// Fill the gaps of `detailData` with what the layout declares (PHP
    /// `LayoutDefaults`): a field's `default:`, or the first option of a select
    /// whose options the YAML lists. Only nulls are filled, never answers.
    fn apply_layout_defaults(cx: &mut Cx) {
        let mut fields = Vec::new();
        collect_fields(cx.get("pageLayout").get("fields"), &mut fields);
        let is_new = Self::model_id(cx).is_none();
        let mut data = cx.object_of("detailData");

        for field in fields {
            let Some(key) = field.get("name").and_then(Value::as_str).and_then(|name| name.strip_prefix("detailData.")).filter(|key| !key.is_empty()) else {
                continue;
            };
            let default = match field.get("default") {
                Some(default) => Some(default_token(default)),
                None => first_select_option(&field),
            };
            let Some(default) = default else { continue };
            if !presenter::data_get(&data, key).is_null() {
                continue;
            }
            // A column the stored record holds but the form left out keeps its value.
            if !is_new && !has_path(&data, key) {
                continue;
            }
            presenter::data_set(&mut data, key, default);
        }

        if let Some(attributes) = data.get_mut("custom_attributes")
            && !attributes.is_object()
            && !attributes.is_array()
        {
            *attributes = json!([]);
        }
        cx.set("detailData", data);
    }

    /// A new record adopts the list preselection of its keys.
    async fn preselect(&self, cx: &mut Cx) -> laravel::Result<()> {
        if Self::model_id(cx).is_some() || self.options.preselect.is_empty() {
            return Ok(());
        }

        let filters = cx.session.get::<Map<String, Value>>(PRESELECT).unwrap_or_default();
        for key in &self.options.preselect {
            let Some(value) = filters.get(*key).filter(|value| !value.is_null() && value.as_str() != Some("")) else {
                continue;
            };

            let mut data = cx.object_of("detailData");
            presenter::data_set(&mut data, key, value.clone());
            cx.set("detailData", data);

            if let Some((_, relation)) = fields::relation_for_column(key) {
                let title = (relation.title)(cx.tenant_id, value.clone()).await?;
                let mut titles = cx.get("relationTitles").as_object().cloned().unwrap_or_default();
                titles.insert((*key).to_owned(), json!(title));
                cx.set("relationTitles", titles);
            }
        }

        Ok(())
    }

    fn apply_preselect_as(&self, cx: &mut Cx) {
        if let Some(key) = self.options.preselect_as {
            let mut filters = cx.session.get::<Map<String, Value>>(PRESELECT).unwrap_or_default();
            filters.insert(key.to_owned(), json!(Self::model_id(cx)));
            cx.session.put(PRESELECT, filters);
        }
    }

    /// The YAML's `required` fields, checked before the resource validates.
    fn required(&self, cx: &mut Cx, config: &Value) {
        let data = cx.get("detailData").clone();
        let is_new = Self::model_id(cx).is_none();
        let fields = config.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();

        for field in fields.iter().flat_map(|field| {
            if field.get("type").and_then(Value::as_str) == Some("block") {
                field.get("fields").and_then(Value::as_array).cloned().unwrap_or_default()
            } else {
                vec![field.clone()]
            }
        }) {
            if field.get("required").and_then(Value::as_bool) != Some(true) {
                continue;
            }
            // A field of a tab that only shows for a saved record is not asked for.
            let tab = field.get("tab").and_then(screens::as_int).unwrap_or(1);
            let tab_requires_id = config
                .get("tabs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|entry| entry.get("number").and_then(screens::as_int) == Some(tab) && entry.get("requiresId").and_then(Value::as_bool) == Some(true));
            if tab_requires_id && is_new {
                continue;
            }

            let name = field.get("name").and_then(Value::as_str).unwrap_or_default();
            let key = name.strip_prefix("detailData.").unwrap_or(name);
            let value = presenter::data_get(&data, key);

            if value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()) {
                let label = crate::i18n::translate(cx, field.get("label").and_then(Value::as_str).unwrap_or(key));
                cx.error(&format!("detailData.{key}"), format!("The {label} field is required."));
            }
        }
    }

    /// The tab numbers holding fields that carry an error.
    fn error_tabs(cx: &Cx, config: &Value) -> Vec<i64> {
        let mut tabs: Vec<i64> = config
            .get("fields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|field| {
                let name = field.get("name").and_then(Value::as_str).unwrap_or_default();
                let name = if name.starts_with("detailData.") { name.to_owned() } else { format!("detailData.{name}") };
                cx.errors.keys().any(|key| *key == name || key.starts_with(&format!("{name}.")))
            })
            .map(|field| field.get("tab").and_then(screens::as_int).unwrap_or(1))
            .collect();
        tabs.sort_unstable();
        tabs.dedup();
        if tabs.is_empty() {
            tabs.push(1);
        }
        tabs
    }

    async fn store(&self, cx: &mut Cx) -> laravel::Result<()> {
        if self.kind == Kind::Page {
            if let Some(detail) = Self::embedded_detail(cx) {
                let host = cx.id.clone();
                cx.dispatch(format!("storeDetail-{detail}"), json!({ "host": host }));
            }
            return Ok(());
        }

        let Some(resource) = self.resource.clone() else {
            return Ok(());
        };
        let config = cx.get("pageLayout").clone();
        let config = if config.is_object() { config } else { self.config() };
        self.required(cx, &config);

        if !cx.has_errors() {
            let data = cx.get("detailData").as_object().cloned().unwrap_or_default();
            let was_new = Self::model_id(cx).is_none();

            match resource.save(cx, Self::model_id(cx), data).await? {
                Saved::Stored(id) => {
                    cx.set("modelId", id);
                    self.load(cx).await?;
                    cx.set("showSuccessIndicator", true);
                    if was_new && cx.bool("quickCreate") {
                        cx.set("quickCreate", false);
                        let mut layout = cx.get("pageLayout").clone();
                        if layout.is_object() {
                            layout["quickCreate"] = json!(false);
                        }
                        cx.set("pageLayout", layout);
                    }
                    self.hooks.stored(cx, id).await?;
                    let host = cx.get("hostId").clone();
                    cx.dispatch(format!("detailStored-{}", self.name), json!({ "modelId": id, "host": host }));
                    let source = cx.id.clone();
                    cx.dispatch("noerdRecordStored", json!({ "source": source }));
                    cx.dispatch("noerd-validation-passed", json!([]));
                    cx.dispatch(format!("refreshList-{}", self.list()), json!([]));
                    return Ok(());
                }
                Saved::Invalid(errors) => {
                    for (field, messages) in errors {
                        for message in messages.as_array().into_iter().flatten() {
                            cx.error(&field, scalar_string(message));
                        }
                    }
                }
            }
        }

        let tabs = Self::error_tabs(cx, &config);
        cx.dispatch("noerd-validation-failed", json!({ "tabs": tabs }));
        Ok(())
    }

    async fn delete(&self, cx: &mut Cx) -> laravel::Result<()> {
        if !self.options.deletable {
            return Ok(());
        }
        let (Some(resource), Some(id)) = (self.resource.clone(), Self::model_id(cx)) else {
            return Ok(());
        };

        if let Some(reason) = resource.delete(cx.tenant_id, id).await? {
            cx.error("delete", reason);
            return Ok(());
        }

        cx.set("modelId", Value::Null);
        cx.set("detailData", json!([]));
        self.close_modal(cx);

        if !cx.frame && cx.parent.is_none() {
            let back = crate::screens::route_for_screen(&self.list()).unwrap_or_else(|| crate::HOME_PATH.to_owned());
            cx.redirect(cx.url(&back));
        }

        Ok(())
    }

    fn close_modal(&self, cx: &mut Cx) {
        cx.set("currentTab", 1);
        cx.dispatch("closeTopModal", json!([]));
        cx.dispatch(format!("refreshList-{}", self.list()), json!([]));
    }

    fn set_field_value(cx: &mut Cx, params: &Value) {
        let get = |key: &str, index: usize| params.get(key).or_else(|| params.get(index)).cloned().unwrap_or(Value::Null);

        let field = scalar_string(&get("field", 0));
        let owner = get("owner", 3);

        let Some(key) = field.strip_prefix("detailData.") else {
            return;
        };
        if !owner.is_null() && owner.as_str() != Some(cx.id.as_str()) {
            return;
        }

        let mut data = cx.get("detailData").clone();
        if !data.is_object() {
            data = json!({});
        }
        presenter::data_set(&mut data, key, get("value", 1));
        cx.set("detailData", data);

        let title = get("relationTitle", 2);
        if !title.is_null() {
            let mut titles = cx.get("relationTitles").as_object().cloned().unwrap_or_default();
            titles.insert(key.to_owned(), title);
            cx.set("relationTitles", titles);
        }
    }

    /// A page adopts the record its embedded detail stored.
    async fn embedded_stored(&self, cx: &mut Cx, params: &Value) -> laravel::Result<()> {
        let get = |key: &str, index: usize| params.get(key).or_else(|| params.get(index)).cloned().unwrap_or(Value::Null);
        let host = get("host", 1);
        if !host.is_null() && host.as_str() != Some(cx.id.as_str()) {
            return Ok(());
        }
        let Some(id) = screens::as_int(&get("modelId", 0)) else {
            return Ok(());
        };
        if let Some(current) = Self::model_id(cx)
            && current != id
        {
            return Ok(());
        }

        cx.set("modelId", id);
        self.load(cx).await?;
        cx.set("showSuccessIndicator", true);
        cx.set("quickCreate", false);
        let mut layout = cx.get("pageLayout").clone();
        if layout.is_object() {
            layout["quickCreate"] = json!(false);
        }
        cx.set("pageLayout", layout);
        self.hooks.stored(cx, id).await
    }

    fn page_layout(&self) -> Value {
        let mut layout = self.config();
        if self.kind == Kind::Detail
            && let Some(Value::Array(fields)) = layout.get_mut("fields")
        {
            prefix_fields(fields);
        }
        // A detail or page YAML takes a theme and the quick-create switch; a settings page keeps its own.
        if layout.is_object() && crate::app_config::detail(self.name).is_object() || (self.kind == Kind::Page && layout.is_object()) {
            layout["theme"] = json!(crate::theme::of_layout(&layout));
            if layout.get("quickCreate").is_none() {
                layout["quickCreate"] = json!(false);
            }
        }
        layout
    }
}

fn collect_fields(fields: Option<&Value>, out: &mut Vec<Value>) {
    for field in fields.and_then(Value::as_array).into_iter().flatten() {
        if field.get("fields").is_some() {
            collect_fields(field.get("fields"), out);
        } else {
            out.push(field.clone());
        }
    }
}

fn has_path(data: &Value, path: &str) -> bool {
    let mut current = data;
    for segment in path.split('.') {
        match current.get(segment) {
            Some(next) => current = next,
            None => return false,
        }
    }
    true
}

/// `today`, `now` or `+14 days` relative to today; anything else as written.
fn default_token(default: &Value) -> Value {
    let Some(token) = default.as_str().map(str::trim) else {
        return default.clone();
    };
    let today = laravel::now().date();
    match token {
        "today" => return json!(today.to_string()),
        "now" => return json!(laravel::now().strftime("%Y-%m-%d %H:%M:%S").to_string()),
        _ => {}
    }

    let (sign, rest) = match token.chars().next() {
        Some('+') => (1, &token[1..]),
        Some('-') => (-1, &token[1..]),
        _ => return default.clone(),
    };
    let mut parts = rest.split_whitespace();
    let (Some(amount), Some(unit), None) = (parts.next().and_then(|amount| amount.parse::<i64>().ok()), parts.next(), parts.next()) else {
        return default.clone();
    };
    let amount = amount * sign;
    let span = match unit.to_lowercase().trim_end_matches('s') {
        "day" => laravel::time::Span::new().days(amount),
        "week" => laravel::time::Span::new().weeks(amount),
        "month" => laravel::time::Span::new().months(amount),
        "year" => laravel::time::Span::new().years(amount),
        _ => return default.clone(),
    };
    today.checked_add(span).map(|date| json!(date.to_string())).unwrap_or_else(|_| default.clone())
}

/// The implicit default of a select whose options the YAML lists: its first option.
fn first_select_option(field: &Value) -> Option<Value> {
    if field.get("type").and_then(Value::as_str) != Some("select") {
        return None;
    }
    let set = |key: &str| field.get(key).is_some_and(|value| !value.is_null() && value != &json!(false) && value != &json!(""));
    if set("placeholder") || set("optionsMethod") {
        return None;
    }
    let first = field.get("options")?.as_array()?.first()?;
    let value = if first.is_object() { first.get("value")? } else { first };
    matches!(value, Value::String(_) | Value::Number(_)).then(|| value.clone())
}

/// `name` → `detailData.name`, nested blocks included.
fn prefix_fields(fields: &mut [Value]) {
    for field in fields {
        if let Some(name) = field.get("name").and_then(Value::as_str).map(str::to_owned)
            && !name.starts_with("detailData.")
        {
            field["name"] = json!(format!("detailData.{name}"));
        }
        if let Some(Value::Array(nested)) = field.get_mut("fields") {
            prefix_fields(nested);
        }
    }
}

impl<H: DetailHooks> Screen for DetailScreen<H> {
    fn writable(&self) -> Vec<&'static str> {
        let mut writable = Vec::new();
        if self.options.primary_state {
            writable.push("detailPrimary");
        }
        writable.extend(self.hooks.writable());
        if self.kind == Kind::Detail {
            writable.extend(["relationTitles", "computedValues", "detailFingerprints"]);
        }
        writable.extend(["showSuccessIndicator", "modelId", "currentTab", "detailData"]);
        writable
    }

    fn url_bindings(&self) -> Map<String, Value> {
        let mut bindings = object(json!({ "currentTab": { "as": "tab", "keep": false, "except": 1 } }));
        if let Some(alias) = self.options.url_alias {
            bindings.insert("modelId".to_owned(), json!({ "as": alias, "keep": false, "except": "" }));
        }
        bindings
    }

    fn url_bindings_of(&self, cx: &Cx) -> Map<String, Value> {
        // An embedded detail leaves the record's URL parameter to its page.
        let mut bindings = self.url_bindings();
        if cx.bool("embedded") {
            bindings.remove("modelId");
        }
        bindings
    }

    fn listeners(&self, cx: &Cx) -> Vec<String> {
        let mut listeners = self.hooks.listeners(cx);
        listeners.extend(self.hooks.store_events().into_iter().map(str::to_owned).filter(|event| !listeners.contains(event)).collect::<Vec<_>>());
        listeners.extend(self.hooks.resync_events().into_iter().map(str::to_owned).filter(|event| !listeners.contains(event)).collect::<Vec<_>>());
        match self.kind {
            Kind::Detail => {
                listeners.push("setFieldValue".to_owned());
                listeners.push(format!("refreshList-{}", self.name));
                listeners.push(format!("storeDetail-{}", self.name));
                listeners.push("noerdRecordStored".to_owned());
            }
            Kind::Page => {
                listeners.push(format!("refreshList-{}", self.name));
                if let Some(detail) = Self::embedded_detail(cx) {
                    listeners.push(format!("detailStored-{detail}"));
                    listeners.push(format!("detailDataUpdated-{detail}"));
                }
            }
        }
        listeners
    }

    async fn updated(&self, cx: &mut Cx, root: &str) -> laravel::Result<()> {
        if root != "detailData" {
            return Ok(());
        }
        // Field by field, in the form's order: a hook that resets another
        // field (the stage of a new record type) yields to a change of that
        // field sent along.
        let after = cx.object_of("detailData");
        let Value::Object(after) = after else { return Ok(()) };
        let mut data = match cx.before.take() {
            Some(Value::Object(before)) => before,
            _ => Map::new(),
        };
        for (key, value) in after {
            if data.get(&key) == Some(&value) {
                continue;
            }
            data.insert(key.clone(), value);
            cx.set("detailData", data.clone());
            self.hooks.data_updated(cx, &key).await?;
            if let Value::Object(current) = cx.object_of("detailData") {
                data = current;
            }
        }
        cx.set("detailData", data);
        Ok(())
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let model_id = cx
            .param("modelId")
            .or_else(|| self.options.url_alias.and_then(|alias| cx.param(alias)))
            .cloned()
            .unwrap_or(Value::Null);
        let model_id = model_id_of(&model_id).or_else(|| if model_id.is_null() { self.hooks.default_model_id(cx) } else { None });
        let embedded = cx.param("embedded").is_some_and(screens::as_bool);
        // The page hosting an embedded detail; its actions run as a frame of their own, which knows the host only from its mount arguments.
        let host = if embedded {
            cx.parent.as_ref().map(|(id, _)| json!(id)).or_else(|| cx.param("hostId").filter(|id| id.is_string()).cloned()).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let mut layout = match self.hooks.layout(cx) {
            Some(mut layout) => {
                if let Some(Value::Array(fields)) = layout.get_mut("fields") {
                    prefix_fields(fields);
                }
                layout
            }
            None => self.page_layout(),
        };
        let quick_create = model_id.is_none() && layout.get("quickCreate").and_then(Value::as_bool) == Some(true);
        if layout.get("quickCreate").is_some() {
            layout["quickCreate"] = json!(quick_create);
        }

        let mut state = Map::new();
        if let (true, Some(alias)) = (self.options.primary_state, self.options.url_alias) {
            state.insert("detailPrimary".to_owned(), json!(alias));
        }
        state.extend(self.hooks.state(cx));
        if self.kind == Kind::Detail {
            state.insert("relationTitles".to_owned(), json!([]));
            state.insert("computedValues".to_owned(), json!([]));
            state.insert("detailFingerprints".to_owned(), json!([]));
        }
        let tab = if embedded { 1 } else { cx.param_int("tab").or_else(|| cx.query.get("tab").and_then(screens::as_int)).unwrap_or(1) };
        state.extend(object(json!({
            "showSuccessIndicator": false,
            "modelId": model_id,
            "currentTab": tab,
            "pageLayout": layout,
            "embedded": embedded,
            "hostId": host,
            "quickCreate": quick_create,
            "detailData": [],
            "objectReadBlocked": false,
            "disableModal": cx.param("disableModal").is_some_and(screens::as_bool),
        })));
        cx.state = state;

        self.load(cx).await.map(|_| ())
    }

    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        let resyncs = self.hooks.resync_events().contains(&method);
        if resyncs {
            self.resync(cx).await?;
        }
        if self.hooks.call(cx, method, &params).await? || resyncs {
            return Ok(());
        }

        let first = params.first().cloned().unwrap_or(Value::Null);
        let store_event = format!("storeDetail-{}", self.name);

        match method {
            "store" => self.store(cx).await,
            "delete" => self.delete(cx).await,
            "closeModal" => {
                self.close_modal(cx);
                Ok(())
            }
            "setFieldValue" => {
                Self::set_field_value(cx, &first);
                Ok(())
            }
            "noerdRecordStored" => {
                if first.get("source").and_then(Value::as_str) != Some(cx.id.as_str()) {
                    self.resync(cx).await?;
                }
                Ok(())
            }
            event if self.hooks.store_events().contains(&event) => {
                self.store(cx).await?;
                if !cx.has_errors() {
                    self.hooks.stored_by(cx, event).await?;
                }
                Ok(())
            }
            event if event == store_event => {
                let host = first.get("host").cloned().unwrap_or(Value::Null);
                if !host.is_null() && host != *cx.get("hostId") {
                    return Ok(());
                }
                self.store(cx).await
            }
            event if event.starts_with("refreshList-") => self.load(cx).await.map(|_| ()),
            event if event.starts_with("detailStored-") => self.embedded_stored(cx, &first).await,
            event if event.starts_with("detailDataUpdated-") => {
                let host = first.get("host").cloned().unwrap_or(Value::Null);
                if !host.is_null() && host.as_str() != Some(cx.id.as_str()) {
                    return Ok(());
                }
                if let (Some(Value::Object(update)), Value::Object(mut data)) = (first.get("detailData").cloned(), cx.object_of("detailData")) {
                    data.extend(update);
                    cx.set("detailData", data);
                }
                Ok(())
            }
            other => Err(crate::error(404, format!("Unknown screen action [{other}]."))),
        }
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let layout = cx.get("pageLayout").clone();
        let model_id = match Self::model_id(cx) {
            Some(id) => json!(id),
            None => Value::Null,
        };
        let hooks = self.hooks.clone();

        let mut props = {
            let abilities = Abilities {
                can_save: true,
                can_delete: self.options.deletable,
                has_store: true,
                has_delete: self.resource.is_some(),
                list_host: false,
            };
            let mut presenter = Presenter::new(cx, hooks.as_ref());
            let mut page = presenter.chrome(&layout, abilities).await?;
            if let Value::Object(page) = &mut page {
                page.extend(hooks.chrome(cx));
            }

            let presents_form = self.kind == Kind::Detail
                || layout.get("fields").and_then(Value::as_array).is_some_and(|fields| !fields.is_empty())
                || layout.get("tabs").and_then(Value::as_array).is_some_and(|tabs| !tabs.is_empty());
            let form = if presents_form { presenter.form(&layout, &model_id, cx.bool("quickCreate")).await? } else { Value::Null };
            let lists = presenter.lists(&layout, &model_id);
            let widgets = presenter.widgets(&layout, &model_id);
            let relation_box = presenter.relation_box(&layout, &model_id, self.options.model);

            let embedded = match Self::embedded_detail(cx) {
                Some(detail) if self.kind == Kind::Page => {
                    let mut params = hooks.embedded_arguments(cx);
                    params.insert("modelId".to_owned(), model_id.clone());
                    params.insert("embedded".to_owned(), json!(true));
                    params.insert("hostId".to_owned(), json!(cx.id));
                    presenter.child("embedded-detail", &detail, params).await?
                }
                _ => Value::Null,
            };

            let mut props = object(json!({
                "page": page,
                "form": form,
                "lists": lists,
                "widgets": widgets,
                "relationBox": relation_box,
                "embeddedDetail": embedded,
            }));
            if self.kind == Kind::Detail {
                props.insert("isDetail".to_owned(), json!(true));
                props.insert("relationTitles".to_owned(), cx.get("relationTitles").clone());
            }
            props
        };

        hooks.present(cx, &mut props).await?;

        Ok(Value::Object(props))
    }
}

/// Fields of $map whose value is the empty string, as `null` (a cleared input).
pub fn nullify_empty(map: &mut Map<String, Value>) {
    for value in map.values_mut() {
        if value.as_str().is_some_and(|text| text.trim().is_empty()) {
            *value = Value::Null;
        }
    }
}

/// The text of $key in $data, trimmed, `None` when empty.
pub fn text(data: &Map<String, Value>, key: &str) -> Option<String> {
    data.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// Messages per field, the shape [`Saved::Invalid`] carries.
pub fn errors(entries: impl IntoIterator<Item = (&'static str, String)>) -> Map<String, Value> {
    let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
    for (field, message) in entries {
        grouped.entry(format!("detailData.{field}")).or_default().push(message);
    }

    grouped.into_iter().map(|(field, messages)| (field, json!(messages))).collect()
}
