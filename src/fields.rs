//! The field types of a form (PHP `FieldTypeRegistry`, `BuiltInFieldTypes`):
//! the element each renders with and the props it resolves (`extra`).

use std::future::Future;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::link::truthy;
use crate::shell::BoxFuture;
use crate::theme::Theme;

type Resolver = Arc<dyn Fn(Ctx, Value, Value, Option<String>) -> BoxFuture<'static, laravel::Result<Map<String, Value>>> + Send + Sync>;

struct FieldType {
    name: String,
    /// `module::element` (`customer::address-card`).
    target: String,
    resolver: Option<Resolver>,
}

static TYPES: LazyLock<RwLock<Vec<FieldType>>> = LazyLock::new(|| {
    let built_in = [
        ("select", "input-select"),
        ("picklist", "picklist"),
        ("setupCollectionSelect", "setup-collection-select"),
        ("belongsToMany", "belongs-to-many"),
        ("checkbox", "checkbox"),
        ("richText", "rich-text"),
        ("translatableRichText", "translatable-rich-text"),
        ("translatableText", "translatable-text"),
        ("translatableTextarea", "translatable-textarea"),
        ("button", "button"),
        ("colorHex", "color-hex"),
        ("currency", "input-currency"),
        ("textarea", "input-textarea"),
        ("file", "file"),
        ("image", "image"),
        ("icon", "icon"),
        ("spacer", "spacer"),
        ("phone", "phone"),
        ("email", "email"),
        ("notice", "notice"),
        ("tenantAccess", "tenant-access"),
        ("languageSwitch", "language-switch"),
        ("dropzone", "dropzone"),
    ];

    RwLock::new(built_in.into_iter().map(|(name, element)| FieldType { name: name.to_owned(), target: format!("noerd::{element}"), resolver: None }).collect())
});

