//! Setup → Collections: tenant-maintained value lists (countries, units, …)
//! whose fields a YAML in `setup/collections/{key}.yml` defines (PHP
//! `SetupCollectionsList`, `SetupCollectionDetail`, `SetupCollectionHelper`).

use std::sync::Arc;

use laravel::db::{self, col, values};
use serde_json::{Map, Value, json};

use crate::detail::{self, DetailHooks, DetailOptions};
use crate::list::{self, ListFilter, ListHooks, ListOptions};
use crate::models::{SetupCollection, SetupLanguage};
use crate::presenter::Hooks;
use crate::resource::{ListPage, ListQuery, Resource, Saved};
use crate::screens::{BoxFuture, Cx, as_int, object, scalar_string};

/// The definition of the collection $key (`countries`), if one exists.
pub fn layout(key: &str) -> Option<Value> {
    let key = key.to_lowercase();
    crate::app_config::load("setup", &format!("collections/{key}.yml")).or_else(|| {
        all().into_iter().find(|definition| definition.get("key").and_then(Value::as_str).is_some_and(|candidate| candidate.eq_ignore_ascii_case(&key))).map(|definition| definition["layout"].clone())
    })
}

/// Every collection definition: `{key, title, titleList, buttonList, layout}`.
pub fn all() -> Vec<Value> {
    let mut found: Vec<Value> = Vec::new();
    for root in crate::app_config::roots() {
        let Ok(apps) = std::fs::read_dir(&root) else { continue };
        for app in apps.flatten() {
            let Ok(files) = std::fs::read_dir(app.path().join("collections")) else { continue };
            let mut files: Vec<_> = files.flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|ext| ext == "yml")).collect();
            files.sort();
            for file in files {
                let Some(key) = file.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned) else { continue };
                if found.iter().any(|definition| definition["key"] == json!(key)) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&file) else { continue };
                let Ok(layout) = serde_yaml::from_str::<Value>(&text) else { continue };
                found.push(json!({
                    "key": key,
                    "title": layout.get("title").cloned().unwrap_or(json!(key)),
                    "titleList": layout.get("titleList").cloned().unwrap_or(json!(key)),
                    "buttonList": layout.get("buttonList").cloned().unwrap_or(Value::Null),
                    "layout": layout,
                }));
            }
        }
    }
    found
}

