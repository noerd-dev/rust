//! What a new tenant starts with (PHP's tenant-created hook): the languages
//! English and German, and the collection of countries.

use laravel::db::{self, col};
use serde_json::json;

const COUNTRIES: [(&str, &str, &str); 13] = [
    ("DE", "Deutschland", "Germany"),
    ("AT", "Österreich", "Austria"),
    ("CH", "Schweiz", "Switzerland"),
    ("NL", "Niederlande", "Netherlands"),
    ("BE", "Belgien", "Belgium"),
    ("LU", "Luxemburg", "Luxembourg"),
    ("FR", "Frankreich", "France"),
    ("IT", "Italien", "Italy"),
    ("ES", "Spanien", "Spain"),
    ("PL", "Polen", "Poland"),
    ("CZ", "Tschechien", "Czech Republic"),
    ("GB", "Vereinigtes Königreich", "United Kingdom"),
    ("US", "Vereinigte Staaten", "United States"),
];

pub async fn tenant(tenant_id: i64) -> laravel::Result<()> {
    for (code, name, is_default, sort) in [("en", "English", true, 0), ("de", "Deutsch", false, 1)] {
        let exists = db::table("setup_languages").filter(col("tenant_id").eq(tenant_id) & col("code").eq(code)).exists().await?;
        if !exists {
            db::table("setup_languages")
                .insert(
                    db::Values::new()
                        .set("tenant_id", tenant_id)
                        .set("code", code)
                        .set("name", name)
                        .set("is_active", true)
                        .set("is_default", is_default)
                        .set("sort_order", sort)
                        .set("created_at", laravel::now())
                        .set("updated_at", laravel::now()),
                )
                .await?;
        }
    }

    let collection = db::table("setup_collections").filter(col("tenant_id").eq(tenant_id) & col("collection_key").eq("COUNTRIES")).value::<i64>("id").await?;
    let collection = match collection {
        Some(id) => id,
        None => {
            db::table("setup_collections")
                .insert_get_id(
                    db::Values::new()
                        .set("tenant_id", tenant_id)
                        .set("collection_key", "COUNTRIES")
                        .set("name", "Countries")
                        .set("sort", 0)
                        .set("created_at", laravel::now())
                        .set("updated_at", laravel::now()),
                    "id",
                )
                .await?
        }
    };

    if db::table("setup_collection_entries").filter(col("setup_collection_id").eq(collection)).exists().await? {
        return Ok(());
    }

    for (sort, (code, de, en)) in COUNTRIES.iter().enumerate() {
        db::table("setup_collection_entries")
            .insert(
                db::Values::new()
                    .set("tenant_id", tenant_id)
                    .set("setup_collection_id", collection)
                    .set("data", json!({ "name": { "de": de, "en": en }, "code": code }).to_string())
                    .set("sort", sort as i64)
                    .set("created_at", laravel::now())
                    .set("updated_at", laravel::now()),
            )
            .await?;
    }

    Ok(())
}