/// Register the field type $name, rendered by $target (`module::element`),
/// its `extra` props resolved by $resolver from the field, the record and the record's id.
pub fn register<F, Fut>(name: &str, target: &str, resolver: F)
where
    F: Fn(Ctx, Value, Value, Option<String>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Map<String, Value>>> + Send + 'static,
{
    let resolver: Resolver = Arc::new(move |ctx, field, record, id| Box::pin(resolver(ctx, field, record, id)));
    let mut types = TYPES.write().expect("field types");
    types.retain(|known| known.name != name);
    types.push(FieldType { name: name.to_owned(), target: target.to_owned(), resolver: Some(resolver) });
}

fn find(name: &str) -> Option<(String, Option<Resolver>)> {
    TYPES.read().expect("field types").iter().find(|known| known.name == name).map(|known| (known.target.clone(), known.resolver.clone()))
}

/// One field of a form block (PHP `DetailPresenter::field`).
pub async fn present(ctx: &Ctx, mut field: Value, theme: &Theme, model_id: Option<&str>, record: &Value, index: &str) -> laravel::Result<Value> {
    let kind = field.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = field.get("name").and_then(Value::as_str).map(|name| crate::detail::unbind(name).to_owned());
    field["name"] = json!(name);
    field["label"] = field.get("label").map_or(Value::Null, |label| json!(ctx.t(&crate::routes::scalar(label))));
    let highlighted = truthy(field.get("highlight"));

    let definition = find(&kind);
    let extra = match definition.as_ref().and_then(|(_, resolver)| resolver.clone()) {
        Some(resolver) => resolver(ctx.clone(), field.clone(), record.clone(), model_id.map(str::to_owned)).await?,
        None => Map::new(),
    };
    let (module, element) = match &definition {
        Some((target, _)) => match target.split_once("::") {
            Some((module, element)) => (module.to_owned(), element.to_owned()),
            None => ("noerd".to_owned(), target.clone()),
        },
        None => ("noerd".to_owned(), "input".to_owned()),
    };

    let help = field.get("helpText").and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(|text| ctx.t(text));
    let key = format!("{}-{index}", name.clone().unwrap_or_else(|| kind.clone()));
    let show = crate::detail::conditions(&field);

    Ok(json!({
        "kind": "field",
        "key": key,
        "type": kind,
        "name": name,
        "theme": theme.name,
        "span": if theme.full_width_rows { json!("full") } else { json!(field.get("colspan").and_then(Value::as_i64).unwrap_or(3)) },
        "highlighted": highlighted,
        "show": show,
        "context": {
            "helpText": help,
            "translatable": kind.starts_with("translatable"),
            "highlighted": highlighted,
        },
        "element": element,
        "module": module,
        "field": enrich(ctx, field, &element, theme, record).await?,
        "extra": extra,
    }))
}

async fn enrich(ctx: &Ctx, mut field: Value, element: &str, theme: &Theme, record: &Value) -> laravel::Result<Value> {
    let kind = field.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut resolved = Map::new();

    if kind == "setupCollectionSelect" || element == "setup-collection-select" {
        resolved.insert("options".to_owned(), Value::Array(collection_options(ctx, &field).await?));
    }

    if let Some(Value::Array(options)) = field.get("options").cloned() {
        let translated: Vec<Value> = options
            .into_iter()
            .map(|mut option| {
                if let Some(label) = option.get("label").map(crate::routes::scalar) {
                    option["label"] = json!(ctx.t(&label));
                }
                option
            })
            .collect();
        field["options"] = Value::Array(translated);
    }

    let step = field.get("step").map(crate::routes::scalar).filter(|step| kind == "number" && !step.is_empty());
    resolved.insert("step".to_owned(), json!(step));

    if theme.text_only {
        let value = field.get("name").and_then(Value::as_str).and_then(|name| crate::link::data_get(record, name)).cloned().unwrap_or(Value::Null);
        let text = crate::list::text(&value);
        let format = match kind.as_str() {
            "currency" => "currency",
            "checkbox" => "boolean",
            "select" | "picklist" | "setupCollectionSelect" => "select",
            "textarea" | "translatableTextarea" => "multiline",
            "phone" | "email" | "date" | "time" | "number" => kind.as_str(),
            "datetime" | "datetime-local" => "datetime",
            _ => "text",
        };
        let phone = if format == "phone" {
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            if digits.is_empty() { String::new() } else { format!("{}{digits}", if text.trim().starts_with('+') { "+" } else { "" }) }
        } else {
            String::new()
        };
        resolved.insert("display".to_owned(), json!({ "format": format, "text": text, "phone": phone }));
    }

    field["resolved"] = Value::Object(resolved);
    if let Some(placeholder) = field.get("placeholder").and_then(Value::as_str).map(str::to_owned) {
        field["placeholder"] = json!(ctx.t(&placeholder));
    }

    Ok(field)
}

/// The entries of the setup collection a `setupCollectionSelect` names, as options.
async fn collection_options(ctx: &Ctx, field: &Value) -> laravel::Result<Vec<Value>> {
    let Some(tenant_id) = ctx.tenant_id() else {
        return Ok(Vec::new());
    };
    let key = field.get("collectionKey").map(crate::routes::scalar).unwrap_or_default();
    let display = field.get("displayField").map(crate::routes::scalar).unwrap_or_else(|| "name".to_owned());
    let value_field = field.get("valueField").map(crate::routes::scalar);
    let selected = crate::detail::content_language(ctx).await?;
    let default = crate::detail::language(ctx).await?.as_str().unwrap_or("en").to_owned();

    let entries = crate::table::rows(
        &laravel::db::table("setup_collection_entries")
            .join("setup_collections", laravel::db::col("setup_collections.id").eq(laravel::db::col("setup_collection_entries.setup_collection_id")))
            .select(["setup_collection_entries.id", "setup_collection_entries.data"])
            .filter(laravel::db::col("setup_collections.tenant_id").eq(tenant_id) & laravel::db::col("setup_collections.collection_key").eq(key))
            .order_by("setup_collection_entries.sort"),
    )
    .await?;

    Ok(entries
        .into_iter()
        .map(|entry| {
            let data = match entry.get("data") {
                Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
                Some(other) => other.clone(),
                None => Value::Null,
            };
            let label = match data.get(&display) {
                Some(Value::Object(translations)) => translations.get(&selected).or_else(|| translations.get(&default)).or_else(|| translations.values().next()).map(crate::routes::scalar).unwrap_or_default(),
                Some(other) => crate::routes::scalar(other),
                None => String::new(),
            };
            let value = match &value_field {
                Some(name) => data.get(name).map(crate::routes::scalar).unwrap_or_default(),
                None => entry.get("id").map(crate::routes::scalar).unwrap_or_default(),
            };
            json!({ "value": value, "label": label })
        })
        .collect())
}

/// The relation props of a field (PHP `RelationFieldRegistry::relation`): the
/// record it points to and the URLs that pick, open and create one.
pub fn relation(title: String, record: Value, record_fields: Vec<&str>, list_route: &str, detail_route: &str, scope: &Map<String, Value>) -> Map<String, Value> {
    let mut picker = scope.clone();
    picker.insert("select".to_owned(), json!(1));
    let mut detail = scope.clone();
    detail.insert("modelId".to_owned(), json!(0));

    let detail_url = crate::routes::url(detail_route, &detail).map(|url| url.replacen("/0", "/:id", 1));
    let create_url = crate::routes::url(detail_route, scope);

    let mut extra = Map::new();
    extra.insert(
        "relation".to_owned(),
        json!({
            "title": title,
            "record": record,
            "recordFields": record_fields,
            "titleField": null,
            "pickerUrl": crate::routes::url(list_route, &picker),
            "detailUrl": detail_url,
            "createUrl": create_url,
        }),
    );
    extra
}
