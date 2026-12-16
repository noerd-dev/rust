use std::sync::Arc;

use laravel::auth::{Authenticatable, RememberToken, UserProvider};
use laravel::container::Container;
use laravel::db::{self, col, values};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// The built-in profiles of a membership (PHP `Profile`). Modules add more
/// keys (`READ_ONLY`); the profile of a membership is its key as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Admin,
    User,
}

impl Profile {
    pub const ALL: [Profile; 2] = [Profile::Admin, Profile::User];

    pub fn key(self) -> &'static str {
        match self {
            Profile::Admin => "ADMIN",
            Profile::User => "USER",
        }
    }

    /// The English label, the key of its translation.
    pub fn label(self) -> &'static str {
        match self {
            Profile::Admin => "Admin",
            Profile::User => "User",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.key() == key)
    }
}

/// A person who signs in to noerd (`noerd_users`). The e-mail address is
/// optional because an installation may allow username logins instead.
///
/// The methods here know no session: what an impersonation pins (the
/// memberships of the person acted as) is applied by [`crate::Ctx`].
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
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl NoerdUser {
    /// The account that signs in as $login (PHP `NoerdUser::findForLogin`):
    /// by username while username logins are on, else by e-mail address,
    /// both compared trimmed and in lower case.
    pub async fn find_for_login(login: &str) -> laravel::Result<Option<Self>> {
        let login = login.trim().to_lowercase();
        if login.is_empty() {
            return Ok(None);
        }

        if crate::config::username_login() {
            return Self::first_where(Self::username.eq(login)).await;
        }

        Self::find_by_email(&login).await
    }

    pub async fn find_by_email(email: &str) -> laravel::Result<Option<Self>> {
        let email = email.trim().to_lowercase();
        if email.is_empty() {
            return Ok(None);
        }

        // MySQL compares with the case-insensitive collation of the column (PHP `LOWER(email) = ?`).
        Self::first_where(Self::email.eq(email)).await
    }

    /// The two letters of the avatar: the first letters of the first two
    /// names, or the first two letters of a single name.
    pub fn initials(&self) -> String {
        if self.name.is_empty() {
            return self.login_name().chars().take(2).collect::<String>().to_uppercase();
        }

        let names: Vec<&str> = self.name.split(' ').collect();
        let mut initials: String = names[0].chars().take(1).collect();
        match names.get(1) {
            Some(second) => initials.extend(second.chars().take(1)),
            None => initials.extend(names[0].chars().skip(1).take(1)),
        }

        initials.to_uppercase()
    }

    /// The username, else the e-mail address (PHP `loginName`).
    pub fn login_name(&self) -> String {
        self.username.clone().or_else(|| self.email.clone()).unwrap_or_default()
    }

    /// The tenants the user may work in, by id: every tenant for a super admin.
    pub async fn accessible_tenant_ids(&self) -> laravel::Result<Vec<i64>> {
        if self.super_admin {
            return db::table("noerd_tenants").order_by("id").pluck("id").await;
        }

        self.tenant_ids().await
    }

    pub async fn can_access_tenant(&self, tenant_id: i64) -> laravel::Result<bool> {
        if self.super_admin {
            return db::table("noerd_tenants").filter(col("id").eq(tenant_id)).exists().await;
        }

        self.is_member_of(tenant_id).await
    }

    /// The tenants the user is a member of, by id.
    pub async fn tenant_ids(&self) -> laravel::Result<Vec<i64>> {
        db::table("noerd_users_tenants").filter(col("user_id").eq(self.id)).order_by("tenant_id").pluck("tenant_id").await
    }

    pub async fn is_member_of(&self, tenant_id: i64) -> laravel::Result<bool> {
        db::table("noerd_users_tenants").filter(col("user_id").eq(self.id) & col("tenant_id").eq(tenant_id)).exists().await
    }

    /// The tenants the user administers, by id: every tenant for a super admin.
    pub async fn administered_tenant_ids(&self) -> laravel::Result<Vec<i64>> {
        if self.super_admin {
            return db::table("noerd_tenants").order_by("id").pluck("id").await;
        }

        db::table("noerd_users_tenants")
            .filter(col("user_id").eq(self.id) & col("profile_key").eq(Profile::Admin.key()))
            .order_by("tenant_id")
            .pluck("tenant_id")
            .await
    }

    /// The profile key the user holds in a tenant (`ADMIN`, `USER`, a module's key).
    pub async fn profile_in(&self, tenant_id: i64) -> laravel::Result<Option<String>> {
        Ok(db::table("noerd_users_tenants")
            .filter(col("user_id").eq(self.id) & col("tenant_id").eq(tenant_id))
            .value::<Option<String>>("profile_key")
            .await?
            .flatten())
    }

    pub async fn is_admin_of(&self, tenant_id: i64) -> laravel::Result<bool> {
        Ok(self.super_admin || self.profile_in(tenant_id).await?.as_deref() == Some(Profile::Admin.key()))
    }

    /// The settings row, created with the defaults on first use (PHP `setting`).
    pub async fn settings(&self) -> laravel::Result<NoerdUserSetting> {
        if let Some(settings) = self.stored_settings().await? {
            return Ok(settings);
        }

        create!(NoerdUserSetting { user_id: self.id, locale: "en" }).await
    }

    /// The settings row without creating it (PHP `userSetting()->first()`).
    pub async fn stored_settings(&self) -> laravel::Result<Option<NoerdUserSetting>> {
        NoerdUserSetting::first_where(NoerdUserSetting::user_id.eq(self.id)).await
    }

    /// Remember the tenant the user works in for the next sign-in.
    pub async fn select_tenant(&self, tenant_id: Option<i64>) -> laravel::Result<()> {
        self.settings().await?;

        db::table("noerd_user_settings")
            .filter(col("user_id").eq(self.id))
            .update(values! { selected_tenant_id: tenant_id, updated_at: laravel::now() })
            .await?;

        Ok(())
    }

    /// The interface language (`en` without settings).
    pub async fn locale(&self) -> laravel::Result<String> {
        Ok(self.stored_settings().await?.map(|settings| settings.locale).filter(|locale| !locale.is_empty()).unwrap_or_else(|| "en".to_owned()))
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

/// Per-user settings: the selected tenant and the interface language (`noerd_user_settings`).
#[model]
pub struct NoerdUserSetting {
    pub id: i64,
    pub user_id: i64,
    pub selected_tenant_id: Option<i64>,
    #[default]
    pub locale: String,
    pub format_locale: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// The session guard's provider of [`NoerdUser`]: it finds a person signing
/// in as noerd-php does — by username or e-mail address, trimmed and in lower
/// case. Register it in the host's `with_auth`:
/// `auth.session::<noerd::NoerdUsers>()`.
#[derive(Debug, Default)]
pub struct NoerdUsers;

impl UserProvider for NoerdUsers {
    type User = NoerdUser;

    async fn find(&self, id: &i64) -> laravel::Result<Option<NoerdUser>> {
        NoerdUser::find(*id).await
    }

    async fn find_for_login(&self, login: &str) -> laravel::Result<Option<NoerdUser>> {
        NoerdUser::find_for_login(login).await
    }

    async fn update_password(&self, user: &NoerdUser, password: &PasswordHash) -> laravel::Result<()> {
        db::table("noerd_users")
            .filter(col("id").eq(user.id))
            .update(values! { password: password.as_str(), updated_at: laravel::now() })
            .await?;
        Ok(())
    }

    async fn update_remember_token(&self, user: &NoerdUser, token: &str) -> laravel::Result<()> {
        db::table("noerd_users").filter(col("id").eq(user.id)).update(values! { remember_token: token }).await?;
        Ok(())
    }

    fn __resolve(_: Container) -> impl Future<Output = laravel::Result<Arc<Self>>> + Send {
        std::future::ready(Ok(Arc::new(Self)))
    }
}

impl NoerdUser {
    /// The id the session holds (the guard's key).
    pub fn auth_key(&self) -> i64 {
        self.auth_id()
    }
}
