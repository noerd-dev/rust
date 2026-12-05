use laravel::db::{self, col, values};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use super::NoerdUser;

#[model]
pub struct Tenant {
    pub id: i64,
    pub name: String,
    pub uuid: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Tenant {
    /// Make $user a member of the tenant under $profile (`ADMIN`, `USER`, …).
    pub async fn add_member(&self, user: &NoerdUser, profile: Option<&str>) -> laravel::Result<()> {
        let now = laravel::now();

        db::table("users_tenants")
            .insert_or_ignore(values! {
                user_id: user.id,
                tenant_id: self.id,
                profile_key: profile,
                created_at: &now,
                updated_at: &now,
            })
            .await?;

        Ok(())
    }

    /// Give the tenant access to an app (the `tenant_app` pivot).
    pub async fn assign_app(&self, app: &TenantApp) -> laravel::Result<()> {
        let now = laravel::now();

        db::table("tenant_app")
            .insert_or_ignore(values! {
                tenant_app_id: app.id,
                tenant_id: self.id,
                is_hidden: false,
                sort_order: 0,
                created_at: &now,
                updated_at: &now,
            })
            .await?;

        crate::tenancy::app_assigned(self.id, &app.name).await
    }

    /// The active apps of the tenant in their sort order.
    pub async fn apps(&self) -> laravel::Result<Vec<TenantApp>> {
        let ids: Vec<i64> = db::table("tenant_app")
            .filter(col("tenant_id").eq(self.id) & col("is_hidden").eq(false))
            .order_by("sort_order")
            .order_by("tenant_app_id")
            .pluck("tenant_app_id")
            .await?;

        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut apps = TenantApp::query()
            .filter(TenantApp::id.is_in(&ids) & TenantApp::is_active.eq(true))
            .get()
            .await?;
        apps.sort_by_key(|app| ids.iter().position(|id| *id == app.id));

        Ok(apps)
    }
}

#[factory(Tenant)]
pub struct TenantFactory;

impl TenantFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Tenant> {
        create!(Tenant {
            name: fake.company(),
            uuid: fake.uuid().to_string(),
        })
    }
}

/// An app of the installation (`CUSTOMER`, `SETUP`, …): one entry of the app bar.
#[model]
pub struct TenantApp {
    pub id: i64,
    pub title: String,
    pub name: String,
    pub icon: String,
    pub route: String,
    #[default]
    pub is_active: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl TenantApp {
    /// The app named $name, created in its canonical shape when it is missing.
    pub async fn ensure(name: &str, title: &str, icon: &str, route: &str) -> laravel::Result<Self> {
        if let Some(app) = Self::first_where(Self::name.eq(name)).await? {
            return Ok(app);
        }

        create!(TenantApp { name, title, icon, route, is_active: true }).await
    }
}

#[factory(TenantApp)]
pub struct TenantAppFactory;

impl TenantAppFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<TenantApp> {
        let name = fake.unique().word().to_uppercase();

        create!(TenantApp {
            title: name.clone(),
            name,
            icon: "noerd::icons.app",
            route: "noerd-apps",
        })
    }
}
