//! The resource engine (PHP `Noerd\Resources`): a record type described once
//! by its YAMLs, its table and a small Rust type, offered on every channel —
//! the screens, the REST API — through one gateway.

pub mod call;
pub mod definition;
pub mod field;
pub mod gateway;
pub mod layout;
pub mod model;

use std::sync::{Arc, LazyLock, RwLock};

use indexmap::IndexMap;
use laravel::db::{self, Builder, col};
use serde_json::{Map, Value, json};

pub use call::{Call, ResourceContext};
pub use definition::{Definition, Operation};
pub use field::Field;
pub use model::{Cast, Guarded, ModelSpec, Relation, RelationKind};

pub type BoxFuture<'a, T> = crate::shell::BoxFuture<'a, T>;
pub type Record = Map<String, Value>;

/// Why the engine refused a call.
#[derive(Debug)]
pub enum ResourceError {
    /// The input is invalid: the messages by field, in order.
    Validation(IndexMap<String, Vec<String>>),
    /// The resource refuses (a deletion blocker, a rule of its own): HTTP 422 with the reason.
    Refused(String),
    /// The record changed since it was read: HTTP 409.
    Conflict(String),
    NotFound,
    /// The call names what the resource lacks: a field, an action, a lookup (PHP `InvalidArgumentException`).
    Unknown(String),
    Forbidden(String),
    Other(laravel::Error),
}

impl From<laravel::Error> for ResourceError {
    fn from(error: laravel::Error) -> Self {
        Self::Other(error)
    }
}

impl ResourceError {
    pub fn field(field: &str, message: impl Into<String>) -> Self {
        let mut errors = IndexMap::new();
        errors.insert(field.to_owned(), vec![message.into()]);
        Self::Validation(errors)
    }

    pub fn status(&self) -> u16 {
        match self {
            Self::Validation(_) | Self::Refused(_) | Self::Unknown(_) => 422,
            Self::Conflict(_) => 409,
            Self::NotFound => 404,
            Self::Forbidden(_) => 403,
            Self::Other(error) => error.status().as_u16(),
        }
    }

    /// The error as a laravel error, for answers that need one.
    pub fn into_laravel(self) -> laravel::Error {
        match self {
            Self::Other(error) => error,
            Self::Validation(errors) => crate::error(422, errors.values().flatten().next().cloned().unwrap_or_default()),
            Self::Refused(message) | Self::Unknown(message) => crate::error(422, message),
            Self::Conflict(message) => crate::error(409, message),
            Self::NotFound => crate::error(404, "Not Found"),
            Self::Forbidden(message) => crate::error(403, message),
        }
    }
}

pub type Result<T> = std::result::Result<T, ResourceError>;

