//! Setup → Languages: the languages a tenant translates its records into
//! (PHP `SetupLanguagesList`, `SetupLanguageDetail`, `SetupLanguageResource`).

use std::sync::Arc;

use laravel::db::{self, col, values};
use serde_json::{Map, Value, json};

use crate::detail::{self, DetailHooks, DetailOptions};
use crate::list::{self, ListOptions, NoListHooks};
use crate::presenter::Hooks;
use crate::resource::SharedResource;
use crate::screens::{BoxFuture, Cx, scalar_string};
use crate::table::{Errors, TableHooks, TableResource};

fn is_language_tag(code: &str) -> bool {
    let mut parts = code.split('-');
    let language = parts.next().unwrap_or_default();
    let region = parts.next();
    parts.next().is_none()
        && (2..=3).contains(&language.len())
        && language.chars().all(|c| c.is_ascii_lowercase())
        && region.is_none_or(|region| region.len() == 2 && region.chars().all(|c| c.is_ascii_uppercase()))
}

struct LanguageRules;

impl TableHooks for LanguageRules {
    fn blank(&self, _cx: &Cx, data: &mut Map<String, Value>) {
        data.insert("is_active".to_owned(), json!(true));
    }

    fn validate<'a>(&'a self, cx: &'a Cx, id: Option<i64>, data: &'a Map<String, Value>, errors: &'a mut Errors) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let Some(code) = data.get("code").map(scalar_string).map(|code| code.trim().to_owned()) else { return Ok(()) };
            if code.is_empty() {
                return Ok(());
            }
            if !is_language_tag(&code) {
                errors.add("code", crate::i18n::translate(cx, "The code must be a language code such as \"de\" or \"en-GB\"."));
                return Ok(());
            }
            let mut taken = db::table("setup_languages").filter(col("code").eq(code.as_str()));
            if let Some(tenant_id) = cx.tenant_id {
                taken = taken.filter(col("tenant_id").eq(tenant_id));
            }
            if let Some(id) = id {
                taken = taken.filter(col("id").ne(id));
            }
            if taken.exists().await? {
                errors.add("code", crate::i18n::translate(cx, "A language with this code already exists."));
            }
            Ok(())
        })
    }

    fn saved<'a>(&'a self, cx: &'a mut Cx, id: i64, _created: bool, data: &'a Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            // A tenant keeps exactly one default language.
            if data.get("is_default").is_some_and(crate::list::truthy)
                && let Some(tenant_id) = cx.tenant_id
            {
                db::table("setup_languages").filter(col("tenant_id").eq(tenant_id) & col("id").ne(id)).update(values! { is_default: false }).await?;
            }
            Ok(())
        })
    }

    fn deletion_blocker<'a>(&'a self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(async move {
            let row = crate::table::first(&db::table("setup_languages").filter(col("id").eq(id))).await?;
            if row.as_ref().is_some_and(|row| row.get("is_default").is_some_and(crate::list::truthy)) {
                return Ok(Some("The default language cannot be deleted.".to_owned()));
            }
            let mut count = db::table("setup_languages");
            if let Some(tenant_id) = tenant_id {
                count = count.filter(col("tenant_id").eq(tenant_id));
            }
            if count.count().await? <= 1 {
                return Ok(Some("The last language cannot be deleted.".to_owned()));
            }
            Ok(None)
        })
    }
}

struct LanguageDetail;

impl Hooks for LanguageDetail {}

impl DetailHooks for LanguageDetail {
    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            if detail::model_id_of(cx.get("modelId")).is_none() {
                let mut query = db::table("setup_languages");
                if let Some(tenant_id) = cx.tenant_id {
                    query = query.filter(col("tenant_id").eq(tenant_id));
                }
                let max: Option<i64> = query.max("sort_order").await?;
                let mut data = cx.object_of("detailData");
                data["sort_order"] = json!(max.unwrap_or(0) + 1);
                cx.set("detailData", data);
            }
            Ok(())
        })
    }

    fn present<'a>(&'a self, cx: &'a mut Cx, props: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let id = detail::model_id_of(cx.get("modelId"));
            let is_default = cx.get("detailData").get("is_default").is_some_and(crate::list::truthy);
            let deletable = match (id, is_default) {
                (Some(_), false) => {
                    let mut query = db::table("setup_languages");
                    if let Some(tenant_id) = cx.tenant_id {
                        query = query.filter(col("tenant_id").eq(tenant_id));
                    }
                    query.count().await? > 1
                }
                _ => false,
            };
            if let Some(Value::Object(page)) = props.get_mut("page") {
                page.insert("modalTitle".to_owned(), json!(crate::i18n::translate(cx, "Language")));
                page.insert("showDelete".to_owned(), json!(deletable));
            }
            Ok(())
        })
    }
}

pub fn register() {
    let resource: SharedResource = Arc::new(TableResource::new("setup_language", "setup_languages").with(LanguageRules));
    list::register_with(
        "noerd::setup-languages-list",
        resource.clone(),
        ListOptions { detail_route: Some("noerd.setup-language.detail"), detail_component: Some("noerd::setup-language-detail"), expose_detail: true, ..Default::default() },
        NoListHooks,
    );
    detail::register_shared("noerd::setup-language-detail", Some(resource), DetailOptions { list: Some("noerd::setup-languages-list"), url_alias: Some("setupLanguageId"), ..Default::default() }, LanguageDetail);
}
