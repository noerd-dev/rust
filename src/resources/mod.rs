//! Resources: the records of a model as every channel reads and writes them
//! (PHP `Resource`, `ResourceRegistry`, `ResourceGateway`).
//!
//! A resource names its model (table, casts, guarded columns, relations) and
//! the YAML of its list and its form; its contract — the fields, what they
//! accept, which channels and apps it belongs to — is read off the table and
//! those YAMLs, adjusted by what the resource declares (`contract()`).
//! The screens (`noerd(router, uri, page)`), the REST API and the module
//! extensions all go through the gateway, so they validate, authorize and
//! answer alike.

pub mod definition;
pub mod field;
pub mod gateway;
pub mod http;
pub mod layout;
pub mod list_presenter;
pub mod detail_presenter;
pub mod relation_fields;
pub mod schema;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, RwLock};

use laravel::db::{self, Builder, Condition, col};
use serde_json::{Map, Value, json};

pub use definition::Definition;
pub use field::{Field, FieldType};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A record as its columns (casts applied) and the relations loaded with it.
pub type Record = Map<String, Value>;

pub const VERSION: &str = "version";
pub const WEB: &str = "web";
pub const API: &str = "api";
pub const MCP: &str = "mcp";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    List,
    Get,
    Create,
    Update,
    Delete,
}

impl Operation {
    pub const ALL: [Operation; 5] = [Self::List, Self::Get, Self::Create, Self::Update, Self::Delete];

    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "list" => Self::List,
            "get" => Self::Get,
            "create" => Self::Create,
            "update" => Self::Update,
            "delete" => Self::Delete,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Get => "get",
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }

    /// The object gate the operation is checked with.
    pub fn gate(self) -> &'static str {
        match self {
            Self::List | Self::Get => crate::access::OBJECT_READ,
            Self::Create => crate::access::OBJECT_CREATE,
            Self::Update => crate::access::OBJECT_WRITE,
            Self::Delete => crate::access::OBJECT_DELETE,
        }
    }
}

/// Why a call of the gateway did not happen.
#[derive(Debug)]
pub enum Failure {
    /// 422: the input breaks the rules, by field.
    Invalid(Vec<(String, Vec<String>)>),
    /// 422 (409 when the record changed meanwhile): the domain refused.
    Refused { message: String, conflict: bool },
    NotFound,
    Forbidden,
    Error(laravel::Error),
}

impl From<laravel::Error> for Failure {
    fn from(error: laravel::Error) -> Self {
        Self::Error(error)
    }
}

impl Failure {
    pub fn invalid(field: &str, message: impl Into<String>) -> Self {
        Self::Invalid(vec![(field.to_owned(), vec![message.into()])])
    }

    pub fn refused(message: impl Into<String>) -> Self {
        Self::Refused { message: message.into(), conflict: false }
    }
}

pub type Outcome<T> = Result<T, Failure>;

/// How a column's value is read (PHP model casts).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    Array,
    Boolean,
    Integer,
    Float,
    Date,
    DateTime,
    Enum(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug)]
pub enum RelationKind {
    /// The foreign key is a column of this table.
    BelongsTo { foreign_key: &'static str },
    /// The foreign key is a column of the related table.
    HasOne { foreign_key: &'static str },
    HasMany { foreign_key: &'static str },
}

#[derive(Clone, Copy, Debug)]
pub struct Relation {
    pub name: &'static str,
    pub kind: RelationKind,
    /// The related model.
    pub model: &'static Model,
}

/// The model of a resource (what PHP reads off the Eloquent class).
#[derive(Debug)]
pub struct Model {
    /// The PHP class (`Noerd\Customers\Models\Customer`): the morph type of audits.
    pub class: &'static str,
    pub table: &'static str,
    pub timestamps: bool,
    pub hidden: &'static [&'static str],
    /// `["*"]` guards every column.
    pub guarded: &'static [&'static str],
    pub casts: &'static [(&'static str, Cast)],
    /// Columns the model gives a default (`$attributes`).
    pub defaults: &'static [(&'static str, Value)],
    pub relations: &'static [Relation],
    /// The model scopes itself to the tenant (`BelongsToTenant`).
    pub tenant_scope: bool,
    pub audited: bool,
}

