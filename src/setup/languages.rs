//! The languages of a tenant (PHP `NoerdLanguageResource`, `NoerdLanguage`).

use std::sync::LazyLock;

use indexmap::IndexMap;
use laravel::db::{self, col, values};
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::admin_languages;
use crate::resources::call::Call;
use crate::resources::layout;
use crate::resources::model::{Cast, ModelSpec};
use crate::resources::{BoxFuture, Record, Resource, ResourceError, Result, gateway};

const TABLE: &str = "noerd_languages";

/// PHP `NoerdLanguage::CODE_PATTERN`.
pub(crate) static CODE_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z]{2,3}([-_][A-Za-z0-9]{2,4})?$").expect("code pattern"));

pub struct NoerdLanguageResource;

impl NoerdLanguageResource {
    /// PHP `assertCode()`: a language tag, unique in the tenant, with an installed translation unless the $stored
    /// language has it already.
    async fn assert_code(call: &Call, data: &Record, stored: Option<&Record>) -> Result<()> {
        let Some(code) = data.get("code") else {
            return Ok(());
        };
        let code = code.as_str().map(str::trim).unwrap_or_default().to_owned();
        if !CODE_PATTERN.is_match(&code) {
            return Err(invalid(call.ctx().t("The code must be a language code such as \"de\" or \"en-GB\".")));
        }
        let mut taken = db::table(TABLE).filter(col("tenant_id").eq(call.tenant_id()) & col("code").eq(code.clone()));
        if let Some(id) = stored.and_then(|record| record.get("id")).and_then(Value::as_i64) {
            taken = taken.filter(col("id").ne(id));
        }
        if taken.exists().await? {
            return Err(invalid(call.ctx().t("A language with this code already exists.")));
        }
        let kept = stored.and_then(|record| record.get("code")).and_then(Value::as_str) == Some(code.as_str());
        if !kept && !admin_languages::available().iter().any(|(known, _)| *known == code) {
            return Err(invalid(call.ctx().t("No translation is installed for this language.")));
        }
        Ok(())
    }

    /// PHP `NoerdLanguage::booted()` `saved`: one default per tenant, the first active one when none is left.
    async fn keep_one_default(tenant_id: i64, saved: &Record) -> laravel::Result<()> {
        let id = saved.get("id").and_then(Value::as_i64).unwrap_or_default();
        if truthy(saved.get("is_default")) {
            db::table(TABLE)
                .filter(col("tenant_id").eq(tenant_id) & col("id").ne(id) & col("is_default").eq(true))
                .update(values! { is_default: false, updated_at: laravel::now() })
                .await?;
        }
        Self::elect_default(tenant_id).await
    }

    async fn elect_default(tenant_id: i64) -> laravel::Result<()> {
        if db::table(TABLE).filter(col("tenant_id").eq(tenant_id) & col("is_default").eq(true)).exists().await? {
            return Ok(());
        }
        let first: Option<i64> = db::table(TABLE).filter(col("tenant_id").eq(tenant_id) & col("is_active").eq(true)).order_by("id").value("id").await?;
        if let Some(first) = first {
            db::table(TABLE).filter(col("id").eq(first)).update(values! { is_default: true, updated_at: laravel::now() }).await?;
        }
        Ok(())
    }
}

fn invalid(message: String) -> ResourceError {
    ResourceError::Validation(IndexMap::from([("code".to_owned(), vec![message])]))
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_i64() == Some(1),
        Some(Value::String(text)) => text == "1" || text == "true",
        _ => false,
    }
}

