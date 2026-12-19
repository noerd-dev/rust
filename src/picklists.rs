//! The named option lists a module offers for the current tenant and language (PHP `PicklistRegistryService`), the
//! options of a field, filter or column from any source (PHP `OptionSource`, `SetupCollectionService::selectOptions`)
//! and the badges a list column takes from the selects of its form (PHP `PicklistBadges`).

use std::future::Future;
use std::sync::{Arc, LazyLock, RwLock};

use indexmap::IndexMap;
use laravel::db::{self, col};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::resources::layout;
use crate::shell::BoxFuture;

pub const TENANT_USERS: &str = "tenantUsers";
pub const USER_TENANTS: &str = "noerdUserTenants";
pub const ACTIVE_LANGUAGES: &str = "noerdActiveLanguages";
pub const CURRENCIES: &str = "currencies";
pub const FORMAT_LOCALES: &str = "formatLocales";
pub const USER_LANGUAGES: &str = "userLanguages";
pub const ADMIN_LANGUAGES: &str = crate::admin_languages::PICKLIST;

/// The option of `noerdUserTenants` for an account without a tenant.
pub const WITHOUT_TENANT: &str = "none";

/// What a provider is asked with: the person, the search term of a picker and the parent a list is tied to.
#[derive(Clone)]
pub struct PicklistCall {
    pub ctx: Ctx,
    pub search: Option<String>,
    pub scope: Map<String, Value>,
}

impl PicklistCall {
    pub fn new(ctx: &Ctx) -> Self {
        Self {
            ctx: ctx.clone(),
            search: None,
            scope: Map::new(),
        }
    }
}

/// A provider answers rows `{value, label, ...}`, as [`normalize`] makes them.
pub type Provider = Arc<dyn Fn(PicklistCall) -> BoxFuture<'static, laravel::Result<Vec<Value>>> + Send + Sync>;

static PROVIDERS: LazyLock<RwLock<IndexMap<String, Provider>>> = LazyLock::new(|| RwLock::new(builtins()));

/// Register the picklist $name; a later registration of the name replaces it.
pub fn register<F, Fut>(name: &str, provider: F)
where
    F: Fn(PicklistCall) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Vec<Value>>> + Send + 'static,
{
    PROVIDERS
        .write()
        .expect("picklists")
        .insert(name.to_owned(), boxed(provider));
}

fn boxed<F, Fut>(provider: F) -> Provider
where
    F: Fn(PicklistCall) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Vec<Value>>> + Send + 'static,
{
    Arc::new(move |call| Box::pin(provider(call)))
}

pub fn has(name: &str) -> bool {
    PROVIDERS.read().expect("picklists").contains_key(name)
}

pub fn get(name: &str) -> Option<Provider> {
    PROVIDERS.read().expect("picklists").get(name).cloned()
}

pub fn names() -> Vec<String> {
    PROVIDERS.read().expect("picklists").keys().cloned().collect()
}

/// The rows of the picklist $name, `None` while no provider has the name.
pub async fn options(name: &str, call: PicklistCall) -> laravel::Result<Option<Vec<Value>>> {
    match get(name) {
        Some(provider) => Ok(Some(provider(call).await?)),
        None => Ok(None),
    }
}

/// `value => label` pairs or rows as a list of `{value, label}` (PHP `PicklistRegistryService::normalize()`).
pub fn normalize(options: &Value) -> Vec<Value> {
    layout::option_entries(options)
        .into_iter()
        .map(|(key, option)| match option.as_object() {
            Some(row) if row.contains_key("value") => {
                let value = row["value"].clone();
                let label = row.get("label").filter(|label| !label.is_null()).unwrap_or(&value);
                json!({"value": value, "label": php_text(label)})
            }
            _ => json!({"value": array_key(&key), "label": php_text(&option)}),
        })
        .collect()
}

/// A PHP array key: a decimal integer string is an integer.
pub(crate) fn array_key(key: &str) -> Value {
    if is_integer_key(key) {
        key.parse::<i64>().map_or_else(|_| json!(key), |number| json!(number))
    } else {
        json!(key)
    }
}