impl Model {
    /// `Customer` of `Noerd\Customers\Models\Customer`.
    pub fn basename(&self) -> &str {
        self.class.rsplit('\\').next().unwrap_or(self.class)
    }

    pub fn cast(&self, column: &str) -> Option<Cast> {
        self.casts.iter().find(|(name, _)| *name == column).map(|(_, cast)| *cast)
    }

    pub fn relation(&self, name: &str) -> Option<&Relation> {
        self.relations.iter().find(|relation| relation.name == name)
    }

    pub fn guards(&self, column: &str) -> bool {
        self.guarded == ["*"] || self.guarded.contains(&column)
    }

    pub fn qualify(&self, column: &str) -> String {
        format!("{}.{column}", self.table)
    }

    /// A row of the table with the casts applied.
    pub fn read(&self, mut row: Record) -> Record {
        for (column, cast) in self.casts {
            let Some(value) = row.get_mut(*column) else {
                continue;
            };
            *value = match (cast, std::mem::take(value)) {
                (_, Value::Null) => Value::Null,
                (Cast::Array, Value::String(text)) => serde_json::from_str(&text).unwrap_or(Value::Null),
                (Cast::Boolean, other) => json!(crate::link::truthy(Some(&other))),
                (Cast::Integer, other) => crate::format::numeric(&other).map_or(Value::Null, |number| json!(number as i64)),
                (Cast::Float, other) => crate::format::numeric(&other).map_or(Value::Null, |number| json!(number)),
                (Cast::Date, Value::String(text)) => json!(text.get(0..10).unwrap_or(&text)),
                (_, other) => other,
            };
        }
        row
    }

    /// Values to store: lists and maps as JSON text, booleans as integers.
    pub fn write(&self, data: &Record) -> Record {
        data.iter()
            .map(|(column, value)| {
                let stored = match value {
                    Value::Array(_) | Value::Object(_) => Value::String(value.to_string()),
                    Value::Bool(flag) => json!(i64::from(*flag)),
                    other => other.clone(),
                };
                (column.clone(), stored)
            })
            .collect()
    }
}

/// The actor and tenant of a call, the channel it comes through and the
/// layout it validates with (PHP `ResourceContext`).
#[derive(Clone, Debug)]
pub struct Context {
    pub tenant_id: i64,
    pub channel: &'static str,
    pub app: Option<String>,
    /// The detail YAML the call writes with (the screen's own).
    pub layout: Option<Value>,
    /// Readonly fields of the layout are checked by the screen, not here.
    pub guards_readonly: bool,
    pub actor: Option<crate::access::Actor>,
    /// The list YAML of a list screen.
    pub list: Option<Value>,
    /// Where the YAMLs of the request are searched.
    pub scope: crate::app_config::Scope,
    pub locale: String,
}

impl Context {
    pub fn new(tenant_id: i64, channel: &'static str, actor: Option<crate::access::Actor>, scope: crate::app_config::Scope, locale: String) -> Self {
        Self { tenant_id, channel, app: None, layout: None, guards_readonly: false, actor, list: None, scope, locale }
    }

    pub fn limit_channel(&self) -> &'static str {
        if self.channel == WEB { "screen" } else { self.channel }
    }

    pub fn t(&self, key: &str) -> String {
        crate::i18n::translate(&self.locale, key)
    }

    pub fn t_with(&self, key: &str, replacements: &[(&str, String)]) -> String {
        crate::i18n::translate_with(&self.locale, key, replacements)
    }
}

/// What an action hands back: the record, or an answer (`{message}`).
pub enum ActionResult {
    Record(Record),
    Answer(Value),
}

pub type ActionHandler = Arc<dyn for<'a> Fn(&'a Context, Option<Record>, Record) -> BoxFuture<'a, Outcome<ActionResult>> + Send + Sync>;

