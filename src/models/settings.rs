use laravel::model::{create, model};
use laravel::time::Timestamp;

/// The settings of a tenant: currency, locale and the detail theme.
#[model]
pub struct NoerdSettings {
    pub id: i64,
    pub tenant_id: i64,
    #[default]
    pub currency: String,
    pub locale: Option<String>,
    pub default_language: Option<String>,
    pub detail_theme: Option<String>,
    #[default]
    pub detail_theme_enforced: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl NoerdSettings {
    pub async fn for_tenant(tenant_id: i64) -> laravel::Result<Self> {
        if let Some(settings) = Self::first_where(Self::tenant_id.eq(tenant_id)).await? {
            return Ok(settings);
        }

        create!(NoerdSettings { tenant_id }).await
    }
}
