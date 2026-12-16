use laravel::model::model;
use laravel::time::Timestamp;

/// A language a tenant translates its records into (`noerd_languages`).
#[model]
pub struct NoerdLanguage {
    pub id: i64,
    pub tenant_id: i64,
    pub code: String,
    pub name: String,
    #[default]
    pub is_active: bool,
    #[default]
    pub is_default: bool,
    #[default]
    pub sort_order: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