pub(crate) fn is_integer_key(key: &str) -> bool {
    let digits = key.strip_prefix('-').unwrap_or(key);
    !digits.is_empty()
        && digits.chars().all(|character| character.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && key != "-0"
}

/// `(string) $value`; an array reads `Array`.
pub(crate) fn php_text(value: &Value) -> String {
    match value {
        Value::Array(_) | Value::Object(_) => "Array".to_owned(),
        scalar => crate::cells::text(scalar),
    }
}

/// The options of an entry (`options:` of a field, filter or column): the rows written in the YAML as written, a
/// picklist's or a setup collection's rows; `None` without options or for an unknown picklist.
pub async fn rows(entry: &Value, ctx: &Ctx) -> laravel::Result<Option<Value>> {
    if let Some(rows) = layout::option_rows(entry) {
        return Ok(Some(rows));
    }
    if let Some(name) = layout::picklist(entry) {
        return Ok(options(name, PicklistCall::new(ctx)).await?.map(Value::Array));
    }
    if let Some((key, label, value)) = layout::collection(entry) {
        return Ok(Some(Value::Array(
            collection_options(ctx, &key, &label, value.as_deref()).await?,
        )));
    }
    Ok(None)
}

/// The entries of the setup collection $key as `{value, label}`, labels in the editing language (PHP
/// `SetupCollectionService::selectOptions()`): the value is the entry id, or its field $value_field.
pub async fn collection_options(
    ctx: &Ctx,
    key: &str,
    display_field: &str,
    value_field: Option<&str>,
) -> laravel::Result<Vec<Value>> {
    let tenant_id = ctx.tenant_id().unwrap_or_default();
    let collection: Option<i64> = db::table("noerd_collections")
        .filter(col("tenant_id").eq(tenant_id) & col("collection_key").eq(key.to_owned()))
        .order_by("id")
        .value("id")
        .await?;
    let Some(collection) = collection else {
        return Ok(Vec::new());
    };
    let default_code = default_language(tenant_id).await?;
    let locale = ctx
        .session
        .get::<String>("selectedLanguage")
        .unwrap_or_else(|| default_code.clone());
    let entries = crate::table::rows(
        &db::table("noerd_collection_entries")
            .select(["id", "data"])
            .filter(col("setup_collection_id").eq(collection) & col("tenant_id").eq(tenant_id))
            .order_by("sort")
            .order_by("id"),
    )
    .await?;

    Ok(entries
        .iter()
        .map(|entry| {
            let data = match entry.get("data") {
                Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
                Some(data) => data.clone(),
                None => Value::Null,
            };
            json!({
                "value": match value_field {
                    Some(field) if !field.is_empty() => data.get(field).filter(|value| !value.is_null()).cloned().unwrap_or(json!("")),
                    _ => entry.get("id").cloned().unwrap_or(Value::Null),
                },
                "label": entry_label(data.get(display_field), &locale, &default_code),
            })
        })
        .collect())
}

fn entry_label(label: Option<&Value>, locale: &str, default_code: &str) -> String {
    let label = match label {
        Some(Value::Object(translations)) => {
            let set = |code: &str| translations.get(code).filter(|text| !text.is_null());
            set(locale).or_else(|| set(default_code)).cloned().unwrap_or_else(|| {
                let first = translations.values().next().cloned().unwrap_or(Value::Null);
                if php_truthy(&first) { first } else { json!("") }
            })
        }
        Some(Value::Array(items)) => items
            .first()
            .filter(|first| php_truthy(first))
            .cloned()
            .unwrap_or(json!("")),
        Some(label) => label.clone(),
        None => json!(""),
    };
    php_text(&label)
}

fn php_truthy(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty() && text != "0",
        Value::Number(number) => number.as_f64().unwrap_or_default() != 0.0,
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        Value::Bool(true) => true,
    }
}