impl Resource for NoerdLanguageResource {
    fn key(&self) -> &'static str {
        "noerd_language"
    }

    fn model(&self) -> ModelSpec {
        ModelSpec::noerd("Noerd\\Models\\NoerdLanguage", TABLE).cast("is_active", Cast::Bool).cast("is_default", Cast::Bool)
    }

    fn list_yaml(&self) -> Option<&'static str> {
        Some("noerd::setup-languages-list")
    }

    fn detail_yaml(&self) -> Option<&'static str> {
        Some("noerd::setup-language-detail")
    }

    fn contract(&self) -> Value {
        json!({
            "label": "language",
            "fields": {
                "code": {
                    "type": "string",
                    "required": true,
                    "sortable": true,
                    "description": "A language tag such as \"de\" or \"en-GB\", unique per tenant.",
                    "max": 5,
                },
                "name": { "type": "string", "required": true, "sortable": true, "max": 255 },
                "is_active": { "type": "boolean", "sortable": true },
                "is_default": { "type": "boolean", "sortable": true },
                "sort_order": { "type": "integer", "nullable": true, "sortable": true },
            },
        })
    }

    fn defaults<'a>(&'a self, call: &'a Call, _given: &'a Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            let highest: Option<i64> = db::table(TABLE).filter(col("tenant_id").eq(call.tenant_id())).order_by(col("sort_order").desc()).value("sort_order").await?;
            let mut defaults = Record::new();
            defaults.insert("sort_order".into(), json!(highest.unwrap_or_default() + 1));
            defaults.insert("is_active".into(), json!(true));
            Ok(defaults)
        })
    }

    fn reactions(&self) -> Vec<&'static str> {
        vec!["code"]
    }

    /// The name follows the chosen language until somebody writes one of their own.
    fn react<'a>(&'a self, _call: &'a Call, _field: &'a str, mut values: Record, _record: Option<&'a Record>) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            let name = values.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
            let languages = admin_languages::available();
            if name.is_empty() || languages.iter().any(|(_, known)| *known == name) {
                let code = values.get("code").and_then(Value::as_str).unwrap_or_default();
                let chosen = languages.iter().find(|(known, _)| known == code).map_or(name, |(_, name)| name.clone());
                values.insert("name".into(), json!(chosen));
            }
            Ok(values)
        })
    }

    /// A new language is one the tenant does not have yet.
    fn detail_layout<'a>(&'a self, call: &'a Call, mut layout: Value, _query: &'a Map<String, Value>, model_id: Option<&'a str>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            if model_id.is_some() {
                return Ok(layout);
            }
            let held: Vec<String> = db::table(TABLE).filter(col("tenant_id").eq(call.tenant_id())).pluck("code").await?;
            let mut languages = admin_languages::available();
            languages.retain(|(code, _)| !held.contains(code));
            let options = admin_languages::rows(&languages);
            let fields = layout::map_fields(layout.get("fields").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), &mut |mut field| {
                if layout::picklist(&field) == Some(admin_languages::PICKLIST) {
                    field["options"] = json!(options);
                }
                field
            });
            layout["fields"] = Value::Array(fields);
            Ok(layout)
        })
    }

    fn perform_create<'a>(&'a self, call: &'a Call, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            Self::assert_code(call, &data, None).await?;
            let created = gateway::insert(call, data).await?;
            Self::keep_one_default(call.tenant_id(), &created).await?;
            Ok(created)
        })
    }

    fn perform_update<'a>(&'a self, call: &'a Call, record: Record, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            Self::assert_code(call, &data, Some(&record)).await?;
            let updated = gateway::update_row(call, &record, data).await?;
            Self::keep_one_default(call.tenant_id(), &updated).await?;
            Ok(updated)
        })
    }

    fn perform_delete<'a>(&'a self, call: &'a Call, record: &'a Record) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            gateway::delete_row(call, record).await?;
            if truthy(record.get("is_default")) {
                Self::elect_default(call.tenant_id()).await?;
            }
            Ok(())
        })
    }

    fn deletion_blocker<'a>(&'a self, call: &'a Call, record: &'a Record) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            if truthy(record.get("is_default")) {
                return Ok(Some(call.ctx().t("The default language cannot be deleted.")));
            }
            let tenant_id = record.get("tenant_id").and_then(Value::as_i64).unwrap_or(call.tenant_id());
            if db::table(TABLE).filter(col("tenant_id").eq(tenant_id)).count().await? <= 1 {
                return Ok(Some(call.ctx().t("The last language cannot be deleted.")));
            }
            Ok(None)
        })
    }
}