/// An operation of a resource beyond reading and writing (PHP `ResourceAction`).
#[derive(Clone)]
pub struct Action {
    pub name: String,
    pub description: String,
    pub fields: Vec<Field>,
    pub permission: Operation,
    pub needs_record: bool,
    pub destructive: bool,
    pub bulk: bool,
    pub confirm: Option<String>,
    pub requires: Option<String>,
    pub dialog: Option<String>,
    pub handler: ActionHandler,
}

impl Action {
    pub fn new(name: &str, description: &str, handler: ActionHandler) -> Self {
        Self {
            name: name.to_owned(),
            description: description.to_owned(),
            fields: Vec::new(),
            permission: Operation::Update,
            needs_record: false,
            destructive: false,
            bulk: false,
            confirm: None,
            requires: None,
            dialog: None,
            handler,
        }
    }
}

pub type PersistForm = Arc<dyn for<'a> Fn(&'a Context, &'a Record, Record) -> BoxFuture<'a, Outcome<()>> + Send + Sync>;

/// How the columns of a related record a form shows are saved (PHP `RelationFormDefinition`).
#[derive(Clone)]
pub struct RelationForm {
    pub relation: &'static str,
    /// The columns the form may write; empty: those the layout shows.
    pub fields: Vec<String>,
    pub persist: PersistForm,
    pub persist_when: Option<Arc<dyn Fn(&Record) -> bool + Send + Sync>>,
    pub rules: Vec<(String, Vec<String>)>,
}

/// A resource. Every method has the behaviour of the PHP base class; a
/// resource overrides what its records need.
pub trait Resource: Send + Sync + 'static {
    fn model(&self) -> &'static Model;

    /// The list YAML (`customer::customers-list`).
    fn list_component(&self) -> Option<&'static str> {
        None
    }

    /// The detail YAML (`customer::customer-detail`).
    fn layout_component(&self) -> Option<&'static str> {
        None
    }

    /// What the resource declares beyond what is read off the table and the
    /// YAMLs (PHP `contract()`): `plural`, `label`, `access`, `apps`,
    /// `operations`, `tenantColumn`, `fields`, `readOnly`, `sort`, `title`, …
    fn contract(&self) -> Value {
        json!({})
    }

    fn owns_model(&self) -> bool {
        true
    }

    fn actions(&self) -> Vec<Action> {
        Vec::new()
    }

    fn relation_forms(&self) -> Vec<RelationForm> {
        Vec::new()
    }

    /// Columns of a related model without a resource a field may read (`customer.name`).
    fn related_columns(&self, _relation: &str) -> Vec<&'static str> {
        Vec::new()
    }

    /// The values a new record starts with.
    fn defaults<'a>(&'a self, _ctx: &'a Context) -> BoxFuture<'a, laravel::Result<Record>> {
        Box::pin(async { Ok(Record::new()) })
    }

    fn title(&self, record: &Record) -> String {
        let definition_title = definition::cached(self.model().table).and_then(|definition| definition.title.clone());
        let attributes: Vec<String> = definition_title.unwrap_or_else(|| ["name", "title", "label", "number"].map(str::to_owned).to_vec());
        for attribute in attributes {
            let value = record.get(&attribute).map(crate::list::text).unwrap_or_default();
            if !value.is_empty() {
                return value;
            }
        }
        format!("#{}", record.get("id").map(crate::routes::scalar).unwrap_or_default())
    }

    /// The records of the tenant.
    fn query(&self, tenant_id: i64, definition: &Definition) -> Builder {
        let model = self.model();
        let query = db::table(model.table).select([model.qualify("*")]);
        match &definition.tenant_column {
            Some(column) => query.filter(col(model.qualify(column)).eq(tenant_id)),
            None => query,
        }
    }

    /// Narrow $query to the records matching $search in $columns.
    fn apply_search(&self, query: Builder, search: &str, columns: &[String]) -> Builder {
        match search_condition(self.model(), search, columns) {
            Some(condition) => query.filter(condition),
            None => query,
        }
    }

    /// The value of $field the record holds now.
    fn current_value(&self, record: &Record, field: &str) -> Value {
        crate::link::data_get(&Value::Object(record.clone()), field).cloned().unwrap_or(Value::Null)
    }

    fn create<'a>(&'a self, ctx: &'a Context, data: Record) -> BoxFuture<'a, Outcome<Record>> {
        Box::pin(async move { store::insert(self.model(), ctx, data).await })
    }

    fn update<'a>(&'a self, ctx: &'a Context, record: Record, data: Record) -> BoxFuture<'a, Outcome<Record>> {
        Box::pin(async move { store::update(self.model(), ctx, &record, data).await })
    }

    fn deletion_blocker<'a>(&'a self, _ctx: &'a Context, _record: &'a Record) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }

    fn delete<'a>(&'a self, ctx: &'a Context, record: Record) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move { store::delete(self.model(), ctx, &record).await })
    }
}