/// The collection row of the tenant for $key, created on first use.
async fn collection(tenant_id: i64, key: &str, layout: Option<&Value>) -> laravel::Result<SetupCollection> {
    let upper = key.to_uppercase();
    if let Some(found) = SetupCollection::first_where(SetupCollection::tenant_id.eq(tenant_id) & SetupCollection::collection_key.eq(upper.as_str())).await? {
        return Ok(found);
    }
    let name = layout.and_then(|layout| layout.get("titleList")).map(scalar_string).unwrap_or_else(|| capitalize(key));
    let now = laravel::now();
    db::table("setup_collections")
        .insert_or_ignore(values! { tenant_id: tenant_id, collection_key: upper.as_str(), name: name, sort: 0, created_at: &now, updated_at: &now })
        .await?;
    SetupCollection::first_where(SetupCollection::tenant_id.eq(tenant_id) & SetupCollection::collection_key.eq(upper.as_str()))
        .await?
        .ok_or_else(|| crate::error(500, "The collection could not be created."))
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn field_key(field: &Value) -> String {
    field.get("name").and_then(Value::as_str).unwrap_or_default().trim_start_matches("detailData.").to_owned()
}

/// The active language codes of the tenant.
async fn active_codes(tenant_id: Option<i64>) -> laravel::Result<Vec<(String, String)>> {
    let Some(tenant_id) = tenant_id else { return Ok(Vec::new()) };
    let languages = SetupLanguage::query()
        .filter(SetupLanguage::tenant_id.eq(tenant_id) & SetupLanguage::is_active.eq(true))
        .order_by(SetupLanguage::is_default.desc())
        .order_by(SetupLanguage::sort_order.asc())
        .get()
        .await?;
    Ok(languages.into_iter().map(|language| (language.code, language.name)).collect())
}

/// The entries of one collection.
struct EntryResource;

impl Resource for EntryResource {
    fn columns(&self) -> Vec<&'static str> {
        vec!["id", "sort", "updated_at"]
    }

    async fn list(&self, query: ListQuery) -> laravel::Result<ListPage> {
        let (Some(tenant_id), Some(key)) = (query.tenant_id, query.relations.get("collectionKey").map(scalar_string).filter(|key| !key.is_empty())) else {
            return Ok(ListPage { rows: Vec::new(), total: 0 });
        };
        let layout = layout(&key);
        let collection = collection(tenant_id, &key, layout.as_ref()).await?;
        let fields: Vec<Value> = layout.as_ref().and_then(|layout| layout.get("fields")).and_then(Value::as_array).cloned().unwrap_or_default();
        let language = query.filters.get("language").map(scalar_string).filter(|code| !code.is_empty()).unwrap_or_else(|| "en".to_owned());

        let mut base = db::table("setup_collection_entries").filter(col("setup_collection_id").eq(collection.id));
        let term = query.search.trim().to_lowercase();
        let total_rows = crate::table::rows(&base.clone().order_by(col("id").desc())).await?;
        let _ = &mut base;

        let mut rows: Vec<Map<String, Value>> = total_rows
            .into_iter()
            .map(|entry| {
                let data = match entry.get("data") {
                    Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
                    Some(other) => other.clone(),
                    None => Value::Null,
                };
                let mut row = object(json!({ "id": entry.get("id"), "sort": entry.get("sort").cloned().unwrap_or(json!(0)), "updated_at": entry.get("updated_at") }));
                for field in &fields {
                    let key = field_key(field);
                    let mut value = data.get(&key).cloned().unwrap_or(json!(""));
                    if let Value::Object(translations) = &value {
                        value = translations.get(&language).or_else(|| translations.values().next()).cloned().unwrap_or(json!(""));
                    }
                    if field.get("type").and_then(Value::as_str) == Some("image") && !value.is_null() && value != json!("") {
                        value = json!("✓ Image present");
                    }
                    let empty = value.is_null() || value == json!("") || value == json!(false);
                    row.insert(key, if empty { json!("-") } else { value });
                }
                row
            })
            .filter(|row| term.is_empty() || row.values().any(|value| scalar_string(value).to_lowercase().contains(&term)))
            .collect();

        for (field, filter) in &query.column_filters {
            let filter = scalar_string(filter).trim().to_lowercase();
            if filter.is_empty() {
                continue;
            }
            rows.retain(|row| row.get(field).map(scalar_string).unwrap_or_default().to_lowercase().contains(filter.trim_start_matches('=')));
        }

        let sort = query.sort_field.clone();
        rows.sort_by(|a, b| {
            let (x, y) = (a.get(&sort).cloned().unwrap_or(Value::Null), b.get(&sort).cloned().unwrap_or(Value::Null));
            let ordering = match (x.as_f64(), y.as_f64()) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                _ => scalar_string(&x).to_lowercase().cmp(&scalar_string(&y).to_lowercase()),
            };
            if query.sort_asc { ordering } else { ordering.reverse() }
        });

        let total = rows.len() as u64;
        let start = ((query.page - 1) * query.per_page) as usize;
        let rows = rows.into_iter().skip(start).take(query.per_page as usize).collect();
        Ok(ListPage { rows, total })
    }

    async fn find(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<Map<String, Value>>> {
        let mut query = db::table("setup_collection_entries").filter(col("id").eq(id));
        if let Some(tenant_id) = tenant_id {
            query = query.filter(col("tenant_id").eq(tenant_id));
        }
        let Some(entry) = crate::table::first(&query).await? else { return Ok(None) };
        let mut data = match entry.get("data") {
            Some(Value::Object(data)) => data.clone(),
            Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_default(),
            _ => Map::new(),
        };
        data.insert("sort".to_owned(), entry.get("sort").cloned().unwrap_or(json!(0)));
        Ok(Some(data))
    }

    fn blank(&self, cx: &Cx) -> Map<String, Value> {
        let _ = cx;
        object(json!({ "sort": 0 }))
    }

    async fn save(&self, cx: &mut Cx, id: Option<i64>, data: Map<String, Value>) -> laravel::Result<Saved> {
        let Some(tenant_id) = cx.tenant_id else { laravel::abort!(403) };
        let key = cx.string("collectionKey");
        if key.is_empty() {
            return Ok(Saved::Invalid(Map::new()));
        }
        let sort = data.get("sort").and_then(as_int).unwrap_or(0);
        let mut payload = data.clone();
        payload.remove("sort");
        payload.remove("id");
        let now = laravel::now();

        let id = match id {
            Some(id) => {
                db::table("setup_collection_entries")
                    .filter(col("id").eq(id) & col("tenant_id").eq(tenant_id))
                    .update(values! { data: Value::Object(payload), sort: sort, updated_at: &now })
                    .await?;
                id
            }
            None => {
                let layout = layout(&key);
                let collection = collection(tenant_id, &key, layout.as_ref()).await?;
                db::table("setup_collection_entries")
                    .insert_get_id(
                        values! { tenant_id: tenant_id, setup_collection_id: collection.id, data: Value::Object(payload), sort: sort, created_at: &now, updated_at: &now },
                        "id",
                    )
                    .await?
            }
        };
        Ok(Saved::Stored(id))
    }

    async fn delete(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<String>> {
        let mut query = db::table("setup_collection_entries").filter(col("id").eq(id));
        if let Some(tenant_id) = tenant_id {
            query = query.filter(col("tenant_id").eq(tenant_id));
        }
        query.delete().await?;
        Ok(None)
    }
}

struct CollectionsList;

impl ListHooks for CollectionsList {
    fn state(&self, cx: &Cx) -> Map<String, Value> {
        let key = cx.param_string("collectionKey").or_else(|| cx.param_string("key")).or_else(|| cx.query.get("key").map(scalar_string));
        object(json!({ "detailRoute": "noerd.setup-collection.detail", "collectionKey": key, "collectionLayout": key.as_deref().and_then(layout) }))
    }

    fn writable(&self) -> Vec<&'static str> {
        vec!["collectionKey"]
    }

    fn url_bindings(&self) -> Map<String, Value> {
        object(json!({ "collectionKey": { "as": "key", "keep": false, "except": null } }))
    }

    fn config(&self, cx: &Cx, _name: &str) -> Value {
        let key = cx.get("collectionKey").as_str().map(str::to_owned);
        let Some(key) = key.filter(|key| !key.is_empty()) else {
            return json!({
                "title": crate::i18n::translate(cx, "Collections"),
                "actions": [{ "label": crate::i18n::translate(cx, "New Entry"), "action": "listAction" }],
                "disableSearch": false,
                "columns": [],
            });
        };
        let layout = cx.get("collectionLayout").clone();
        let mut columns: Vec<Value> = layout
            .get("fields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|field| {
                let kind = field.get("type").and_then(Value::as_str).unwrap_or("text");
                json!({
                    "field": field_key(field),
                    "label": field.get("label").cloned().unwrap_or_else(|| json!(capitalize(&field_key(field)))),
                    "width": match kind { "image" => 0.8, "translatableText" => 1.2, "translatableTextarea" => 1.5, _ => 1.0 },
                    "translatable": kind.starts_with("translatable"),
                })
            })
            .collect();
        columns.push(json!({ "field": "sort", "label": crate::i18n::translate(cx, "Sort Order"), "width": 0.5 }));
        columns.push(json!({ "field": "updated_at", "label": crate::i18n::translate(cx, "Last Modified"), "type": "datetime" }));
        json!({
            "title": layout.get("titleList").cloned().unwrap_or_else(|| json!(capitalize(&key))),
            "actions": [{ "label": layout.get("buttonList").cloned().unwrap_or_else(|| json!(crate::i18n::translate(cx, "New Entry"))), "action": "listAction" }],
            "disableSearch": false,
            "columns": columns,
        })
    }

    fn filters<'a>(&'a self, cx: &'a Cx) -> BoxFuture<'a, laravel::Result<Vec<ListFilter>>> {
        Box::pin(async move {
            let languages = active_codes(cx.tenant_id).await?;
            if languages.len() < 2 {
                return Ok(Vec::new());
            }
            Ok(vec![ListFilter {
                label: crate::i18n::translate(cx, "Language"),
                column: "language".to_owned(),
                kind: "picklist".to_owned(),
                options: languages,
                default: Some(super::selected_language(cx).await),
            }])
        })
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            match method {
                "listAction" | "openListRow" => {
                    let id = params.first().cloned().unwrap_or(Value::Null);
                    let key = cx.get("collectionKey").clone();
                    crate::modal::dispatch(cx, Some("noerd.setup-collection.detail"), Some("noerd::setup-collection-detail"), json!({ "modelId": id, "collectionKey": key, "relations": [] }));
                    Ok(true)
                }
                "storeActiveListFilters" => {
                    let language = cx.get("listFilters").get("language").map(scalar_string).unwrap_or_default();
                    if active_codes(cx.tenant_id).await?.iter().any(|(code, _)| *code == language) {
                        cx.session.put(super::SELECTED_LANGUAGE, &language);
                    }
                    Ok(false)
                }
                _ => Ok(false),
            }
        })
    }
}