/// The code of the tenant's default language, `en` without one (PHP `NoerdLanguage::defaultCode()`).
async fn default_language(tenant_id: i64) -> laravel::Result<String> {
    let code: Option<String> = db::table("noerd_languages")
        .filter(col("tenant_id").eq(tenant_id) & col("is_default").eq(true))
        .order_by("id")
        .value("code")
        .await?;
    Ok(code.unwrap_or_else(|| "en".to_owned()))
}

/// The options of the selects of the form $detail_component by field, for the list columns that mirror them (PHP
/// `PicklistBadges::optionsFromDetail()`); setup collections only where they store a value of their own.
pub async fn badge_options(ctx: &Ctx, detail_component: &str) -> laravel::Result<Map<String, Value>> {
    let config = crate::resources::call::detail_config(detail_component, crate::resources::call::SCREEN);
    let mut fields: Vec<&Value> = Vec::new();
    layout::walk(
        config
            .get("fields")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default(),
        &mut |field| fields.push(field),
    );

    let mut options = Map::new();
    for field in fields {
        let Some(key) = field.get("field").filter(|key| !key.is_null()).map(php_text) else {
            continue;
        };
        let kind = field.get("type").and_then(Value::as_str);
        if kind == Some("setupCollectionSelect")
            && let Some((collection, label, Some(value))) = layout::collection(field)
        {
            let rows = collection_options(ctx, &collection, &label, Some(&value)).await?;
            if !rows.is_empty() {
                options.insert(key, Value::Array(rows));
            }
            continue;
        }
        if kind == Some("select")
            && let Some(rows) = layout::option_rows(field)
            && !layout::option_entries(&rows).is_empty()
        {
            options.insert(key, rows);
        }
    }
    Ok(options)
}

/// $list with every plain text column whose field has options turned into a badge column (PHP
/// `PicklistBadges::apply()`).
pub fn apply_badges(mut list: Value, options_by_field: &Map<String, Value>) -> Value {
    if options_by_field.is_empty() {
        return list;
    }
    let Some(columns) = list.get_mut("columns").and_then(Value::as_array_mut) else {
        return list;
    };
    for column in columns.iter_mut().filter(|column| column.is_object()) {
        let Some(field) = column.get("field").filter(|field| !field.is_null()).map(php_text) else {
            continue;
        };
        let kind = column.get("type").filter(|kind| !kind.is_null());
        let Some(options) = options_by_field.get(&field).filter(|options| !options.is_null()) else {
            continue;
        };
        if column.get("options").is_some_and(|options| !options.is_null())
            || kind.is_some_and(|kind| kind != "text")
            || layout::is_computed(column)
        {
            continue;
        }
        column["type"] = json!("badge");
        column["options"] = options.clone();
    }
    list
}

fn builtins() -> IndexMap<String, Provider> {
    let mut providers: IndexMap<String, Provider> = IndexMap::new();
    providers.insert(TENANT_USERS.to_owned(), boxed(tenant_users));
    providers.insert(USER_TENANTS.to_owned(), boxed(user_tenants));
    providers.insert(ACTIVE_LANGUAGES.to_owned(), boxed(active_languages));
    providers.insert(CURRENCIES.to_owned(), boxed(currencies));
    providers.insert(FORMAT_LOCALES.to_owned(), boxed(format_locales));
    providers.insert(USER_LANGUAGES.to_owned(), boxed(user_languages));
    providers.insert(ADMIN_LANGUAGES.to_owned(), boxed(admin_languages));
    providers
}

/// The people of the tenant, by name (PHP `TenantUsers::options()`).
async fn tenant_users(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    let Some(tenant_id) = call.ctx.tenant_id() else {
        return Err(crate::error(500, "No tenant is selected."));
    };
    let ids: Vec<i64> = db::table("noerd_users_tenants")
        .filter(col("tenant_id").eq(tenant_id))
        .pluck("user_id")
        .await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut query = db::table("noerd_users")
        .select(["id", "name"])
        .filter(col("id").is_in(ids))
        .order_by("name");
    if let Some(search) = call.search.as_deref().filter(|search| !search.is_empty()) {
        query = query.filter(col("name").contains(search));
    }
    Ok(crate::table::rows(&query)
        .await?
        .iter()
        .map(|row| json!({"value": row.get("id").and_then(Value::as_i64).unwrap_or_default(), "label": php_text(row.get("name").unwrap_or(&Value::Null))}))
        .collect())
}

