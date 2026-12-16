use laravel::model::model;
use laravel::time::Timestamp;

/// A setup collection of a tenant (countries, units, …), defined in YAML (`noerd_collections`).
#[model]
pub struct NoerdCollection {
    pub id: i64,
    pub tenant_id: i64,
    pub collection_key: String,
    pub name: Option<String>,
    #[default]
    pub sort: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// One entry of a setup collection: its fields as JSON (`noerd_collection_entries`).
#[model]
pub struct NoerdCollectionEntry {
    pub id: i64,
    pub tenant_id: i64,
    pub setup_collection_id: i64,
    pub data: Option<serde_json::Value>,
    #[default]
    pub sort: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