struct CollectionDetail;

impl Hooks for CollectionDetail {}

impl CollectionDetail {
    fn key(cx: &Cx) -> Option<String> {
        cx.param_string("collectionKey").filter(|key| !key.is_empty())
    }
}

impl DetailHooks for CollectionDetail {
    fn layout(&self, cx: &Cx) -> Option<Value> {
        Some(Self::key(cx).and_then(|key| layout(&key)).unwrap_or_else(|| json!({ "fields": [] })))
    }

    fn state(&self, cx: &Cx) -> Map<String, Value> {
        let key = Self::key(cx);
        object(json!({
            "collectionLayout": key.as_deref().and_then(layout),
            "collectionKey": key,
            "imageUploads": [],
            "mediaSelectToken": null,
            "entryExists": false,
        }))
    }

    fn writable(&self) -> Vec<&'static str> {
        vec!["imageUploads", "entryExists"]
    }

    fn listeners(&self, _cx: &Cx) -> Vec<String> {
        vec!["mediaSelected".to_owned(), "setupLanguageChanged".to_owned()]
    }

    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let id = detail::model_id_of(cx.get("modelId"));
            cx.set("entryExists", id.is_some());
            if cx.get("collectionKey").is_null()
                && let Some(id) = id
            {
                let collection_id: Option<i64> = db::table("setup_collection_entries").filter(col("id").eq(id)).value("setup_collection_id").await?;
                if let Some(collection) = match collection_id {
                    Some(collection_id) => SetupCollection::find(collection_id).await?,
                    None => None,
                } {
                    let key = collection.collection_key.to_lowercase();
                    let layout = layout(&key);
                    cx.set("collectionKey", &key);
                    cx.set("collectionLayout", layout.clone());
                    let mut page = layout.unwrap_or_else(|| json!({ "fields": [] }));
                    if let Some(Value::Array(fields)) = page.get_mut("fields") {
                        for field in fields.iter_mut() {
                            if let Some(name) = field.get("name").and_then(Value::as_str).filter(|name| !name.starts_with("detailData.")).map(str::to_owned) {
                                field["name"] = json!(format!("detailData.{name}"));
                            }
                        }
                    }
                    cx.set("pageLayout", page);
                }
            }
            Ok(())
        })
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            match method {
                "deleteImage" => {
                    let field = params.first().map(scalar_string).unwrap_or_default();
                    let mut data = cx.get("detailData").clone();
                    if data.is_object() && !field.is_empty() {
                        data[field] = Value::Null;
                        cx.set("detailData", data);
                    }
                    Ok(true)
                }
                "setupLanguageChanged" | "mediaSelected" => Ok(true),
                _ => Ok(false),
            }
        })
    }
}

