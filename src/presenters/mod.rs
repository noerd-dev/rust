//! The props of the resource screens (PHP `Noerd\Presenters`).

pub mod filters;
pub mod list;
pub mod saved_filters;
pub mod detail;

use serde_json::{Value, json};

use crate::ctx::Ctx;

/// The currency the form fields of the tenant enter (PHP `CurrencyHelper::configForTenant()`).
pub async fn currency_config(ctx: &Ctx) -> laravel::Result<Value> {
    Ok(json!(crate::formatting::config_for_tenant(ctx, None, None).await?))
}

/// The content language a form edits in (PHP `FormPresenter::language()`).
pub async fn selected_language(ctx: &Ctx) -> laravel::Result<String> {
    crate::formatting::selected_language_code(ctx).await
}
