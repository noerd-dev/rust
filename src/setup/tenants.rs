//! The tenants an administrator manages (PHP `NoerdTenantResource`): no tenant of its own, never created or deleted
//! on a screen.

use laravel::db::col;
use serde_json::{Value, json};

use crate::resources::call::Call;
use crate::resources::definition::Operation;
use crate::resources::model::ModelSpec;
use crate::resources::{BoxFuture, Resource};

pub struct NoerdTenantResource;

impl Resource for NoerdTenantResource {
    fn key(&self) -> &'static str {
        "noerd_tenant"
    }

    fn model(&self) -> ModelSpec {
        let mut model = ModelSpec::plain("Noerd\\Models\\NoerdTenant", "noerd_tenants").hidden(&["remember_token", "created_at", "updated_at"]);
        model.guarded = crate::resources::model::Guarded::Columns(vec!["id".into(), "created_at".into(), "updated_at".into()]);
        model.cast("email_verified_at", crate::resources::model::Cast::DateTime)
    }

    fn list_yaml(&self) -> Option<&'static str> {
        Some("noerd::tenants-list")
    }

    fn detail_yaml(&self) -> Option<&'static str> {
        Some("noerd::tenant-detail")
    }

    fn contract(&self) -> Value {
        json!({
            "label": "tenant",
            "operations": ["list", "get", "update"],
            "tenantColumn": null,
            "fields": {
                "name": { "type": "string", "required": true, "sortable": true, "min": 3, "max": 255 },
            },
        })
    }

    fn owns_model(&self) -> bool {
        false
    }

    fn permitted_for<'a>(&'a self, call: &'a Call, _operation: Operation) -> BoxFuture<'a, laravel::Result<Option<bool>>> {
        Box::pin(async move {
            let Some(user) = &call.ctx().user else {
                return Ok(Some(false));
            };
            Ok(Some(user.super_admin || !user.administered_tenant_ids().await?.is_empty()))
        })
    }

    fn new_query(&self, call: &Call) -> laravel::db::Builder {
        let query = call.model.query(None);
        match &call.ctx().user {
            None => query.filter(col("noerd_tenants.id").is_in(Vec::<i64>::new())),
            Some(user) if user.super_admin => query,
            Some(user) => query.filter(col("noerd_tenants.id").is_in(
                laravel::db::table("noerd_users_tenants")
                    .select(["tenant_id"])
                    .filter(col("user_id").eq(user.id) & col("profile_key").eq(crate::models::Profile::Admin.key())),
            )),
        }
    }
}