/// A record type: its key, its table and what it does beyond reading and writing its columns.
///
/// Every hook has the behaviour of PHP's `ModelResource`; a resource overrides what it does differently.
pub trait Resource: Send + Sync + 'static {
    /// `noerd_language`: snake case of the PHP class without `Resource`.
    fn key(&self) -> &'static str;

    fn model(&self) -> ModelSpec;

    /// The list YAML (`noerd::setup-languages-list`), `None` without one.
    fn list_yaml(&self) -> Option<&'static str>;

    fn detail_yaml(&self) -> Option<&'static str>;

    /// What the class declares of its contract (PHP `contract()`).
    fn contract(&self) -> Value {
        json!({})
    }

    fn owns_model(&self) -> bool {
        true
    }

    /// The columns of an unowned related model a list may show, by relation (PHP `relatedColumns()`).
    fn related_columns(&self) -> Vec<(&'static str, Vec<&'static str>)> {
        Vec::new()
    }

    fn defaults<'a>(&'a self, _call: &'a Call, _given: &'a Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async { Ok(Record::new()) })
    }

    /// The list YAML as the resource shapes it for the request (PHP `listLayout()`).
    fn list_layout<'a>(&'a self, _call: &'a Call, config: Value, _query: &'a Map<String, Value>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move { Ok(config) })
    }

    /// The form YAML as the resource shapes it for the request (PHP `detailLayout()`).
    fn detail_layout<'a>(&'a self, _call: &'a Call, layout: Value, _query: &'a Map<String, Value>, _model_id: Option<&'a str>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move { Ok(layout) })
    }

    fn list_props<'a>(&'a self, _call: &'a Call, _query: &'a Map<String, Value>) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async { Ok(Map::new()) })
    }

    fn detail_props<'a>(&'a self, _call: &'a Call, _record: Option<&'a Record>, _query: &'a Map<String, Value>, _read_only: bool) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async { Ok(Map::new()) })
    }

    /// The query every read starts from: the table, narrowed to the tenant.
    fn new_query(&self, call: &Call) -> Builder {
        call.model.query(Some(call.tenant_id()))
    }

    fn apply_filters(&self, call: &Call, mut query: Builder, filters: &Map<String, Value>) -> Builder {
        for filter in call.list_filters() {
            if let Some(value) = filters.get(&filter.name).filter(|value| !value.is_null()) {
                query = query.filter(col(call.model.qualify(&filter.name)).eq(scalar_value(value)));
            }
        }
        query
    }

    fn apply_search(&self, call: &Call, query: Builder, search: &str, columns: &[String], _filters: &Map<String, Value>) -> Builder {
        if columns.is_empty() {
            return query;
        }
        query.filter(call.search_condition(search, columns))
    }

    fn order(&self, call: &Call, query: Builder, sort: Option<&str>, direction: &str) -> Builder {
        match sort.filter(|sort| call.resource_sort_columns().iter().any(|column| column == sort)) {
            Some(sort) => {
                let column = call.model.qualify(sort);
                let ordered = if direction == "desc" { query.order_by(col(column).desc()) } else { query.order_by(col(column).asc()) };
                ordered.order_by(col(call.model.qualify("id")).asc())
            }
            None => query.order_by(col(call.model.qualify("id")).desc()),
        }
    }

    fn find_record<'a>(&'a self, call: &'a Call, identifier: &'a Map<String, Value>) -> BoxFuture<'a, Result<Option<Record>>> {
        Box::pin(async move {
            let id = identifier.get("id").and_then(|id| crate::format::numeric(id)).map_or(0, |id| id as i64);
            let query = self.new_query(call).filter(col(call.model.qualify("id")).eq(id)).select([format!("{}.*", call.model.table)]);
            Ok(crate::table::first(&query).await?.map(|row| call.model.read(row)))
        })
    }

    /// The value of $field of $record (PHP `currentValue()`).
    /// Fields the read shape leaves out entirely (PHP `values()` dropping write-only keys).
    fn hidden_values(&self) -> &'static [&'static str] {
        &[]
    }

    /// Load what `current_value` reads beyond the row into $records (PHP `eagerLoads()`), before they are read.
    fn load<'a>(&'a self, _call: &'a Call, _records: &'a mut [Record]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }

    fn current_value(&self, _call: &Call, record: &Record, field: &str) -> Value {
        crate::link::data_get(&Value::Object(record.clone()), field).cloned().unwrap_or(Value::Null)
    }

    fn perform_create<'a>(&'a self, call: &'a Call, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move { Ok(gateway::insert(call, data).await?) })
    }

    fn perform_update<'a>(&'a self, call: &'a Call, record: Record, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move { Ok(gateway::update_row(call, &record, data).await?) })
    }

    fn perform_delete<'a>(&'a self, call: &'a Call, record: &'a Record) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            gateway::delete_row(call, record).await?;
            Ok(())
        })
    }

    /// Whether the person may run $operation at all (PHP `permittedFor()`); `None` keeps the rule of every resource:
    /// the screen's access rule and the object permission of the model.
    fn permitted_for<'a>(&'a self, _call: &'a Call, _operation: Operation) -> BoxFuture<'a, laravel::Result<Option<bool>>> {
        Box::pin(async { Ok(None) })
    }

    /// Why $record cannot be deleted (PHP `deletionBlocker()`).
    fn deletion_blocker<'a>(&'a self, _call: &'a Call, _record: &'a Record) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }

    /// The steps beyond reading and writing a record (PHP `actions()`); a screen offers those its YAML names.
    fn actions(&self) -> Vec<ResourceAction> {
        Vec::new()
    }

    /// The read-only questions of the resource (PHP `lookups()`).
    /// Run the action $action (PHP `Step::handle()`), on $record when it needs one.
    fn run_action<'a>(&'a self, _call: &'a Call, _action: &'a str, _record: Option<&'a Record>, _step: &'a Step<'a>) -> BoxFuture<'a, Result<StepAnswer>> {
        Box::pin(async { Err(ResourceError::NotFound) })
    }

    /// Why the step $action cannot run now on $record, `None` while it can (PHP `Step::unavailable()`).
    fn unavailable<'a>(&'a self, _call: &'a Call, _action: &'a str, _record: Option<&'a Record>) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }

    /// The start values of the dialog of $action on top of its YAML defaults (PHP `Step::defaults()`); $arguments
    /// is the query it was opened with, never trusted as input.
    fn dialog_defaults<'a>(&'a self, _call: &'a Call, _action: &'a str, _record: Option<&'a Record>, _arguments: &'a Map<String, Value>) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async { Ok(Record::new()) })
    }

    fn lookups(&self) -> Vec<ResourceLookup> {
        Vec::new()
    }

    /// The fields whose change fills others in (PHP `reactions()`).
    fn reactions(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// What follows from a change of $field: the new values (PHP `reactions()[$field]`).
    fn react<'a>(&'a self, _call: &'a Call, _field: &'a str, values: Record, _record: Option<&'a Record>) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move { Ok(values) })
    }
}

