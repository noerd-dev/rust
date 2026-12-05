//! Setup → Tenants: the tenants a person administers, creating and deleting
//! them (PHP `TenantsList`, `TenantDetail`, `CreateTenant`,
//! `CreateTenantForm`, `TenantDeleteModal`, `TenantDeletionService`).

use std::sync::{Arc, LazyLock, RwLock};

use laravel::db::{self, Builder, col, values};
use laravel::model::create;
use serde_json::{Map, Value, json};

use crate::detail::{self, DetailHooks, DetailOptions};
use crate::list::{self, ListOptions, NoListHooks};
use crate::models::{Tenant, TenantApp};
use crate::presenter::Hooks;
use crate::resource::{ListQuery, SharedResource};
use crate::screens::{self, BoxFuture, Cx, Screen, object};
use crate::table::{TableHooks, TableResource};

use super::users::{admin_tenants, is_admin};

type Blocker = Box<dyn Fn(i64) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync>;

static BLOCKERS: LazyLock<RwLock<Vec<Arc<Blocker>>>> = LazyLock::new(Default::default);

/// Register a reason a tenant may not be deleted (a module with records that must stay).
pub fn register_deletion_blocker(blocker: impl Fn(i64) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync + 'static) {
    BLOCKERS.write().expect("tenant blockers").push(Arc::new(Box::new(blocker)));
}

async fn blockers(tenant_id: i64) -> laravel::Result<Vec<String>> {
    let registered: Vec<Arc<Blocker>> = BLOCKERS.read().expect("tenant blockers").clone();
    let mut reasons = Vec::new();
    for blocker in registered {
        if let Some(reason) = blocker(tenant_id).await?.filter(|reason| !reason.is_empty()) {
            reasons.push(reason);
        }
    }
    Ok(reasons)
}

/// Whether $user may create a tenant.
pub async fn may_create_tenant(cx: &Cx) -> laravel::Result<bool> {
    let Some(user) = cx.user.as_ref() else { return Ok(false) };
    Ok(crate::config::tenants_multiple() && crate::config::new_tenant() && is_admin(user).await?)
}

/// Every tenant for a super admin, the administered ones else.
struct TenantScope;

impl TableHooks for TenantScope {
    fn list_scope<'a>(&'a self, query: Builder, list: &'a ListQuery) -> BoxFuture<'a, laravel::Result<Option<Builder>>> {
        Box::pin(async move {
            let Some(actor) = (match list.actor {
                Some(id) => crate::models::NoerdUser::find(id).await?,
                None => None,
            }) else {
                return Ok(None);
            };
            if actor.super_admin {
                return Ok(Some(query));
            }
            let ids: Vec<i64> = admin_tenants(&actor).await?.iter().map(|tenant| tenant.id).collect();
            if ids.is_empty() {
                return Ok(None);
            }
            Ok(Some(query.filter(col("tenants.id").is_in(&ids))))
        })
    }
}

struct TenantDetail;

impl Hooks for TenantDetail {}

impl DetailHooks for TenantDetail {
    fn default_model_id(&self, cx: &Cx) -> Option<i64> {
        cx.tenant_id
    }

    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let Some(user) = cx.user.clone() else { laravel::abort!(403) };
            let id = detail::model_id_of(cx.get("modelId"));
            let allowed = user.super_admin || match id {
                Some(id) => admin_tenants(&user).await?.iter().any(|tenant| tenant.id == id),
                None => false,
            };
            if !allowed {
                laravel::abort!(403);
            }
            Ok(())
        })
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, _params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            if method != "delete" {
                return Ok(false);
            }
            let super_admin = cx.user.as_ref().is_some_and(|user| user.super_admin);
            if let (true, Some(id)) = (super_admin, detail::model_id_of(cx.get("modelId"))) {
                crate::modal::dispatch(cx, None, Some("noerd::tenant-delete-modal"), json!({ "tenantId": id }));
            }
            Ok(true)
        })
    }

    fn present<'a>(&'a self, cx: &'a mut Cx, props: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let super_admin = cx.user.as_ref().is_some_and(|user| user.super_admin);
            let can_delete = super_admin && detail::model_id_of(cx.get("modelId")).is_some();
            if let Some(Value::Object(page)) = props.get_mut("page") {
                page.insert("modalTitle".to_owned(), json!(crate::i18n::translate(cx, "Tenant")));
                page.insert("showDelete".to_owned(), json!(true));
                page.insert("canDelete".to_owned(), json!(can_delete));
                page.insert("deleteLabel".to_owned(), json!(crate::i18n::translate(cx, "Delete tenant")));
            }
            Ok(())
        })
    }
}

/// `noerd::tenant-delete-modal`: confirm a tenant's deletion by its name.
struct TenantDeleteModal;

impl TenantDeleteModal {
    async fn tenant(cx: &Cx) -> laravel::Result<Tenant> {
        let id = cx.int("tenantId").unwrap_or_default();
        Tenant::find(id).await?.ok_or_else(|| crate::error(404, "No such tenant."))
    }

    async fn reasons(cx: &Cx, tenant_id: i64) -> laravel::Result<Vec<String>> {
        let mut reasons = blockers(tenant_id).await?;
        if cx.tenant_id == Some(tenant_id) {
            reasons.insert(0, crate::i18n::translate(cx, "You are working in this tenant. Switch to another tenant first."));
        }
        Ok(reasons)
    }