/// The tenants an administrator assigns accounts to (PHP `NoerdUserResource::tenantOptions()`).
async fn user_tenants(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    let ctx = &call.ctx;
    let super_admin = ctx.is_super_admin();
    if !crate::tenancy::multiple() {
        if !super_admin {
            return Ok(Vec::new());
        }
        let ids: Vec<i64> = db::table("noerd_tenants").order_by("id").pluck("id").await?;
        let mut options: Vec<Value> = ids
            .into_iter()
            .map(|id| json!({"value": id, "label": ctx.t("With access")}))
            .collect();
        options.push(json!({"value": WITHOUT_TENANT, "label": ctx.t("Without access")}));
        return Ok(options);
    }

    let ids = match &ctx.user {
        Some(user) => user.administered_tenant_ids().await?,
        None => Vec::new(),
    };
    let mut options = Vec::new();
    if !ids.is_empty() {
        let rows = crate::table::rows(
            &db::table("noerd_tenants")
                .select(["id", "name"])
                .filter(col("id").is_in(ids.clone())),
        )
        .await?;
        for id in ids {
            let name = rows
                .iter()
                .find(|row| row.get("id").and_then(Value::as_i64) == Some(id))
                .and_then(|row| row.get("name"))
                .cloned()
                .unwrap_or(Value::Null);
            options.push(json!({"value": id, "label": php_text(&name)}));
        }
    }
    if super_admin {
        options.push(json!({"value": WITHOUT_TENANT, "label": ctx.t("Without tenant")}));
    }
    Ok(options)
}

async fn language_rows(tenant_id: i64, order: &str) -> laravel::Result<Vec<Map<String, Value>>> {
    crate::table::rows(
        &db::table("noerd_languages")
            .select(["code", "name"])
            .filter(col("tenant_id").eq(tenant_id) & col("is_active").eq(true))
            .order_by(col("is_default").desc())
            .order_by(order.to_owned()),
    )
    .await
}

/// `code => name` in PHP `pluck('name', 'code')` order: a repeated code keeps its first place and its last name.
fn by_code(rows: &[Map<String, Value>]) -> Vec<Value> {
    let mut options: IndexMap<String, String> = IndexMap::new();
    for row in rows {
        options.insert(
            php_text(row.get("code").unwrap_or(&Value::Null)),
            php_text(row.get("name").unwrap_or(&Value::Null)),
        );
    }
    options
        .into_iter()
        .map(|(code, name)| json!({"value": array_key(&code), "label": name}))
        .collect()
}

/// The active languages of the tenant, empty while there is only one (PHP `NoerdLanguage::activeOptions()`).
async fn active_languages(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    let options = by_code(&language_rows(call.ctx.tenant_id().unwrap_or_default(), "name").await?);
    Ok(if options.len() < 2 { Vec::new() } else { options })
}

async fn admin_languages(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    crate::admin_languages::options(call.ctx.tenant_id().unwrap_or_default()).await
}

/// The languages a person may choose, the default language without any (PHP `NoerdSettings::userLanguageOptions()`).
async fn user_languages(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    let tenant_id = call.ctx.tenant_id().unwrap_or_default();
    let options = by_code(&language_rows(tenant_id, "sort_order").await?);
    if !options.is_empty() {
        return Ok(options);
    }
    let code = default_language(tenant_id).await?;
    Ok(vec![json!({"value": array_key(&code), "label": code})])
}

/// ISO 4217 code and English name (PHP `CurrencyHelper::CURRENCIES`).
const CURRENCY_NAMES: [(&str, &str); 6] = [
    ("EUR", "Euro"),
    ("USD", "US Dollar"),
    ("GBP", "British Pound"),
    ("CHF", "Swiss Franc"),
    ("CZK", "Czech Koruna"),
    ("DKK", "Danish Krone"),
];