/// A step of a resource (PHP `ResourceAction`).
#[derive(Clone, Debug)]
pub struct ResourceAction {
    pub name: &'static str,
    pub label: &'static str,
    /// What the step does, for machine clients (PHP `Step::description()`).
    pub description: &'static str,
    pub confirm: Option<&'static str>,
    pub needs_record: bool,
    /// The dialog whose form asks the step's input.
    pub dialog: Option<&'static str>,
    /// Whether a list offers it for the ticked records (it runs once per record).
    pub bulk: bool,
    pub permission: Operation,
    pub channels: &'static [&'static str],
}

impl ResourceAction {
    pub fn opens_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn runs_on(&self, channel: &str) -> bool {
        self.channels.is_empty() || self.channels.contains(&channel)
    }
}

/// What a step tells the person (PHP `Answer`): a message, the page to go on to.
#[derive(Clone, Debug, Default)]
pub struct StepAnswer {
    /// The text, or the translation key `counts` fill in (`{0} None.|{1} One.|[2,*] :count.`).
    pub message: Option<String>,
    pub url: Option<String>,
    /// Summed up over the records of a bulk run; the first is `:count`.
    pub counts: Vec<(String, i64)>,
    /// Facts for a machine client.
    pub data: Map<String, Value>,
    /// `{label, value, secret?}` rows the screen shows once.
    pub lines: Vec<Value>,
    /// The dialog that follows, offered only while the person may run it.
    pub then: Option<DialogCall>,
}

/// The dialog a step goes on to (PHP `DialogCall`): of the resource $resource, on the record $id or none.
#[derive(Clone, Debug, Default)]
pub struct DialogCall {
    pub resource: String,
    pub dialog: String,
    pub id: Option<String>,
    pub arguments: Map<String, Value>,
}

/// What a step may reach beyond its call: the sign-in, the request and the validated input of its dialog.
pub struct Step<'a> {
    pub auth: &'a laravel::auth::Auth<crate::models::NoerdUser>,
    pub request: &'a laravel::http::Request,
    pub input: &'a Map<String, Value>,
}

/// A read-only question of a resource (PHP `ResourceLookup`).
#[derive(Clone, Debug)]
pub struct ResourceLookup {
    pub name: &'static str,
    pub needs_record: bool,
    pub permission: Operation,
}

/// A JSON value as a bound query value.
pub fn scalar_value(value: &Value) -> laravel::db::Value<'_> {
    match value {
        Value::Bool(flag) => (*flag).into(),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => integer.into(),
            None => number.as_f64().unwrap_or_default().into(),
        },
        Value::String(text) => text.clone().into(),
        Value::Null => Option::<String>::None.into(),
        other => other.to_string().into(),
    }
}

static REGISTRY: LazyLock<RwLock<Vec<Arc<dyn Resource>>>> = LazyLock::new(Default::default);

/// Register a resource; its key names it once per installation.
pub fn register(resource: impl Resource) {
    let mut registry = REGISTRY.write().expect("resources");
    assert!(!registry.iter().any(|known| known.key() == resource.key()), "The resource [{}] is registered twice.", resource.key());
    registry.push(Arc::new(resource));
}

pub fn get(key: &str) -> Option<Arc<dyn Resource>> {
    REGISTRY.read().expect("resources").iter().find(|resource| resource.key() == key).cloned()
}

pub fn has(key: &str) -> bool {
    get(key).is_some()
}

pub fn all() -> Vec<Arc<dyn Resource>> {
    REGISTRY.read().expect("resources").clone()
}

/// The resource that owns the model class $class (PHP `ResourceRegistry::claimsOf()[0]`).
pub fn owner_of_class(class: &str) -> Option<Arc<dyn Resource>> {
    all().into_iter().find(|resource| resource.owns_model() && resource.model().class == class)
}

/// The key of the one resource that owns the table $table (PHP `TableFields::definitionOf()`).
pub fn owner_of_table(table: &str) -> Option<&'static str> {
    let owners: Vec<&'static str> = all().iter().filter(|resource| resource.owns_model() && resource.model().table == table).map(|resource| resource.key()).collect();
    (owners.len() == 1).then(|| owners[0])
}

/// The resource registered with a plural (`customers`) — the REST API's path segment.
pub fn by_plural(plural: &str) -> Option<Arc<dyn Resource>> {
    all().into_iter().find(|resource| {
        let declared = resource.contract();
        let own = declared.get("plural").and_then(Value::as_str).map(str::to_owned);
        own.unwrap_or_else(|| crate::app_configs::naming::plural(resource.key())) == plural
    })
}

/// Rows of `$table` by id (a relation's targets).
pub async fn rows_by_id(table: &str, ids: &[i64], tenant_id: Option<i64>) -> laravel::Result<Vec<Record>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut query = db::table(table.to_owned()).filter(col("id").is_in(ids.to_vec()));
    if let Some(tenant_id) = tenant_id {
        query = query.filter(col("tenant_id").eq(tenant_id));
    }
    crate::table::rows(&query).await
}
