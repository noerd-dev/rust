use laravel::model::model;
use laravel::time::Timestamp;

/// A language a tenant translates its records into.
#[model]
pub struct SetupLanguage {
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

/// A setup collection of a tenant (countries, units, …), defined in YAML.
#[model]
pub struct SetupCollection {
    pub id: i64,
    pub tenant_id: i64,
    pub collection_key: String,
    pub name: Option<String>,
    #[default]
    pub sort: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// One entry of a setup collection: its fields as JSON.
#[model]
pub struct SetupCollectionEntry {
    pub id: i64,
    pub tenant_id: i64,
    pub setup_collection_id: i64,
    pub data: Option<serde_json::Value>,
    #[default]
    pub sort: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