/// PHP `CurrencyHelper::options()`.
async fn currencies(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    let locale = format_locale(&call.ctx).await?;
    Ok(currency_options(&call.ctx.locale, &locale))
}

fn currency_options(language: &str, locale: &str) -> Vec<Value> {
    CURRENCY_NAMES
        .iter()
        .map(|(code, name)| {
            let label = format!(
                "{code} - {} ({})",
                crate::i18n::translate(language, name),
                crate::cells::money(1234.56, code, locale)
            );
            json!({"value": code, "label": label})
        })
        .collect()
}

/// The locales noerd formats in (PHP `Locales::SUPPORTED`) with their English and German display names.
const LOCALES: [(&str, &str, &str); 22] = [
    ("de-DE", "German (Germany)", "Deutsch (Deutschland)"),
    ("de-AT", "German (Austria)", "Deutsch (Österreich)"),
    ("de-CH", "German (Switzerland)", "Deutsch (Schweiz)"),
    ("en-US", "English (United States)", "Englisch (Vereinigte Staaten)"),
    ("en-GB", "English (United Kingdom)", "Englisch (Vereinigtes Königreich)"),
    ("en-IE", "English (Ireland)", "Englisch (Irland)"),
    ("fr-FR", "French (France)", "Französisch (Frankreich)"),
    ("fr-CH", "French (Switzerland)", "Französisch (Schweiz)"),
    ("it-IT", "Italian (Italy)", "Italienisch (Italien)"),
    ("it-CH", "Italian (Switzerland)", "Italienisch (Schweiz)"),
    ("nl-NL", "Dutch (Netherlands)", "Niederländisch (Niederlande)"),
    ("nl-BE", "Dutch (Belgium)", "Niederländisch (Belgien)"),
    ("es-ES", "Spanish (Spain)", "Spanisch (Spanien)"),
    ("pt-PT", "Portuguese (Portugal)", "Portugiesisch (Portugal)"),
    ("pl-PL", "Polish (Poland)", "Polnisch (Polen)"),
    ("cs-CZ", "Czech (Czechia)", "Tschechisch (Tschechien)"),
    ("da-DK", "Danish (Denmark)", "Dänisch (Dänemark)"),
    ("sv-SE", "Swedish (Sweden)", "Schwedisch (Schweden)"),
    ("nb-NO", "Norwegian Bokmål (Norway)", "Norwegisch (Bokmål) (Norwegen)"),
    ("fi-FI", "Finnish (Finland)", "Finnisch (Finnland)"),
    ("ro-RO", "Romanian (Romania)", "Rumänisch (Rumänien)"),
    ("bg-BG", "Bulgarian (Bulgaria)", "Bulgarisch (Bulgarien)"),
];

/// PHP `Locales::options()`: each locale named in the reader's language with a number and a date written in it.
async fn format_locales(call: PicklistCall) -> laravel::Result<Vec<Value>> {
    Ok(locale_options(&call.ctx.locale))
}

fn locale_options(language: &str) -> Vec<Value> {
    let german = language
        .split(['-', '_'])
        .next()
        .is_some_and(|code| code.eq_ignore_ascii_case("de"));
    let no_titles = |_: &str, _: &Value| None;
    LOCALES
        .iter()
        .map(|(locale, english, deutsch)| {
            let formatting = crate::cells::Formatting {
                locale: (*locale).to_owned(),
                ..crate::cells::Formatting::for_language(language)
            };
            let mut column = Map::new();
            column.insert("type".to_owned(), json!("date"));
            let date = crate::cells::format(&json!("2026-12-31"), &column, &formatting, &no_titles);
            let name = if german { deutsch } else { english };
            json!({"value": locale, "label": format!("{name} · {} · {date}", crate::cells::number(1234.56, 2, locale))})
        })
        .collect()
}

