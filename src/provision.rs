//! What a new tenant starts with (PHP's tenant-created hook): the languages
//! English and German, and the collection of countries.

use laravel::db::{self, col};
use serde_json::{Value, json};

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

/// What every tenant starts with (PHP `NoerdLanguage::ensureDefaultLanguagesForTenant`
/// and `DefaultCountriesService::ensureForTenant`).
pub async fn ensure_defaults(tenant_id: i64) -> laravel::Result<()> {
    ensure_languages(tenant_id).await?;
    ensure_countries(tenant_id).await
}

/// English (the default) and German, while the tenant has no language.
pub async fn ensure_languages(tenant_id: i64) -> laravel::Result<()> {
    if db::table("noerd_languages").filter(col("tenant_id").eq(tenant_id)).exists().await? {
        return Ok(());
    }

    for (code, name, is_default, sort) in [("en", "English", true, 0), ("de", "Deutsch", false, 1)] {
        db::table("noerd_languages")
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

    Ok(())
}

/// The collection `COUNTRIES` with every country it lacks (matched by code or name).
pub async fn ensure_countries(tenant_id: i64) -> laravel::Result<()> {
    let collection = db::table("noerd_collections").filter(col("tenant_id").eq(tenant_id) & col("collection_key").eq("COUNTRIES")).value::<i64>("id").await?;
    let collection = match collection {
        Some(id) => id,
        None => {
            db::table("noerd_collections")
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

    let existing: Vec<Value> = crate::table::rows(&db::table("noerd_collection_entries").select(["data"]).filter(col("setup_collection_id").eq(collection)))
        .await?
        .into_iter()
        .filter_map(|row| match row.get("data") {
            Some(Value::String(text)) => serde_json::from_str(text).ok(),
            Some(value) => Some(value.clone()),
            None => None,
        })
        .collect();

    for (sort, (code, de, en)) in COUNTRIES.iter().enumerate() {
        let known = existing.iter().any(|data| {
            data.get("code").and_then(Value::as_str) == Some(code)
                || data.get("name").and_then(Value::as_object).is_some_and(|names| names.values().any(|name| name.as_str() == Some(en) || name.as_str() == Some(de)))
        });
        if known {
            continue;
        }

        db::table("noerd_collection_entries")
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
