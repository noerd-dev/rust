use laravel::db::{self, col, values};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::Value;

use super::{NoerdApp, NoerdUser, Profile};
use crate::events::{TenantAppAssigned, TenantAppRemoved, TenantCreated, TenantMemberAdded, TenantMemberRemoved};

/// A tenant: the company a person works for (`noerd_tenants`).
#[model]
pub struct NoerdTenant {
    pub id: i64,
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// One app of a tenant with its pivot (`noerd_tenant_app`).
#[derive(Clone, Debug)]
pub struct TenantApp {
    pub app: NoerdApp,
    pub is_hidden: bool,
    pub sort_order: i64,
}

impl NoerdTenant {
    /// Create the tenant with its default languages and countries, and
    /// announce it (PHP `NoerdTenant::created`).
    pub async fn create_named(name: &str) -> laravel::Result<Self> {
        let tenant = create!(NoerdTenant { name }).await?;
        let id = tenant.id;

        crate::tenancy::run(id, async move {
            crate::provision::ensure_defaults(id).await?;
            laravel::event::dispatch(TenantCreated { tenant_id: id }).await
        })
        .await?;

        Ok(tenant)
    }

    /// Make $user a member under $profile (`ADMIN`, `USER`, a module's key).
    /// `false` when they are a member already.
    pub async fn add_member(&self, user: &NoerdUser, profile: Option<&str>) -> laravel::Result<bool> {
        assert_profile(profile)?;
        if user.is_member_of(self.id).await? {
            return Ok(false);
        }

        let now = laravel::now();
        db::table("noerd_users_tenants")
            .insert(values! { user_id: user.id, tenant_id: self.id, profile_key: profile, created_at: &now, updated_at: &now })
            .await?;

        let (tenant_id, user_id) = (self.id, user.id);
        crate::tenancy::run(tenant_id, laravel::event::dispatch(TenantMemberAdded { tenant_id, user_id })).await?;

        Ok(true)
    }

    /// Change the profile of the member $user; `false` for no member.
    pub async fn set_member_profile(&self, user: &NoerdUser, profile: Option<&str>) -> laravel::Result<bool> {
        assert_profile(profile)?;
        if !user.is_member_of(self.id).await? {
            return Ok(false);
        }

        db::table("noerd_users_tenants")
            .filter(col("user_id").eq(user.id) & col("tenant_id").eq(self.id))
            .update(values! { profile_key: profile, updated_at: laravel::now() })
            .await?;

        Ok(true)
    }

    /// Whether $user is the only administrator of the tenant.
    pub async fn is_last_admin(&self, user: &NoerdUser) -> laravel::Result<bool> {
        let admins: Vec<i64> = db::table("noerd_users_tenants")
            .filter(col("tenant_id").eq(self.id) & col("profile_key").eq(Profile::Admin.key()))
            .pluck("user_id")
            .await?;

        Ok(admins.contains(&user.id) && admins.iter().all(|id| *id == user.id))
    }

    /// End the membership of $user; `false` for no member. A user who
    /// selected the tenant loses the selection.
    pub async fn remove_member(&self, user: &NoerdUser) -> laravel::Result<bool> {
        let removed = db::table("noerd_users_tenants").filter(col("user_id").eq(user.id) & col("tenant_id").eq(self.id)).delete().await?;
        if removed == 0 {
            return Ok(false);
        }

        if !user.super_admin {
            db::table("noerd_user_settings")
                .filter(col("user_id").eq(user.id) & col("selected_tenant_id").eq(self.id))
                .update(values! { selected_tenant_id: None::<i64> })
                .await?;
        }

        let (tenant_id, user_id) = (self.id, user.id);
        crate::tenancy::run(tenant_id, laravel::event::dispatch(TenantMemberRemoved { tenant_id, user_id })).await?;

        Ok(true)
    }

    /// The active apps of the tenant with their pivot, by sort order (PHP `tenantApps`).
    pub async fn tenant_apps(&self) -> laravel::Result<Vec<TenantApp>> {
        apps_of(self.id).await
    }

    /// Give the tenant the app $app; `false` while it has it. Without a
    /// `sort_order` the app goes to the end.
    pub async fn assign_app(&self, app: &NoerdApp, is_hidden: bool, sort_order: Option<i64>) -> laravel::Result<bool> {
        let assigned = db::table("noerd_tenant_app").filter(col("tenant_id").eq(self.id) & col("tenant_app_id").eq(app.id)).exists().await?;
        if assigned {
            return Ok(false);
        }

        let sort_order = match sort_order {
            Some(sort_order) => sort_order,
            None => db::table("noerd_tenant_app").filter(col("tenant_id").eq(self.id)).max::<i64>("sort_order").await?.unwrap_or(0) + 1,
        };
        let now = laravel::now();
        db::table("noerd_tenant_app")
            .insert(values! { tenant_app_id: app.id, tenant_id: self.id, is_hidden: is_hidden, sort_order: sort_order, created_at: &now, updated_at: &now })
            .await?;

        let (tenant_id, app_name) = (self.id, app.name.clone());
        crate::tenancy::run(tenant_id, async move {
            crate::tenancy::app_assigned(tenant_id, &app_name).await?;
            laravel::event::dispatch(TenantAppAssigned { tenant_id, app_name }).await
        })
        .await?;

        Ok(true)
    }

    /// Take the app $app away; `false` while the tenant lacks it.
    pub async fn remove_app(&self, app: &NoerdApp) -> laravel::Result<bool> {
        let removed = db::table("noerd_tenant_app").filter(col("tenant_id").eq(self.id) & col("tenant_app_id").eq(app.id)).delete().await?;
        if removed == 0 {
            return Ok(false);
        }

        let (tenant_id, app_name) = (self.id, app.name.clone());
        crate::tenancy::run(tenant_id, laravel::event::dispatch(TenantAppRemoved { tenant_id, app_name })).await?;

        Ok(true)
    }
}

/// The active apps of the tenant $tenant_id with their pivot, by sort order.
pub async fn apps_of(tenant_id: i64) -> laravel::Result<Vec<TenantApp>> {
    let rows = crate::table::rows(
        &db::table("noerd_tenant_app")
            .select(["tenant_app_id", "is_hidden", "sort_order"])
            .filter(col("tenant_id").eq(tenant_id))
            .order_by("sort_order")
            .order_by("id"),
    )
    .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<i64> = rows.iter().filter_map(|row| row.get("tenant_app_id").and_then(Value::as_i64)).collect();
    let apps = NoerdApp::query().filter(NoerdApp::id.is_in(&ids) & NoerdApp::is_active.eq(true)).get().await?;

    Ok(rows
        .iter()
        .filter_map(|row| {
            let id = row.get("tenant_app_id").and_then(Value::as_i64)?;
            let app = apps.iter().find(|app| app.id == id)?.clone();
            Some(TenantApp {
                app,
                is_hidden: crate::link::truthy(row.get("is_hidden")),
                sort_order: row.get("sort_order").and_then(Value::as_i64).unwrap_or_default(),
            })
        })
        .collect())
}

fn assert_profile(profile: Option<&str>) -> laravel::Result<()> {
    match profile {
        Some(key) if !crate::registry::profiles().has(key) => Err(crate::error(500, format!("Unknown profile [{key}]."))),
        _ => Ok(()),
    }
}

#[factory(NoerdTenant)]
pub struct NoerdTenantFactory;

impl NoerdTenantFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<NoerdTenant> {
        create!(NoerdTenant { name: fake.company() })
    }
}