/// `de_de` → `de-DE` (PHP `Locales::normalize()`).
fn normalize_locale(locale: &str) -> String {
    let mut parts = locale.trim().splitn(2, ['-', '_']);
    let language = parts.next().unwrap_or_default().to_lowercase();
    match parts.next().filter(|region| !region.is_empty()) {
        Some(region) => format!("{language}-{}", region.to_uppercase()),
        None => language,
    }
}

fn supported_locale(locale: Option<&str>) -> Option<String> {
    let normalized = normalize_locale(locale?);
    LOCALES
        .iter()
        .any(|(known, _, _)| *known == normalized)
        .then_some(normalized)
}

/// The notation of numbers and dates (PHP `FormatHelper::locale()`): the person's format locale, else the tenant's,
/// else the default locale of the interface language.
pub async fn format_locale(ctx: &Ctx) -> laravel::Result<String> {
    if let Some(user_id) = ctx.user_id() {
        let own: Option<Option<String>> = db::table("noerd_user_settings")
            .filter(col("user_id").eq(user_id))
            .value("format_locale")
            .await?;
        if let Some(locale) = supported_locale(own.flatten().as_deref()) {
            return Ok(locale);
        }
    }
    if let Some(tenant_id) = ctx.tenant_id() {
        let tenant: Option<Option<String>> = db::table("noerd_settings")
            .filter(col("tenant_id").eq(tenant_id))
            .value("locale")
            .await?;
        if let Some(locale) = supported_locale(tenant.flatten().as_deref()) {
            return Ok(locale);
        }
    }
    Ok(crate::cells::default_locale(&ctx.locale).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn german() {
        crate::i18n::add("noerd/noerd-php", "de", include_str!("../resources/lang/de.json"));
    }

    #[test]
    fn normalize_reads_both_shapes_as_php_does() {
        let options = json!({"a": "A", "5": "Five", "07": "Seven", "0": {"value": "x", "label": "X", "color": "red"}, "1": {"value": 3}, "2": {"label": "nolabel"}});
        assert_eq!(
            normalize(&options),
            vec![
                json!({"value": "a", "label": "A"}),
                json!({"value": 5, "label": "Five"}),
                json!({"value": "07", "label": "Seven"}),
                json!({"value": "x", "label": "X"}),
                json!({"value": 3, "label": "3"}),
                json!({"value": 2, "label": "Array"}),
            ]
        );
        assert_eq!(
            normalize(&json!(["No", "Yes"])),
            vec![json!({"value": 0, "label": "No"}), json!({"value": 1, "label": "Yes"})]
        );
    }

    #[test]
    fn integer_keys_follow_php() {
        assert!(is_integer_key("0") && is_integer_key("12") && is_integer_key("-3"));
        assert!(
            !is_integer_key("07")
                && !is_integer_key("-0")
                && !is_integer_key("1.5")
                && !is_integer_key("")
                && !is_integer_key("a")
        );
    }

    #[test]
    fn registry_registers_and_replaces() {
        assert!(has(TENANT_USERS) && has(FORMAT_LOCALES) && has(CURRENCIES));
        register("zzPicklist", |_call| async {
            Ok(vec![json!({"value": 1, "label": "One"})])
        });
        assert!(has("zzPicklist") && names().contains(&"zzPicklist".to_owned()));
        assert!(get("zzUnknown").is_none());
    }

    #[test]
    fn currency_options_match_php() {
        german();
        let labels = |language: &str, locale: &str| {
            currency_options(language, locale)
                .iter()
                .map(|row| row["label"].as_str().unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels("en", "en-US"),
            [
                "EUR - Euro (€1,234.56)",
                "USD - US Dollar ($1,234.56)",
                "GBP - British Pound (£1,234.56)",
                "CHF - Swiss Franc (CHF\u{a0}1,234.56)",
                "CZK - Czech Koruna (CZK\u{a0}1,234.56)",
                "DKK - Danish Krone (DKK\u{a0}1,234.56)"
            ]
        );
        assert_eq!(labels("de", "de-DE")[1], "USD - US-Dollar (1.234,56\u{a0}$)");
        assert_eq!(currency_options("de", "de-DE")[0]["value"], json!("EUR"));
    }

    #[test]
    fn locale_options_match_php() {
        let en = locale_options("en");
        assert_eq!(en.len(), 22);
        assert_eq!(
            en[0],
            json!({"value": "de-DE", "label": "German (Germany) · 1.234,56 · 31.12.2026"})
        );
        assert_eq!(en[3]["label"], json!("English (United States) · 1,234.56 · 12/31/2026"));
        assert_eq!(en[15]["label"], json!("Czech (Czechia) · 1\u{a0}234,56 · 31. 12. 2026"));
        assert_eq!(en[17]["label"], json!("Swedish (Sweden) · 1\u{a0}234,56 · 2026-12-31"));
        let de = locale_options("de");
        assert_eq!(de[2]["label"], json!("Deutsch (Schweiz) · 1’234.56 · 31.12.2026"));
        assert_eq!(
            de[18]["label"],
            json!("Norwegisch (Bokmål) (Norwegen) · 1\u{a0}234,56 · 31.12.2026")
        );
    }

    #[test]
    fn entry_labels_follow_the_editing_language() {
        let name = json!({"de": "Deutschland", "en": "Germany"});
        assert_eq!(entry_label(Some(&name), "de", "en"), "Deutschland");
        assert_eq!(entry_label(Some(&name), "fr", "en"), "Germany");
        assert_eq!(entry_label(Some(&json!({"it": "Germania"})), "fr", "en"), "Germania");
        assert_eq!(entry_label(Some(&json!({"it": ""})), "fr", "en"), "");
        assert_eq!(entry_label(Some(&json!(12)), "de", "en"), "12");
        assert_eq!(entry_label(None, "de", "en"), "");
    }

    #[test]
    fn badges_replace_plain_text_columns_only() {
        let list = json!({"columns": [
            {"field": "status"},
            {"field": "status", "type": "text"},
            {"field": "status", "type": "date"},
            {"field": "status", "options": [{"value": "a", "label": "A"}]},
            {"field": "name"},
            {"label": "no field"},
        ]});
        let mut options = Map::new();
        options.insert("status".to_owned(), json!([{"value": "open", "label": "Open"}]));
        let applied = apply_badges(list, &options);
        let columns = applied["columns"].as_array().expect("columns");
        assert_eq!(
            columns[0],
            json!({"field": "status", "type": "badge", "options": [{"value": "open", "label": "Open"}]})
        );
        assert_eq!(columns[1]["type"], json!("badge"));
        assert_eq!(columns[2]["type"], json!("date"));
        assert_eq!(columns[3]["options"], json!([{"value": "a", "label": "A"}]));
        assert_eq!(columns[4], json!({"field": "name"}));
    }

    #[test]
    fn locales_normalize_as_php() {
        assert_eq!(normalize_locale("de_de"), "de-DE");
        assert_eq!(normalize_locale(" EN "), "en");
        assert_eq!(supported_locale(Some("en_gb")).as_deref(), Some("en-GB"));
        assert_eq!(supported_locale(Some("xx-YY")), None);
    }
}

/// System Settings → Default Language while it is active, else the tenant's default setup language (PHP
/// `NoerdSettings::defaultUserLanguage()`).
pub async fn default_user_language(tenant_id: i64) -> laravel::Result<String> {
    let codes: Vec<String> = language_rows(tenant_id, "sort_order").await?.iter().map(|row| php_text(row.get("code").unwrap_or(&Value::Null))).collect();
    let fallback = default_language(tenant_id).await?;
    if codes.is_empty() {
        return Ok(fallback);
    }
    let configured = crate::formatting::settings_for(Some(tenant_id)).await?.and_then(|settings| settings.default_language);
    if let Some(configured) = configured.filter(|code| codes.contains(code)) {
        return Ok(configured);
    }
    Ok(if codes.contains(&fallback) { fallback } else { codes[0].clone() })
}
