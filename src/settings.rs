//! Settings pages (PHP `Settings`, `SettingsRegistry`, `SettingsGateway`, `SettingsFields`, `FormPresenter`): the
//! rows of a tenant one settings YAML edits, read and written as one form.

use std::sync::{Arc, LazyLock, RwLock};

use indexmap::IndexMap;
use laravel::db::{self, col};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::resources::model::ModelSpec;
use crate::resources::{BoxFuture, ResourceError, Result, gateway, layout};

/// The property of the main model: its fields have no prefix (PHP `Settings::MODEL`).
pub const MODEL: &str = "model";

const UNBOUND_TYPES: [&str; 3] = ["button", "spacer", "block"];

/// One model a settings page edits: the tenant's row of its table.
#[derive(Clone)]
pub struct SettingsModel {
    pub property: &'static str,
    pub model: ModelSpec,
    /// A `TenantSingleton`: a missing row reads as the defaults, never created by reading.
    pub singleton: bool,
    /// What a missing singleton row reads as (PHP `tenantDefaults()`).
    pub defaults: Map<String, Value>,
}

/// A settings definition (PHP `Settings`).
pub trait Settings: Send + Sync {
    fn key(&self) -> &'static str;

    /// The settings YAML, `None` for a definition without one.
    fn yaml(&self) -> Option<&'static str>;

    fn models(&self) -> Vec<SettingsModel>;

    /// The stored values by property (PHP `load()`).
    fn load<'a>(&'a self, _ctx: &'a Ctx, tenant_id: i64) -> BoxFuture<'a, laravel::Result<Map<String, Value>>> {
        Box::pin(async move { load_models(&self.models(), tenant_id).await })
    }

    /// Rules beyond those of the fields (PHP `rules()`), by form name.
    fn rules<'a>(&'a self, _ctx: &'a Ctx, _tenant_id: i64) -> BoxFuture<'a, laravel::Result<IndexMap<String, Vec<String>>>> {
        Box::pin(async { Ok(IndexMap::new()) })
    }

    /// Write $values by property; $writable names the columns per property (PHP `save()`).
    fn save<'a>(&'a self, _ctx: &'a Ctx, tenant_id: i64, values: &'a Map<String, Value>, writable: &'a IndexMap<String, Vec<String>>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move { save_models(&self.models(), tenant_id, values, writable).await })
    }

    /// The settings YAML as the form shows it (PHP `layout()`).
    fn layout(&self, ctx: &Ctx) -> Value {
        match self.yaml() {
            Some(component) => crate::app_configs::loader::settings_config(component, ctx.selected_app().as_deref()),
            None => json!({}),
        }
    }
}

static REGISTRY: LazyLock<RwLock<IndexMap<String, Arc<dyn Settings>>>> = LazyLock::new(Default::default);

pub fn register(settings: impl Settings + 'static) {
    REGISTRY.write().expect("settings").insert(settings.key().to_owned(), Arc::new(settings));
}

pub fn get(key: &str) -> Option<Arc<dyn Settings>> {
    REGISTRY.read().expect("settings").get(key).cloned()
}

fn main_property(settings: &dyn Settings) -> String {
    settings.models().first().map_or_else(|| MODEL.to_owned(), |model| model.property.to_owned())
}

/// PHP `pathOf()`: where a form name is stored.
fn path_of(settings: &dyn Settings, name: &str) -> String {
    let main = main_property(settings);
    for model in settings.models() {
        if model.property != main && name.starts_with(&format!("{}.", model.property)) {
            return name.to_owned();
        }
    }
    format!("{main}.{name}")
}