/// `noerd::setup-language-switcher`: the language the setup screens edit.
struct LanguageSwitcher;

impl crate::screens::Screen for LanguageSwitcher {
    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let languages: Vec<Value> = active_codes(cx.tenant_id).await?.into_iter().map(|(code, name)| json!({ "code": code, "name": name })).collect();
        cx.state = object(json!({ "languages": languages }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, params: Vec<Value>) -> laravel::Result<()> {
        if method == "setLanguage" {
            let code = params.first().map(scalar_string).unwrap_or_default();
            if active_codes(cx.tenant_id).await?.iter().any(|(candidate, _)| *candidate == code) {
                cx.session.put(super::SELECTED_LANGUAGE, &code);
                cx.dispatch("setupLanguageChanged", json!([]));
            }
        }
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        Ok(json!({ "selectedCode": super::selected_language(cx).await }))
    }
}

pub fn register() {
    let resource: crate::resource::SharedResource = Arc::new(EntryResource);
    list::register_with(
        "noerd::setup-collections-list",
        resource.clone(),
        ListOptions { detail_route: Some("noerd.setup-collection.detail"), detail_component: Some("noerd::setup-collection-detail"), relations: vec!["collectionKey"], ..Default::default() },
        CollectionsList,
    );
    detail::register_shared(
        "noerd::setup-collection-detail",
        Some(resource),
        DetailOptions { list: Some("noerd::setup-collections-list"), url_alias: Some("setupCollectionEntryId"), ..Default::default() },
        CollectionDetail,
    );
    crate::screens::register("noerd::setup-language-switcher", LanguageSwitcher);
}