/// `col like %search%` over the columns, relation columns through their relation.
pub fn search_condition(model: &Model, search: &str, columns: &[String]) -> Option<Condition> {
    let mut conditions: Vec<Condition> = Vec::new();
    for column in columns {
        match column.split_once('.') {
            Some((relation, related)) if model.relation(relation).is_some() && !related.contains('.') => {
                let relation = model.relation(relation).expect("checked");
                if let RelationKind::BelongsTo { foreign_key } = relation.kind {
                    let target = relation.model;
                    let sub = db::table(target.table).select([target.qualify("id")]).filter(col(target.qualify(related)).contains(search));
                    conditions.push(col(model.qualify(foreign_key)).is_in(sub));
                }
            }
            Some((base, path)) => conditions.push(col(format!("{}->{}", model.qualify(base), path.replace('.', "->"))).contains(search)),
            None => conditions.push(col(model.qualify(column)).contains(search)),
        }
    }
    (!conditions.is_empty()).then(|| db::any(conditions))
}

pub mod store;

/// The resources by key.
static REGISTRY: LazyLock<RwLock<Vec<(String, Arc<dyn Resource>)>>> = LazyLock::new(Default::default);

/// Register a resource under its key (`customer`, the model's table in the singular by default).
pub fn register(key: &str, resource: impl Resource) {
    let mut registry = REGISTRY.write().expect("resource registry");
    if registry.iter().any(|(known, _)| known == key) {
        return;
    }
    registry.push((key.to_owned(), Arc::new(resource)));
}

pub fn get(key: &str) -> Option<Arc<dyn Resource>> {
    REGISTRY.read().expect("resource registry").iter().find(|(known, _)| known == key).map(|(_, resource)| resource.clone())
}

pub fn keys() -> Vec<String> {
    REGISTRY.read().expect("resource registry").iter().map(|(key, _)| key.clone()).collect()
}

/// The key of the resource of $model's table that owns it.
pub fn key_of_table(table: &str) -> Option<String> {
    let registry = REGISTRY.read().expect("resource registry");
    let owners: Vec<&String> = registry.iter().filter(|(_, resource)| resource.owns_model() && resource.model().table == table).map(|(key, _)| key).collect();
    (owners.len() == 1).then(|| owners[0].clone())
}

/// The resources whose model is $class (the first one claims relation forms and owns relations).
pub fn claims_of(class: &str) -> Vec<(String, Arc<dyn Resource>)> {
    REGISTRY.read().expect("resource registry").iter().filter(|(_, resource)| resource.owns_model() && resource.model().class == class).cloned().collect()
}

/// Pages served by resources: Inertia page → (key, kind).
static PAGES: LazyLock<RwLock<HashMap<String, (String, &'static str)>>> = LazyLock::new(Default::default);

pub(crate) fn remember_page(page: String, key: String, kind: &'static str) {
    PAGES.write().expect("pages").insert(page, (key, kind));
}

pub fn page_owner(page: &str) -> Option<(String, &'static str)> {
    PAGES.read().expect("pages").get(page).cloned()
}