/// PHP `formValues()`: the main model's values flat, the others under their property.
fn form_values(settings: &dyn Settings, values: &Map<String, Value>) -> Map<String, Value> {
    let main = main_property(settings);
    let mut form = match values.get(&main) {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    for model in settings.models() {
        if model.property != main
            && let Some(value) = values.get(model.property)
        {
            form.insert(model.property.to_owned(), value.clone());
        }
    }
    form
}

/// PHP `Settings::load()`: each model's row of the tenant (or what a missing one reads as), without timestamps.
pub async fn load_models(models: &[SettingsModel], tenant_id: i64) -> laravel::Result<Map<String, Value>> {
    let mut values = Map::new();
    for model in models {
        let row = crate::table::first(&db::table(model.model.table.clone()).filter(col("tenant_id").eq(tenant_id))).await?;
        let mut row = match row {
            Some(row) => model.model.read(row),
            None => {
                let mut fresh = Map::new();
                fresh.insert("tenant_id".into(), json!(tenant_id));
                if model.singleton {
                    fresh.extend(model.defaults.clone());
                }
                model.model.read(fresh)
            }
        };
        for hidden in &model.model.hidden {
            row.shift_remove(hidden);
        }
        row.shift_remove("created_at");
        row.shift_remove("updated_at");
        values.insert(model.property.to_owned(), Value::Object(row));
    }
    Ok(values)
}

/// PHP `Settings::save()`: the writable columns of each model into the tenant's row, created when missing.
pub async fn save_models(models: &[SettingsModel], tenant_id: i64, values: &Map<String, Value>, writable: &IndexMap<String, Vec<String>>) -> laravel::Result<()> {
    for model in models {
        let allowed = writable.get(model.property).cloned().unwrap_or_default();
        if allowed.is_empty() {
            continue;
        }
        let sent = match values.get(model.property) {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        let mut data: Map<String, Value> = sent
            .into_iter()
            .filter(|(column, _)| !matches!(column.as_str(), "id" | "tenant_id" | "created_at" | "updated_at") && allowed.contains(column))
            .collect();
        let table = model.model.table.clone();
        let existing = crate::table::first(&db::table(table.clone()).filter(col("tenant_id").eq(tenant_id))).await?;
        let now = gateway::now();
        match existing {
            Some(row) => {
                let stored = model.model.read(row);
                data.retain(|column, value| !gateway::same_value(value, stored.get(column).unwrap_or(&Value::Null)));
                if data.is_empty() {
                    continue;
                }
                if model.model.timestamps {
                    data.insert("updated_at".into(), json!(now));
                }
                db::table(table).filter(col("tenant_id").eq(tenant_id)).update(crate::table::values(&data)).await?;
            }
            None => {
                if model.singleton {
                    for (column, value) in &model.defaults {
                        data.entry(column.clone()).or_insert_with(|| value.clone());
                    }
                }
                data.insert("tenant_id".into(), json!(tenant_id));
                if model.model.timestamps {
                    data.insert("created_at".into(), json!(now.clone()));
                    data.insert("updated_at".into(), json!(now));
                }
                db::table(table).insert(crate::table::values(&data)).await?;
            }
        }
    }
    Ok(())
}

/// PHP `SettingsFields`: the bound fields of the layout by name.
struct Fields {
    fields: IndexMap<String, Value>,
}

impl Fields {
    fn of(layout: &Value) -> Self {
        let mut fields = IndexMap::new();
        let list = layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
        layout::walk(&list, &mut |field| {
            if let Some(name) = layout::field_name(field)
                && !name.is_empty()
                && !UNBOUND_TYPES.contains(&field.get("type").and_then(Value::as_str).unwrap_or_default())
                && !layout::is_computed(field)
            {
                fields.insert(name.to_owned(), field.clone());
            }
        });
        Self { fields }
    }

    fn is_read_only(&self, name: &str) -> bool {
        crate::link::truthy(self.fields.get(name).and_then(|field| field.get("readOnly")))
    }

    fn writable(&self) -> Vec<String> {
        self.fields.keys().filter(|name| !self.is_read_only(name)).cloned().collect()
    }

    /// PHP `sent()`: the writable values of the sent `record`.
    fn sent(&self, record: &Value) -> Map<String, Value> {
        let mut sent = Map::new();
        if !record.is_object() {
            return sent;
        }
        for name in self.writable() {
            if let Some(value) = crate::link::data_get(record, &name) {
                sent.insert(name, value.clone());
            }
        }
        sent
    }

    fn writable_keys(&self, settings: &dyn Settings) -> IndexMap<String, Vec<String>> {
        let mut keys: IndexMap<String, Vec<String>> = IndexMap::new();
        for name in self.writable() {
            let path = path_of(settings, &name);
            let (property, rest) = path.split_once('.').unwrap_or((path.as_str(), ""));
            let column = rest.split('.').next().unwrap_or_default().to_owned();
            let entry = keys.entry(property.to_owned()).or_default();
            if !entry.contains(&column) {
                entry.push(column);
            }
        }
        keys
    }
}

/// Whether the settings exist on the channel (PHP `opensChannel()`).
pub fn opens_channel(settings: &dyn Settings, ctx: &Ctx, channel: &str) -> bool {
    match settings.yaml() {
        None => channel == crate::resources::call::SCREEN,
        Some(component) => crate::app_configs::loader::opens_on("settings", component, channel, ctx.selected_app().as_deref()) == Some(true),
    }
}

/// PHP `Settings::permitted()`: the YAML's access rule and the object permission on every model.
pub async fn permitted(settings: &dyn Settings, ctx: &Ctx, write: bool) -> laravel::Result<bool> {
    let (Some(user), Some(tenant_id)) = (&ctx.user, ctx.tenant_id()) else {
        return Ok(false);
    };
    if let Some(component) = settings.yaml() {
        let rule = crate::screen_access::rule_of("settings", Some(component));
        if !crate::screen_access::verdict(ctx, rule.as_ref(), Some(tenant_id)).await?.allowed() {
            return Ok(false);
        }
    }
    let actor = crate::access::Actor { id: user.id, super_admin: user.super_admin };
    for model in settings.models() {
        let ability = if write { crate::access::OBJECT_WRITE } else { crate::access::OBJECT_READ };
        if !crate::access::object(&actor, tenant_id, ability, &model.model.class).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// PHP `SettingsGateway::read()`.
pub async fn read(settings: &dyn Settings, ctx: &Ctx) -> Result<Map<String, Value>> {
    let tenant_id = ctx.tenant_id().ok_or(ResourceError::NotFound)?;
    if !permitted(settings, ctx, false).await? {
        return Err(ResourceError::Forbidden(ctx.t("This action is unauthorized.")));
    }
    Ok(form_values(settings, &settings.load(ctx, tenant_id).await?))
}

/// PHP `SettingsGateway::update()`: the sent writable values, validated against the fields and the definition's rules.
pub async fn update(settings: &dyn Settings, ctx: &Ctx, record: &Value) -> Result<Map<String, Value>> {
    let tenant_id = ctx.tenant_id().ok_or(ResourceError::NotFound)?;
    if !permitted(settings, ctx, true).await? {
        return Err(ResourceError::Forbidden(ctx.t("This action is unauthorized.")));
    }
    let layout = settings.layout(ctx);
    let fields = Fields::of(&layout);
    let data = fields.sent(record);
    let mut values = settings.load(ctx, tenant_id).await?;
    let stored = form_values(settings, &values);
    for (name, value) in &data {
        crate::link::data_set(&mut values, &path_of(settings, name), value.clone());
    }
    let form = form_values(settings, &values);

    let main = settings.models().into_iter().next();
    let columns = match &main {
        Some(model) => crate::resources::model::columns(&model.model.table).await?,
        None => Vec::new(),
    };
    let form_value = Value::Object(form.clone());
    let mut rules: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut labels = Map::new();
    for (name, field) in &fields.fields {
        if !data.contains_key(name) || !layout::visible_on(field, &form_value) {
            continue;
        }
        let stored_value = crate::link::data_get(&Value::Object(stored.clone()), name).cloned().unwrap_or(Value::Null);
        rules.insert(name.clone(), gateway::field_rules(field, &columns, &stored_value));
        let label = ctx.t(&field.get("label").map(crate::routes::scalar).unwrap_or_default());
        if !label.is_empty() {
            labels.insert(name.clone(), json!(label));
        }
    }
    for (name, extra) in settings.rules(ctx, tenant_id).await? {
        rules.entry(name).or_default().extend(extra);
    }
    if let Err(errors) = gateway::run_validator(&form, &rules, &Map::new(), &labels, &ctx.locale) {
        // Laravel's message bag keeps a message once per field.
        let errors = errors
            .into_iter()
            .map(|(field, messages)| {
                let mut unique: Vec<String> = Vec::new();
                for message in messages {
                    if !unique.contains(&message) {
                        unique.push(message);
                    }
                }
                (field, unique)
            })
            .collect();
        return Err(ResourceError::Validation(errors));
    }
    settings.save(ctx, tenant_id, &values, &fields.writable_keys(settings)).await?;
    Ok(form_values(settings, &settings.load(ctx, tenant_id).await?))
}

/// PHP `FormPresenter::present()`: a form that is no record of a resource.
pub async fn present_form(ctx: &Ctx, id: &str, layout: Value, values: Map<String, Value>, save_url: Option<String>, can_save: bool) -> laravel::Result<Value> {
    present_form_with(ctx, id, layout, values, save_url, can_save, None, None).await
}

/// [`present_form`] of a form about the record $model_id that asks $save_confirm before it saves (a dialog).
#[allow(clippy::too_many_arguments)]
pub async fn present_form_with(
    ctx: &Ctx,
    id: &str,
    mut layout: Value,
    values: Map<String, Value>,
    save_url: Option<String>,
    can_save: bool,
    model_id: Option<&str>,
    save_confirm: Option<&str>,
) -> laravel::Result<Value> {
    let fields = crate::presenters::detail::choice_options(ctx, layout.get("fields").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), None).await?;
    layout["fields"] = Value::Array(fields.clone());
    if layout.get("theme").is_none_or(Value::is_null) {
        layout["theme"] = json!(crate::theme::FALLBACK);
    }
    let formatting = crate::formatting::of(ctx).await?;
    let text = |key: &str| layout.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(|text| ctx.t(text));
    let mut shortcuts = Map::new();
    if can_save {
        shortcuts.insert("save".into(), json!(crate::config::shortcut("save")));
    }
    Ok(json!({
        "page": {
            "id": id,
            "resource": "",
            "modelId": Value::Null,
            "canSave": can_save,
            "canDelete": false,
            "showSave": can_save,
            "showDelete": false,
            "saveLabel": text("saveLabel"),
            "saveConfirm": save_confirm.map(|confirm| ctx.t(confirm)),
            "deleteLabel": Value::Null,
            "deleteMessage": "",
            "shortcuts": shortcuts,
            "theme": layout["theme"].clone(),
            "modalTitle": ctx.t(&layout.get("title").map(crate::routes::scalar).unwrap_or_default()),
            "description": text("description"),
            "actions": crate::presenters::detail::actions(ctx, &layout, model_id, &values, None, &[], None),
        },
        "form": {
            "tabs": crate::presenters::detail::tabs(ctx, &layout, model_id, &values),
            "panels": crate::presenters::detail::panels(ctx, &formatting, &layout, model_id, &values, !can_save),
            "fields": crate::presenters::detail::writable_fields(&fields),
            "currency": crate::presenters::currency_config(ctx).await?,
            "language": crate::presenters::selected_language(ctx).await?,
        },
        "record": values,
        "version": Value::Null,
        "urls": { "save": save_url, "destroy": Value::Null, "index": Value::Null },
    }))
}

/// The registration of a settings page's routes: `screen("/customer/settings", "customer")` (PHP
/// `Route::noerd($uri, Settings::class)`).
pub struct Registration {
    uri: String,
    key: &'static str,
    name: Option<String>,
}

pub fn screen(uri: &str, key: &'static str) -> Registration {
    Registration { uri: uri.trim_end_matches('/').to_owned(), key, name: None }
}

impl Registration {
    pub fn name(mut self, base: &str) -> Self {
        self.name = Some(base.to_owned());
        self
    }

    pub fn register(self, router: &mut laravel::routing::Router) {
        let settings = get(self.key).unwrap_or_else(|| panic!("No settings [{}] are registered.", self.key));
        let yaml = settings.yaml().unwrap_or_else(|| panic!("The settings [{}] have no YAML to route.", self.key));
        let base = self.name.clone().unwrap_or_else(|| crate::screens::base_of(&self.uri));
        let screen = |page: &str| crate::routes::Screen {
            kind: crate::routes::ScreenKind::Settings,
            page: page.to_owned(),
            resource: None,
            list_yaml: None,
            detail_yaml: None,
            component: Some(yaml.to_owned()),
            base: Some(base.clone()),
        };
        crate::routes::name_screen(&base, "GET", &self.uri, screen("show"), Vec::new());
        crate::routes::name_screen(&format!("{base}.update"), "POST", &self.uri, screen("update"), Vec::new());
        router.get(&self.uri, show);
        router.post(&self.uri, update_screen);
    }
}

fn of_screen(screen: &crate::routes::Screen) -> Option<Arc<dyn Settings>> {
    let yaml = screen.component.as_deref()?;
    REGISTRY.read().expect("settings").values().find(|settings| settings.yaml() == Some(yaml)).cloned()
}

/// `GET {uri}` (PHP `SettingsController::show()`).
async fn show(request: laravel::http::Request) -> laravel::Result<laravel::http::Response> {
    use laravel::http::IntoResponse;

    let (ctx, screen, _) = match crate::screens::enter(request).await {
        Ok(entered) => entered,
        Err(response) => return Ok(response),
    };
    let Some(settings) = of_screen(&screen) else {
        return Ok(crate::screens::errors_page(&ctx, 404));
    };
    if !permitted(&*settings, &ctx, false).await? {
        return Ok(crate::screens::errors_page(&ctx, 403));
    }
    let name = ctx.route.clone().unwrap_or_default();
    let values = match read(&*settings, &ctx).await {
        Ok(values) => values,
        Err(ResourceError::Other(error)) => return Err(error),
        Err(_) => return Ok(crate::screens::errors_page(&ctx, 403)),
    };
    let can_save = permitted(&*settings, &ctx, true).await?;
    let detail = present_form(&ctx, &name.replace('.', "-"), settings.layout(&ctx), values, crate::routes::url_with(&format!("{name}.update"), &[]), can_save).await?;
    let mut props = laravel::inertia::Props::new();
    props.insert("screen", laravel::inertia::always(screen.kind.as_str()));
    props.insert("detail", detail);
    let page = settings.yaml().and_then(crate::app_configs::naming::page_of_component).unwrap_or_default();
    Ok(laravel::inertia::render(&page, props).into_response())
}

/// `POST {uri}` (PHP `SettingsController::update()`).
async fn update_screen(inertia: laravel::inertia::Inertia, request: laravel::http::Request) -> laravel::Result<laravel::http::Response> {
    let (ctx, screen, request) = match crate::screens::enter(request).await {
        Ok(entered) => entered,
        Err(response) => return Ok(response),
    };
    let Some(settings) = of_screen(&screen) else {
        return Ok(crate::screens::errors_page(&ctx, 404));
    };
    let input: Value = request.json().unwrap_or(Value::Null);
    let record = input.get("record").cloned().unwrap_or(Value::Null);
    let data = crate::frame::expects_data(&request) || request.wants_json();
    match update(&*settings, &ctx, &record).await {
        Ok(_) => Ok(crate::frame::done(&inertia, &request, Some(ctx.t("Saved")), None, false)),
        Err(ResourceError::Validation(errors)) => Ok(crate::frame::invalid(&ctx, &inertia, data, errors)),
        Err(ResourceError::Other(error)) => Err(error),
        Err(_) => Ok(crate::screens::status_answer(&ctx, 403, &ctx.t("This action is unauthorized."), data)),
    }
}
