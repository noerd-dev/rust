use laravel::auth::{Authenticatable, RememberToken};
use laravel::db::{self, col, values};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// A person who signs in to noerd. The e-mail address is optional because an
/// installation may allow username logins instead.
#[model]
#[derive(Authenticatable)]
pub struct NoerdUser {
    pub id: i64,
    pub name: String,
    pub email: Option<String>,
    pub username: Option<String>,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[default]
    pub super_admin: bool,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub api_token: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl NoerdUser {
    /// The two letters of the avatar in the top bar.
    pub fn initials(&self) -> String {
        self.name
            .split_whitespace()
            .filter_map(|part| part.chars().next())
            .take(2)
            .flat_map(char::to_uppercase)
            .collect()
    }

    /// The tenants the user is a member of, by id.
    pub async fn tenant_ids(&self) -> laravel::Result<Vec<i64>> {
        db::table("users_tenants")
            .filter(col("user_id").eq(self.id))
            .order_by("tenant_id")
            .pluck("tenant_id")
            .await
    }

    pub async fn is_member_of(&self, tenant_id: i64) -> laravel::Result<bool> {
        db::table("users_tenants")
            .filter(col("user_id").eq(self.id) & col("tenant_id").eq(tenant_id))
            .exists()
            .await
    }

    /// The profile the user holds in a tenant (`ADMIN`, `USER`, a module's key).
    pub async fn profile_in(&self, tenant_id: i64) -> laravel::Result<Option<String>> {
        Ok(db::table("users_tenants")
            .filter(col("user_id").eq(self.id) & col("tenant_id").eq(tenant_id))
            .value::<Option<String>>("profile_key")
            .await?
            .flatten())
    }

    pub async fn is_admin_of(&self, tenant_id: i64) -> laravel::Result<bool> {
        Ok(self.super_admin || self.profile_in(tenant_id).await?.as_deref() == Some("ADMIN"))
    }

    pub async fn settings(&self) -> laravel::Result<UserSetting> {
        if let Some(settings) = UserSetting::first_where(UserSetting::user_id.eq(self.id)).await? {
            return Ok(settings);
        }

        create!(UserSetting { user_id: self.id, locale: "en" }).await
    }

    pub async fn select_tenant(&self, tenant_id: Option<i64>) -> laravel::Result<()> {
        self.settings().await?;

        db::table("noerd_user_settings")
            .filter(col("user_id").eq(self.id))
            .update(values! { selected_tenant_id: tenant_id })
            .await?;

        Ok(())
    }
}

#[factory(NoerdUser)]
pub struct NoerdUserFactory;

impl NoerdUserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<NoerdUser> {
        create!(NoerdUser {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }
}

/// Per-user settings: the selected tenant and the interface language.
#[model(table = "noerd_user_settings")]
pub struct UserSetting {
    pub id: i64,
    pub user_id: i64,
    pub selected_tenant_id: Option<i64>,
    #[default]
    pub locale: String,
    pub format_locale: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
