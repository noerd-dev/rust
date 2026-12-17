//! The system settings of a tenant (PHP `SystemSettingsDefinition`, `SystemSettingsController`): currency, document
//! locale and the language new users start with.

use indexmap::IndexMap;
use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::inertia::{self, Inertia, Props};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::resources::model::ModelSpec;
use crate::resources::{BoxFuture, ResourceError};
use crate::settings::{self, MODEL, Settings, SettingsModel};

const KEY: &str = "system";

pub struct SystemSettings;

fn uses_currency() -> bool {
    true
}

impl Settings for SystemSettings {
    fn key(&self) -> &'static str {
        KEY
    }

    fn yaml(&self) -> Option<&'static str> {
        Some("noerd::system-settings")
    }

    fn models(&self) -> Vec<SettingsModel> {
        vec![SettingsModel { property: MODEL, model: ModelSpec::plain("Noerd\\Models\\NoerdSettings", "noerd_settings"), singleton: true, defaults: Map::new() }]
    }

    fn load<'a>(&'a self, ctx: &'a Ctx, tenant_id: i64) -> BoxFuture<'a, laravel::Result<Map<String, Value>>> {
        Box::pin(async move {
            let mut values = settings::load_models(&self.models(), tenant_id).await?;
            let mut model = match values.get(MODEL) {
                Some(Value::Object(map)) => map.clone(),
                _ => Map::new(),
            };
            let currency = match model.get("currency").and_then(Value::as_str) {
                Some(currency) => currency.to_owned(),
                None => crate::formatting::currency_for_tenant(Some(tenant_id)).await?,
            };
            let locale = match model.get("locale").and_then(Value::as_str).filter(|locale| crate::formatting::is_supported(Some(locale))) {
                Some(locale) => locale.to_owned(),
                None => crate::formatting::tenant_locale(Some(tenant_id), &ctx.locale).await?,
            };
            model.insert("currency".into(), json!(currency));
            model.insert("locale".into(), json!(locale));
            model.insert("default_language".into(), json!(crate::picklists::default_user_language(tenant_id).await?));
            values.insert(MODEL.into(), Value::Object(model));
            Ok(values)
        })
    }

    fn rules<'a>(&'a self, ctx: &'a Ctx, _tenant_id: i64) -> BoxFuture<'a, laravel::Result<IndexMap<String, Vec<String>>>> {
        Box::pin(async move {
            let mut rules = IndexMap::new();
            rules.insert("locale".to_owned(), vec!["required".to_owned(), format!("in:{}", crate::formatting::SUPPORTED_LOCALES.join(","))]);
            let languages: Vec<String> = match crate::picklists::options(crate::picklists::USER_LANGUAGES, crate::picklists::PicklistCall::new(ctx)).await? {
                Some(options) => options.iter().filter_map(|option| option.get("value")).map(crate::routes::scalar).collect(),
                None => Vec::new(),
            };
            rules.insert("default_language".to_owned(), vec!["required".to_owned(), format!("in:{}", languages.join(","))]);
            if uses_currency() {
                let codes: Vec<&str> = crate::formatting::CURRENCIES.iter().map(|(code, _)| *code).collect();
                rules.insert("currency".to_owned(), vec!["required".to_owned(), format!("in:{}", codes.join(","))]);
            }
            Ok(rules)
        })
    }

    fn layout(&self, ctx: &Ctx) -> Value {
        let mut layout = crate::app_configs::loader::settings_config("noerd::system-settings", ctx.selected_app().as_deref());
        if !uses_currency()
            && let Some(Value::Array(fields)) = layout.get_mut("fields")
        {
            fields.retain(|field| field.get("field").and_then(Value::as_str) != Some("currency"));
        }
        layout
    }
}

fn answer_error(ctx: &Ctx, inertia: &Inertia, request: &Request, error: ResourceError) -> Response {
    match error {
        ResourceError::Validation(errors) => crate::frame::invalid(ctx, inertia, crate::frame::expects_data(request) || request.wants_json(), errors),
        ResourceError::Forbidden(_) => crate::errors::page(StatusCode::FORBIDDEN),
        ResourceError::NotFound => crate::errors::page(StatusCode::NOT_FOUND),
        ResourceError::Other(error) => error.into_response(),
        ResourceError::Refused(message) | ResourceError::Conflict(message) | ResourceError::Unknown(message) => crate::errors::plain(StatusCode::UNPROCESSABLE_ENTITY, &message),
    }
}

/// `GET /noerd/setup/system-settings` (`noerd.system-settings`).
pub async fn show(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let definition = SystemSettings;
    if !settings::opens_channel(&definition, &ctx, crate::resources::call::SCREEN) {
        return Ok(crate::errors::page(StatusCode::NOT_FOUND));
    }
    let values = match settings::read(&definition, &ctx).await {
        Ok(values) => values,
        Err(error) => return Ok(answer_error(&ctx, &inertia, &request, error)),
    };
    let detail = settings::present_form(&ctx, "system-settings", definition.layout(&ctx), values, crate::routes::url_with("noerd.system-settings.update", &[]), true).await?;
    let mut props = Props::new();
    props.insert("detail", detail);
    Ok(inertia::render("noerd/setup/SystemSettings", props).into_response())
}

/// `POST /noerd/setup/system-settings` (`noerd.system-settings.update`).
pub async fn update(inertia: Inertia, request: Request) -> laravel::Result<Response> {
    let ctx = Ctx::from(&request).await?;
    let definition = SystemSettings;
    if !settings::opens_channel(&definition, &ctx, crate::resources::call::SCREEN) {
        return Ok(crate::errors::page(StatusCode::NOT_FOUND));
    }
    let input: Value = request.json().unwrap_or(Value::Null);
    let record = input.get("record").cloned().unwrap_or(Value::Null);
    if let Err(error) = settings::update(&definition, &ctx, &record).await {
        return Ok(answer_error(&ctx, &inertia, &request, error));
    }
    Ok(crate::frame::done(&inertia, &request, Some(ctx.t("Saved")), None, false))
}
