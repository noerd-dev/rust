//! The element a form field type draws with (PHP `FieldTypeRegistryService`, `BuiltInFieldTypes`).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde_json::{Map, Value};

use crate::ctx::Ctx;
use crate::shell::BoxFuture;

/// The extra props of a field of the type: field, record, model id.
pub type Resolver = Arc<dyn Fn(&Value, &Map<String, Value>, Option<&str>) -> Map<String, Value> + Send + Sync>;

/// The extra props of a field of the type that reads the database (a relation's record).
pub type AsyncResolver = Arc<dyn for<'a> Fn(&'a Ctx, &'a Value, &'a Map<String, Value>) -> BoxFuture<'a, laravel::Result<Map<String, Value>>> + Send + Sync>;

#[derive(Clone)]
pub struct FieldType {
    /// `noerd::input-select`: the module and the element.
    pub target: String,
    pub resolver: Option<Resolver>,
    pub async_resolver: Option<AsyncResolver>,
}

impl FieldType {
    pub fn element(target: &str) -> Self {
        Self { target: target.to_owned(), resolver: None, async_resolver: None }
    }

    pub fn with_resolver(mut self, resolver: Resolver) -> Self {
        self.resolver = Some(resolver);
        self
    }

    pub fn with_async_resolver(mut self, resolver: AsyncResolver) -> Self {
        self.async_resolver = Some(resolver);
        self
    }

    /// The element without its module.
    pub fn element_name(&self) -> &str {
        self.target.rsplit("::").next().unwrap_or(&self.target)
    }

    pub fn module(&self) -> &str {
        match self.target.split_once("::") {
            Some((module, _)) => module,
            None => "noerd",
        }
    }
}

const ELEMENTS: [(&str, &str); 24] = [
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
    ("lookup", "lookup"),
];

static REGISTRY: LazyLock<RwLock<HashMap<String, FieldType>>> = LazyLock::new(|| {
    let mut types: HashMap<String, FieldType> = ELEMENTS.iter().map(|(name, element)| ((*name).to_owned(), FieldType::element(&format!("noerd::{element}")))).collect();
    types.insert("map".into(), FieldType::element("noerd::spacer"));
    RwLock::new(types)
});

/// Register the field type $name; a later registration replaces an earlier one.
pub fn register(name: &str, definition: FieldType) {
    REGISTRY.write().expect("field types").insert(name.to_owned(), definition);
}

pub fn get(name: &str) -> Option<FieldType> {
    REGISTRY.read().expect("field types").get(name).cloned()
}
