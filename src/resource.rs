//! A resource: the records behind a list and a detail screen.

use std::future::Future;
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::screens::{BoxFuture, Cx};

/// What a list asks a resource for.
#[derive(Clone, Debug)]
pub struct ListQuery {
    pub tenant_id: Option<i64>,
    pub search: String,
    pub sort_field: String,
    pub sort_asc: bool,
    pub page: u64,
    pub per_page: u64,
    /// The active column filters: column → filter text (`=value`, `text`).
    pub column_filters: Map<String, Value>,
    /// Constraints the list was opened with (`customerId` of an address list).
    pub relations: Map<String, Value>,
    /// The header filters: column → selected value (`listFilters`).
    pub filters: Map<String, Value>,
    /// The signed-in user asking.
    pub actor: Option<i64>,
    /// The language the list is read in (`en`, `de`).
    pub locale: String,
}

/// One page of records, each as its column values.
pub struct ListPage {
    pub rows: Vec<Map<String, Value>>,
    pub total: u64,
}

/// The outcome of saving a record: its id, or the messages per field
/// (`detailData.email`).
pub enum Saved {
    Stored(i64),
    Invalid(Map<String, Value>),
}

pub trait Resource: Send + Sync + 'static {
    /// The columns a list may sort and filter by.
    fn columns(&self) -> Vec<&'static str>;

    fn list(&self, query: ListQuery) -> impl Future<Output = laravel::Result<ListPage>> + Send;

    /// The `detailData` of the record $id of the tenant.
    fn find(&self, tenant_id: Option<i64>, id: i64) -> impl Future<Output = laravel::Result<Option<Map<String, Value>>>> + Send;

    /// The `detailData` of a new record.
    fn blank(&self, cx: &Cx) -> Map<String, Value>;

    fn save(&self, cx: &mut Cx, id: Option<i64>, data: Map<String, Value>) -> impl Future<Output = laravel::Result<Saved>> + Send;

    /// Delete the record; `Some(reason)` when the domain refuses.
    fn delete(&self, tenant_id: Option<i64>, id: i64) -> impl Future<Output = laravel::Result<Option<String>>> + Send;

    /// The list column type of $field when a list does not name one (`number`, `bool`, `date`).
    fn column_type(&self, field: &str) -> Option<&'static str> {
        let _ = field;
        None
    }

    /// The columns a list header may filter by: stored ones, not computed values.
    fn filter_columns(&self) -> Vec<&'static str> {
        self.columns()
    }
}

pub trait AnyResource: Send + Sync {
    fn columns(&self) -> Vec<&'static str>;
    fn list(&self, query: ListQuery) -> BoxFuture<'_, laravel::Result<ListPage>>;
    fn find(&self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'_, laravel::Result<Option<Map<String, Value>>>>;
    fn blank(&self, cx: &Cx) -> Map<String, Value>;
    fn save<'a>(&'a self, cx: &'a mut Cx, id: Option<i64>, data: Map<String, Value>) -> BoxFuture<'a, laravel::Result<Saved>>;
    fn delete(&self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'_, laravel::Result<Option<String>>>;
    fn column_type(&self, field: &str) -> Option<&'static str>;
    fn filter_columns(&self) -> Vec<&'static str>;
}

impl<R: Resource> AnyResource for R {
    fn columns(&self) -> Vec<&'static str> {
        Resource::columns(self)
    }

    fn list(&self, query: ListQuery) -> BoxFuture<'_, laravel::Result<ListPage>> {
        Box::pin(Resource::list(self, query))
    }

    fn find(&self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'_, laravel::Result<Option<Map<String, Value>>>> {
        Box::pin(Resource::find(self, tenant_id, id))
    }

    fn blank(&self, cx: &Cx) -> Map<String, Value> {
        Resource::blank(self, cx)
    }

    fn save<'a>(&'a self, cx: &'a mut Cx, id: Option<i64>, data: Map<String, Value>) -> BoxFuture<'a, laravel::Result<Saved>> {
        Box::pin(Resource::save(self, cx, id, data))
    }

    fn delete(&self, tenant_id: Option<i64>, id: i64) -> BoxFuture<'_, laravel::Result<Option<String>>> {
        Box::pin(Resource::delete(self, tenant_id, id))
    }

    fn column_type(&self, field: &str) -> Option<&'static str> {
        Resource::column_type(self, field)
    }

    fn filter_columns(&self) -> Vec<&'static str> {
        Resource::filter_columns(self)
    }
}

pub type SharedResource = Arc<dyn AnyResource>;

/// The columns of $query's search and column filters that a resource allows,
/// as query-builder conditions: a resource's `list` applies them.
pub fn search_condition(columns: &[&'static str], query: &ListQuery, searchable: &[&'static str]) -> Option<laravel::db::Condition> {
    use laravel::db::col;

    let mut conditions = Vec::new();

    let term = query.search.trim();
    if !term.is_empty() {
        let any: Vec<laravel::db::Condition> = searchable.iter().map(|column| col(*column).contains(term)).collect();
        conditions.push(laravel::db::any(any));
    }

    for (column, filter) in &query.column_filters {
        let Some(column) = columns.iter().find(|allowed| **allowed == column.as_str()) else {
            continue;
        };
        let text = crate::screens::scalar_string(filter);
        let text = text.trim();

        if text.is_empty() {
            continue;
        }

        conditions.push(match text.strip_prefix('=') {
            Some(exact) => col(*column).eq(exact.to_owned()),
            None => col(*column).contains(text),
        });
    }

    (!conditions.is_empty()).then(|| laravel::db::all(conditions))
}