    fn authorize(cx: &Cx) -> laravel::Result<()> {
        if cx.user.as_ref().is_some_and(|user| user.super_admin) { Ok(()) } else { Err(crate::error(403, "Only a super admin deletes a tenant.")) }
    }
}

impl Screen for TenantDeleteModal {
    fn writable(&self) -> Vec<&'static str> {
        vec!["confirmation"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        Self::authorize(cx)?;
        let id = cx.param_int("tenantId").unwrap_or_default();
        let tenant = Tenant::find(id).await?.ok_or_else(|| crate::error(404, "No such tenant."))?;
        cx.state = object(json!({ "tenantId": tenant.id, "confirmation": "" }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if method != "deleteTenant" {
            return Ok(());
        }
        Self::authorize(cx)?;
        let tenant = Self::tenant(cx).await?;
        if !Self::reasons(cx, tenant.id).await?.is_empty() {
            return Ok(());
        }
        if cx.string("confirmation").trim() != tenant.name {
            cx.error("confirmation", crate::i18n::translate(cx, "The name does not match the tenant."));
            return Ok(());
        }

        db::table("users_tenants").filter(col("tenant_id").eq(tenant.id)).delete().await?;
        db::table("noerd_user_settings").filter(col("selected_tenant_id").eq(tenant.id)).update(values! { selected_tenant_id: None::<i64> }).await?;
        db::table("tenants").filter(col("id").eq(tenant.id)).delete().await?;
        cx.redirect(cx.url("/noerd/setup/tenants"));
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let tenant = Self::tenant(cx).await?;
        Ok(json!({ "tenantName": tenant.name, "blockers": Self::reasons(cx, tenant.id).await? }))
    }
}

/// `noerd::create-tenant`: the page around the form.
struct CreateTenant;

impl Screen for CreateTenant {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        cx.state = Map::new();
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({ "form": cx.child("create-tenant-form", "noerd::create-tenant-form", Map::new()).await? }))
    }
}

/// `noerd::create-tenant-form`: name a new tenant and become its admin.
struct CreateTenantForm;

impl Screen for CreateTenantForm {
    fn writable(&self) -> Vec<&'static str> {
        vec!["name", "showSuccess"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        if !may_create_tenant(cx).await? {
            laravel::abort!(403);
        }
        cx.state = object(json!({ "name": "", "showSuccess": false }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        match method {
            "goHome" => {
                cx.redirect(cx.url("/noerd/apps"));
                Ok(())
            }
            "createTenant" => {
                if !may_create_tenant(cx).await? {
                    laravel::abort!(403);
                }
                let name = cx.string("name").trim().to_owned();
                let length = name.chars().count();
                let t = |key: &str| crate::i18n::translate(cx, key);
                if name.is_empty() {
                    cx.error("name", t("The name field is required."));
                } else if length < 3 {
                    cx.error("name", t("The name field must be at least 3 characters."));
                } else if length > 50 {
                    cx.error("name", t("The name field must not be greater than 50 characters."));
                }
                if cx.has_errors() {
                    return Ok(());
                }

                let Some(user) = cx.user.clone() else { laravel::abort!(403) };
                let uuid = uuid_v4();
                let tenant = create!(Tenant { name: name.as_str(), uuid: uuid.as_str() }).await?;
                super::ensure_tenant_defaults(tenant.id).await?;
                tenant.add_member(&user, Some("ADMIN")).await?;

                if user.super_admin
                    && let Some(selected) = cx.tenant_id
                {
                    let pivots = crate::table::rows(&db::table("tenant_app").filter(col("tenant_id").eq(selected))).await?;
                    for pivot in pivots {
                        let Some(app) = TenantApp::find(pivot.get("tenant_app_id").and_then(screens::as_int).unwrap_or_default()).await? else { continue };
                        let now = laravel::now();
                        db::table("tenant_app")
                            .insert_or_ignore(values! {
                                tenant_app_id: app.id,
                                tenant_id: tenant.id,
                                is_hidden: pivot.get("is_hidden").is_some_and(crate::list::truthy),
                                sort_order: pivot.get("sort_order").and_then(screens::as_int).unwrap_or_default(),
                                created_at: &now,
                                updated_at: &now,
                            })
                            .await?;
                    }
                }

                user.select_tenant(Some(tenant.id)).await?;
                cx.session.put(crate::tenancy::SELECTED_TENANT, tenant.id);
                cx.set("showSuccess", true);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn present(&self, _cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!([]))
    }
}

/// A random UUID (version 4).
pub fn uuid_v4() -> String {
    use rand::Rng;
    let mut bytes: [u8; 16] = rand::rng().random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex::encode(bytes);
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

pub fn register() {
    let resource: SharedResource = Arc::new(TableResource::new("tenant", "tenants").with(TenantScope));
    list::register_with(
        "noerd::tenants-list",
        resource.clone(),
        ListOptions { detail_route: Some("noerd.tenant.detail"), detail_component: Some("noerd::tenant-detail"), expose_detail: true, ..Default::default() },
        NoListHooks,
    );
    detail::register_shared("noerd::tenant-detail", Some(resource), DetailOptions { list: Some("noerd::tenants-list"), url_alias: Some("tenantId"), ..Default::default() }, TenantDetail);
    screens::register("noerd::tenant-delete-modal", TenantDeleteModal);
    screens::register("noerd::create-tenant", CreateTenant);
    screens::register("noerd::create-tenant-form", CreateTenantForm);
}
