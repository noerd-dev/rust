//! One call of a resource on a channel (PHP `ResourceCall` + `ResourceContext`):
//! the resource with its contract, its table and the person calling, and
//! everything the gateway and the presenters ask of them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use laravel::db::{self, Condition, col};
use serde_json::{Map, Value, json};

use super::definition::{self, Declared, Definition, Operation};
use super::field::{Field, flagged_paths};
use super::layout::{self, ResourceLayout, ResourceList};
use super::model::{Column, ModelSpec, RelationKind};
use super::{Resource, ResourceError, Result};
use crate::app_configs::{access::ScreenAccess, channels, loader, naming};
use crate::ctx::Ctx;

pub const SCREEN: &str = "screen";
pub const API: &str = "api";
pub const MCP: &str = "mcp";
pub const AGENT: &str = "agent";

/// Who calls on which channel (PHP `ResourceContext`).
#[derive(Clone)]
pub struct ResourceContext {
    pub ctx: Ctx,
    pub tenant_id: i64,
    pub channel: &'static str,
    /// The form the call writes with, when it is not the resource's own.
    pub layout: Option<Value>,
    /// The list the call reads with, when it is not the resource's own (a screen list).
    pub list: Option<Value>,
}

impl ResourceContext {
    pub fn screen(ctx: &Ctx) -> Self {
        Self { ctx: ctx.clone(), tenant_id: ctx.tenant_id().unwrap_or_default(), channel: SCREEN, layout: None, list: None }
    }

    /// PHP `ResourceContext::screenList()`.
    pub fn screen_list(ctx: &Ctx, list: Value) -> Self {
        Self { layout: Some(json!({})), list: Some(list), ..Self::screen(ctx) }
    }

    pub fn api(ctx: &Ctx) -> Self {
        Self { channel: API, ..Self::screen(ctx) }
    }

    pub fn with_layout(mut self, layout: Value) -> Self {
        self.layout = Some(layout);
        self
    }
}

/// A field of a related record a list may show (`customer.name`).
#[derive(Clone, Debug)]
struct RelationField {
    relation: String,
    field: Field,
}

pub struct Call {
    pub resource: Arc<dyn Resource>,
    pub definition: Definition,
    pub model: ModelSpec,
    pub columns: Vec<Column>,
    pub context: ResourceContext,
    fields: Vec<Field>,
    relation_fields: Vec<RelationField>,
    /// Whether the reader may read the owner resource of a relation.
    readable_relations: HashMap<String, bool>,
    permissions: Mutex<HashMap<String, bool>>,
    lists: Mutex<HashMap<String, ResourceList>>,
    /// What a write tells the person instead of the standard message (PHP `Resource::answer()`).
    answer: Mutex<Option<String>>,
}

/// The fields of a resource's contract with the columns of its table (PHP `ResourceDefinition::fields()`).
pub async fn contract_fields(resource: &dyn Resource, definition: &Definition, model: &ModelSpec, columns: &[Column]) -> laravel::Result<Vec<Field>> {
    let mut specs = match &definition.declared {
        Some(declared) => declared.clone(),
        None => {
            let mut references = Vec::new();
            for (column, table) in super::model::foreign_keys(&model.table).await? {
                if let Some(owner) = super::owner_of_table(&table) {
                    references.push((column, owner.to_owned()));
                }
            }
            let mut specs = definition::table_specs(definition, model, columns, &references);
            let (detail, lists) = definition::screens_of(resource.list_yaml(), resource.detail_yaml());
            for (name, spec) in definition::screen_specs(&detail, &lists, columns) {
                specs.insert(name, spec);
            }
            specs
        }
    };

    let timestamps = model.timestamp_columns();
    for (name, spec) in specs.iter_mut() {
        if (!definition.writes() || timestamps.contains(&name.as_str()))
            && let Some(spec) = spec.as_object_mut()
        {
            spec.remove("createOnly");
            spec.insert("readOnly".into(), json!(true));
        }
    }

    Field::all_from(&specs).map_err(|message| crate::error(500, message))
}

pub fn declared_of(resource: &dyn Resource, model: &ModelSpec) -> definition::Declared<'static> {
    let basename = model.class.rsplit('\\').next().unwrap_or_default().to_owned();
    Declared { key: resource.key(), model_basename: Box::leak(basename.into_boxed_str()), list_yaml: resource.list_yaml(), detail_yaml: resource.detail_yaml(), contract: resource.contract() }
}

impl Call {
    /// Tell the person $message after the write (PHP `Resource::answer()`).
    pub fn answer(&self, message: impl Into<String>) {
        *self.answer.lock().expect("answer") = Some(message.into());
    }

    /// The message a write left, taken once.
    pub fn take_answer(&self) -> Option<String> {
        self.answer.lock().expect("answer").take()
    }

    pub async fn new(resource: Arc<dyn Resource>, context: ResourceContext) -> laravel::Result<Self> {
        let model = resource.model();
        let definition = definition::build(&declared_of(&*resource, &model)).map_err(|message| crate::error(500, message))?;
        let columns = super::model::columns(&model.table).await?;
        let fields = contract_fields(&*resource, &definition, &model, &columns).await?;

        let mut relation_fields = Vec::new();
        let mut readable_relations = HashMap::new();
        let related_columns = resource.related_columns();
        for relation in model.relations.iter().filter(|relation| relation.kind != RelationKind::HasMany) {
            let owner = super::owner_of_class(&relation.class);
            match &owner {
                Some(owner) => {
                    let owner_model = owner.model();
                    let owner_definition = definition::build(&declared_of(&**owner, &owner_model)).map_err(|message| crate::error(500, message))?;
                    let owner_columns = super::model::columns(&owner_model.table).await?;
                    relation_fields.push(RelationField { relation: relation.name.clone(), field: Field::integer("id") });
                    for field in contract_fields(&**owner, &owner_definition, &owner_model, &owner_columns).await? {
                        if field.kind != "object" {
                            relation_fields.push(RelationField { relation: relation.name.clone(), field });
                        }
                    }
                    let readable = match &context.ctx.user {
                        Some(_) => {
                            let rule = access_rule(owner.list_yaml(), owner.detail_yaml(), false);
                            crate::screen_access::verdict(&context.ctx, rule.as_ref(), Some(context.tenant_id)).await?.allowed()
                                && object_gate(&context, Operation::Get, &owner_model.class).await?
                        }
                        None => false,
                    };
                    readable_relations.insert(relation.name.clone(), readable);
                }
                None => {
                    let mut allowed: Vec<&str> = related_columns.iter().filter(|(name, _)| *name == relation.name).flat_map(|(_, columns)| columns.iter().copied()).collect();
                    if relation.class.ends_with("\\NoerdUser") || relation.class.ends_with("\\NoerdTenant") {
                        allowed.push("name");
                    }
                    relation_fields.push(RelationField { relation: relation.name.clone(), field: Field::integer("id") });
                    let related = super::model::columns(&relation.table).await?;
                    let spec_model = ModelSpec::plain(&relation.class, &relation.table);
                    for column in related.iter().filter(|column| allowed.contains(&column.name.as_str()) && !relation.hidden.contains(&column.name)) {
                        let spec = definition::column_spec(&spec_model, column, None);
                        if let Ok(field) = Field::from_spec(&column.name, &Value::Object(spec), "") {
                            relation_fields.push(RelationField { relation: relation.name.clone(), field });
                        }
                    }
                    readable_relations.insert(relation.name.clone(), true);
                }
            }
        }

        Ok(Self {
            resource,
            definition,
            model,
            columns,
            context,
            fields,
            relation_fields,
            readable_relations,
            permissions: Mutex::new(HashMap::new()),
            lists: Mutex::new(HashMap::new()),
            answer: Mutex::new(None),
        })
    }

    pub async fn of(key: &str, context: ResourceContext) -> laravel::Result<Self> {
        let resource = super::get(key).ok_or_else(|| crate::error(404, format!("No resource [{key}] is registered.")))?;
        Self::new(resource, context).await
    }

    pub fn key(&self) -> &'static str {
        self.resource.key()
    }

    pub fn tenant_id(&self) -> i64 {
        self.context.tenant_id
    }

    pub fn ctx(&self) -> &Ctx {
        &self.context.ctx
    }

    pub fn t(&self, key: &str) -> String {
        self.context.ctx.t(key)
    }

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    pub fn has_column(&self, column: &str) -> bool {
        self.columns.iter().any(|candidate| candidate.name == column)
    }

    /// PHP `ResourceCall::declaredFields()` (no extensions in this core).
    pub fn declared_fields(&self) -> &[Field] {
        &self.fields
    }

    pub fn declared_paths(&self) -> Vec<String> {
        let mut paths = vec!["id".to_owned(), "version".to_owned()];
        for field in &self.fields {
            paths.push(field.name.clone());
            if field.kind == "object" {
                paths.extend(field.children.iter().map(|child| format!("{}.{}", field.name, child.name)));
            }
        }
        if self.model.custom_attributes {
            paths.push("custom_attributes".to_owned());
        }
        let mut unique = Vec::new();
        for path in paths {
            if !unique.contains(&path) {
                unique.push(path);
            }
        }
        unique
    }

    /// PHP `ResourceGateway::declares()`: a declared path, a custom attribute or a readable relation column.
    pub fn declares(&self, path: &str) -> bool {
        let declared = self.declared_paths();
        if declared.iter().any(|known| known == path) {
            return true;
        }
        if path.starts_with("custom_attributes.") && declared.iter().any(|known| known == "custom_attributes") {
            return true;
        }
        let prefix = format!("{path}.");
        if declared.iter().any(|known| known.starts_with(&prefix)) {
            return true;
        }
        // The keys of a map are whatever the schema stored with the record says.
        if self.fields.iter().any(|field| field.kind == "map" && path.starts_with(&format!("{}.", field.name))) {
            return true;
        }
        self.relation_field(path).is_some()
    }

    pub fn list_filters(&self) -> Vec<Field> {
        let mut filters: Vec<Field> = self.fields.iter().filter(|field| field.filterable).map(|field| field.clone().nullable()).collect();
        filters.extend(self.definition.filter_fields());
        filters
    }

    pub fn default_search_columns(&self) -> Vec<String> {
        self.fields
            .iter()
            .filter(|field| matches!(&*field.kind, "string" | "enum") && !field.write_only && !field.name.starts_with("custom_attributes.") && self.has_column(&field.name))
            .map(|field| field.name.clone())
            .collect()
    }

    /// PHP `Resource::sortColumns()`.
    pub fn resource_sort_columns(&self) -> Vec<String> {
        match &self.definition.sort {
            Some(sort) => sort.clone(),
            None => flagged_paths(&self.fields, |field| field.sortable && !field.write_only),
        }
    }

    /// PHP `ResourceCall::sortColumns()`: the sortable columns of a list view.
    pub fn sort_columns(&self, view: Option<&str>) -> Result<Vec<String>> {
        let list = self.list(view)?;
        Ok(self.resource_sort_columns().into_iter().filter(|column| list.sorts_by(column)).collect())
    }

    pub fn list_filters_of(&self, view: Option<&str>) -> Result<Vec<Field>> {
        let list = self.list(view)?;
        Ok(self.list_filters().into_iter().filter(|field| list.filters_by(&field.name)).collect())
    }

    /// PHP `ResourceCall::columnFilterTypes()`.
    pub fn column_filter_types(&self) -> Map<String, Value> {
        let mut types = Map::new();
        for field in &self.fields {
            if field.write_only {
                continue;
            }
            if field.name.starts_with("custom_attributes.") || self.has_column(&field.name) {
                types.insert(field.name.clone(), json!(field.filter_type()));
            }
        }
        types
    }

    /// The field of a relation column (`customer.name`), `None` for no such column (PHP `relationField()`).
    pub fn relation_field(&self, path: &str) -> Option<Field> {
        if !path.contains('.') || path.starts_with("custom_attributes.") {
            return None;
        }
        let (relation, column) = path.split_once('.')?;
        if column.contains('.') {
            return None;
        }
        self.relation_fields.iter().find(|entry| entry.relation == relation && entry.field.name == column).map(|entry| entry.field.clone())
    }

    /// `(relation, column)` of a relation path (PHP `relationColumnOf()`).
    pub fn relation_column_of(&self, path: &str) -> Option<(String, String)> {
        self.relation_field(path)?;
        path.split_once('.').map(|(relation, column)| (relation.to_owned(), column.to_owned()))
    }

    pub fn may_read_relation(&self, path: &str) -> bool {
        let Some(field) = self.relation_field(path) else {
            return false;
        };
        if field.write_only {
            return false;
        }
        let relation = path.split_once('.').map(|(relation, _)| relation).unwrap_or_default();
        self.readable_relations.get(relation).copied().unwrap_or(false)
    }

    /// The relation paths among $names (PHP `relationPaths()`).
    pub fn relation_paths(&self, names: &[String]) -> Vec<String> {
        let mut paths = Vec::new();
        for name in names {
            if self.relation_column_of(name).is_some() && !paths.contains(name) {
                paths.push(name.clone());
            }
        }
        paths
    }

    pub fn may_filter_by(&self, path: &str, view: Option<&str>) -> Result<bool> {
        if !self.list(view)?.shown.iter().any(|shown| shown == path) {
            return Ok(false);
        }
        Ok(self.column_filter_types().contains_key(path) || self.may_read_relation(path))
    }

    /// The views of the resource's list: key and title (PHP `ResourceListResolver::views()`).
    pub fn views(&self) -> Vec<(String, String)> {
        let Some(component) = self.resource.list_yaml() else {
            return Vec::new();
        };
        list_views(component, self.context.channel).into_iter().map(|view| (view.key, view.title)).collect()
    }

    pub fn default_view(views: &[(String, String)]) -> String {
        if views.is_empty() || views.iter().any(|(key, _)| key == layout::DEFAULT_VIEW) {
            layout::DEFAULT_VIEW.to_owned()
        } else {
            views[0].0.clone()
        }
    }

    /// The YAML of a list view (PHP `ResourceListResolver::config()`); `None` without a list.
    pub fn list_config(&self, view: Option<&str>) -> Result<Option<Value>> {
        if let Some(list) = &self.context.list {
            return Ok(Some(list.clone()));
        }
        let view = view.filter(|view| !view.is_empty()).unwrap_or(layout::DEFAULT_VIEW);
        let Some(component) = self.resource.list_yaml() else {
            return if view == layout::DEFAULT_VIEW { Ok(None) } else { Err(self.unknown_view(view)) };
        };
        let views = self.views();
        let view = if view == layout::DEFAULT_VIEW { Self::default_view(&views) } else { view.to_owned() };
        if !views.iter().any(|(key, _)| *key == view) {
            return if view != layout::DEFAULT_VIEW { Err(self.unknown_view(&view)) } else { Ok(None) };
        }
        let name = if view == layout::DEFAULT_VIEW { component.to_owned() } else { format!("{component}--{view}") };
        Ok(Some(loader::list_config(&name, self.context.channel, None)))
    }

    fn unknown_view(&self, view: &str) -> ResourceError {
        ResourceError::field("view", self.context.ctx.t_with("The list has no view :view.", &[("view", view.to_owned())]))
    }

    /// PHP `ResourceCall::list()`.
    pub fn list(&self, view: Option<&str>) -> Result<ResourceList> {
        let key = view.filter(|view| !view.is_empty()).unwrap_or(layout::DEFAULT_VIEW).to_owned();
        if let Some(list) = self.lists.lock().expect("lists").get(&key) {
            return Ok(list.clone());
        }
        let list = self.resolve_list(view, &key)?;
        self.lists.lock().expect("lists").insert(key, list.clone());
        Ok(list)
    }

    fn resolve_list(&self, view: Option<&str>, key: &str) -> Result<ResourceList> {
        let config = self.list_config(view)?.unwrap_or_else(|| json!({}));
        let key = if view.is_none_or(str::is_empty) {
            if self.context.list.is_some() { key.to_owned() } else { Self::default_view(&self.views()) }
        } else {
            key.to_owned()
        };
        let restricted: Vec<String> = config.get("searchableColumns").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        let listed: Vec<String> = config.get("columns").and_then(Value::as_array).into_iter().flatten().filter_map(|column| column.get("field").and_then(Value::as_str)).map(str::to_owned).collect();
        let search = if restricted.is_empty() {
            let mut search = self.default_search_columns();
            for path in self.relation_paths(&listed) {
                if self.relation_field(&path).is_some_and(|field| matches!(&*field.kind, "string" | "enum")) && self.may_read_relation(&path) {
                    search.push(path);
                }
            }
            search
        } else {
            let stored = self.column_filter_types();
            restricted.into_iter().filter(|path| stored.contains_key(path) || self.may_read_relation(path)).collect()
        };
        let (default_sort, default_direction) = layout::sorting_of(&config, None);

        Ok(ResourceList {
            search_columns: search,
            view: key,
            shown: listed,
            filters: layout::filters_of(&config),
            scopes: layout::scopes(&config),
            actions: layout::list_actions(&config),
            default_sort,
            default_direction,
            required_scopes: layout::required_scopes(&config),
            lookups: layout::lookups(&config),
            group: layout::ListGroup::of(&config),
            reorder: config.get("reorder").and_then(Value::as_str).map(str::to_owned),
        })
    }

    /// The form YAML of the resource on the call's channel (PHP `StaticConfigHelper::getComponentFields()`).
    pub fn detail_config(&self) -> Value {
        match self.resource.detail_yaml() {
            Some(component) => detail_config(component, self.context.channel),
            None => json!({}),
        }
    }

    /// PHP `ResourceCall::layout()`.
    pub fn layout(&self, state: &Value) -> ResourceLayout {
        let config = self.context.layout.clone().unwrap_or_else(|| self.detail_config());
        let locale = self.context.ctx.locale.clone();
        ResourceLayout::of_form(&config, state, &|key| crate::i18n::translate(&locale, key))
    }

    /// The columns of relations a form may write (no relation forms in this core).
    pub fn writable_relation_columns(&self, _layout: &ResourceLayout) -> Vec<(String, Vec<Field>)> {
        Vec::new()
    }

    /// PHP `ResourceCall::inputFields()`.
    pub fn input_fields(&self, layout: &ResourceLayout, record_exists: bool, creating: bool) -> Vec<Field> {
        let creating = creating && !record_exists;
        let mut fields: Vec<Field> = self.fields.iter().filter(|field| layout.offers(&field.name, creating)).cloned().collect();
        let mut declared: Vec<String> = Vec::new();
        for field in &fields {
            declared.extend(field.validation_rules(true, "").into_keys());
        }
        if !self.model.custom_attributes {
            return fields;
        }
        for (name, layout_field) in &layout.custom_attribute_fields {
            if declared.contains(name) {
                continue;
            }
            let rules: Vec<String> = crate::resources::gateway::field_rules(layout_field, &[], &Value::Null).into_iter().filter(|rule| rule != "required" && rule != "nullable").collect();
            fields.push(Field::mixed(name).with_rules(rules));
        }
        fields
    }

    /// The names of the steps the call's screens offer (PHP `ResourceCall::screenActions()`).
    pub fn screen_actions(&self) -> Vec<String> {
        let mut names = self.layout(&Value::Null).actions;
        names.extend(quick_menu_actions(self.key(), self.context.channel));
        if self.context.list.is_some() {
            if let Ok(list) = self.list(None) {
                names.extend(list.actions);
            }
        } else {
            for view in self.view_keys() {
                if let Ok(list) = self.list(Some(&view)) {
                    names.extend(list.actions);
                }
            }
        }
        unique(names)
    }

    pub fn screen_lookups(&self) -> Vec<String> {
        let mut names = self.layout(&Value::Null).lookups;
        if self.context.list.is_some() {
            if let Ok(list) = self.list(None) {
                names.extend(list.lookups);
            }
        } else {
            for view in self.view_keys() {
                if let Ok(list) = self.list(Some(&view)) {
                    names.extend(list.lookups);
                }
            }
        }
        unique(names)
    }

    pub fn view_keys(&self) -> Vec<String> {
        let views: Vec<String> = self.views().into_iter().map(|(key, _)| key).collect();
        if views.is_empty() { vec![layout::DEFAULT_VIEW.to_owned()] } else { views }
    }

    /// PHP `ResourceCall::actions()`.
    pub fn actions(&self) -> Vec<super::ResourceAction> {
        let offered = self.screen_actions();
        let channel = self.context.channel;
        self.resource
            .actions()
            .into_iter()
            .filter(|action| offered.iter().any(|name| name == action.name) && action.runs_on(channel))
            .filter(|action| action.dialog.is_none_or(|dialog| loader::opens_on("dialog", dialog, channel, None) != Some(false)))
            .collect()
    }

    pub fn lookups(&self) -> Vec<super::ResourceLookup> {
        let offered = self.screen_lookups();
        self.resource.lookups().into_iter().filter(|lookup| offered.iter().any(|name| name == lookup.name)).collect()
    }

    /// PHP `DetailPresenter::offeredLookups()`.
    pub async fn offered_lookups(&self, of_record: bool) -> laravel::Result<Vec<String>> {
        let mut offered = Vec::new();
        for lookup in self.lookups() {
            if lookup.needs_record == of_record && self.permitted_for(lookup.permission).await? {
                offered.push(lookup.name.to_owned());
            }
        }
        Ok(offered)
    }

    /// The rule of the resource's screens (PHP `ScreenAccessService::resourceRuleOf()`).
    pub fn access_rule(&self, list: bool) -> Option<ScreenAccess> {
        access_rule(self.resource.list_yaml(), self.resource.detail_yaml(), list)
    }

    pub fn opens_channel(&self, channel: &str) -> bool {
        channel == SCREEN || self.definition.channels.iter().any(|known| known == channel)
    }

    /// PHP `Resource::allowsAccess()`.
    pub async fn allows_access(&self, operation: Option<Operation>) -> laravel::Result<bool> {
        let cache = format!("access:{operation:?}");
        if let Some(known) = self.permissions.lock().expect("permissions").get(&cache) {
            return Ok(*known);
        }
        let allowed = match operation {
            Some(operation) => self.verdict(operation == Operation::List).await?,
            None => self.verdict(true).await? || self.verdict(false).await?,
        };
        self.permissions.lock().expect("permissions").insert(cache, allowed);
        Ok(allowed)
    }

    async fn verdict(&self, list: bool) -> laravel::Result<bool> {
        Ok(crate::screen_access::verdict(&self.context.ctx, self.access_rule(list).as_ref(), Some(self.tenant_id())).await?.allowed())
    }

    /// PHP `Resource::reachableBy()`.
    pub async fn reaches(&self, operation: Option<Operation>) -> laravel::Result<bool> {
        Ok(self.opens_channel(self.context.channel) && self.allows_access(operation).await?)
    }

    /// The object permission of the model (PHP `Operation::permittedAs()`).
    pub async fn object_permitted(&self, operation: Operation) -> laravel::Result<bool> {
        let cache = format!("object:{operation:?}");
        if let Some(known) = self.permissions.lock().expect("permissions").get(&cache) {
            return Ok(*known);
        }
        let allowed = object_gate(&self.context, operation, &self.model.class).await?;
        self.permissions.lock().expect("permissions").insert(cache, allowed);
        Ok(allowed)
    }

    /// PHP `Resource::permittedFor()`.
    pub async fn permitted_for(&self, operation: Operation) -> laravel::Result<bool> {
        if let Some(permitted) = self.resource.permitted_for(self, operation).await? {
            return Ok(permitted);
        }
        Ok(self.context.ctx.user.is_some() && self.allows_access(Some(operation)).await? && self.object_permitted(operation).await?)
    }

    /// PHP `ResourceCall::permits()`.
    pub async fn permits(&self, operation: Operation) -> laravel::Result<bool> {
        Ok(self.reaches(Some(operation)).await? && self.permitted_for(operation).await?)
    }

    /// PHP `DetailPresenter::offers()`.
    pub async fn offers(&self, operation: Operation) -> laravel::Result<bool> {
        Ok(self.definition.operations.contains(&operation) && self.permitted_for(operation).await?)
    }

    /// The search over $columns: any of them contains $search (PHP `searchColumnsMatch()`).
    pub fn search_condition(&self, search: &str, columns: &[String]) -> Condition {
        let mut conditions = Vec::new();
        let mut related: Vec<(String, Vec<String>)> = Vec::new();
        for column in columns {
            match self.relation_column_of(column) {
                None => conditions.push(crate::column_filter::apply_like_contains(&self.qualified_path(column), search)),
                Some((relation, field)) => match related.iter_mut().find(|(name, _)| *name == relation) {
                    Some((_, fields)) => fields.push(field),
                    None => related.push((relation, vec![field])),
                },
            }
        }
        for (relation, fields) in related {
            if let Some(query) = self.related_query(&relation) {
                let any = db::any(fields.iter().map(|field| crate::column_filter::apply_like_contains(&format!("{}.{field}", self.related_table(&relation)), search)));
                conditions.push(db::exists(query.filter(any)));
            }
        }
        db::any(conditions)
    }

    /// `table.column`, a JSON path as `table.column->key`.
    pub fn qualified_path(&self, path: &str) -> String {
        match path.split_once('.') {
            Some((column, rest)) => format!("{}->{}", self.model.qualify(column), rest.replace('.', "->")),
            None => self.model.qualify(path),
        }
    }

    pub fn related_table(&self, relation: &str) -> String {
        self.model.relation_named(relation).map(|relation| relation.table.clone()).unwrap_or_default()
    }

    /// The correlated query of the related rows of a relation (Eloquent `whereHas`).
    pub fn related_query(&self, relation: &str) -> Option<db::Builder> {
        let relation = self.model.relation_named(relation)?;
        let mut query = match relation.kind {
            RelationKind::BelongsTo => crate::column_filter::related(&relation.table, &self.model.qualify(&relation.foreign_key), &format!("{}.id", relation.table)),
            RelationKind::HasOne | RelationKind::HasMany => crate::column_filter::related(&relation.table, &self.model.qualify("id"), &format!("{}.{}", relation.table, relation.foreign_key)),
        };
        if relation.tenant_scoped {
            query = query.filter(col(format!("{}.tenant_id", relation.table)).eq(self.tenant_id()));
        }
        Some(query)
    }
}

/// The object gate $operation asks for the model class $class.
pub async fn object_gate(context: &ResourceContext, operation: Operation, class: &str) -> laravel::Result<bool> {
    let Some(user) = &context.ctx.user else {
        return Ok(false);
    };
    let actor = crate::access::Actor { id: user.id, super_admin: user.super_admin };
    crate::access::object(&actor, context.tenant_id, operation.ability(), class).await
}

/// The rule of a resource's screens: its list's for a list, its form's otherwise, the other when one is missing.
pub fn access_rule(list_yaml: Option<&str>, detail_yaml: Option<&str>, list: bool) -> Option<ScreenAccess> {
    let screen = crate::routes::Screen {
        kind: if list { crate::routes::ScreenKind::List } else { crate::routes::ScreenKind::Detail },
        page: String::new(),
        resource: Some(String::new()),
        list_yaml: list_yaml.map(str::to_owned),
        detail_yaml: detail_yaml.map(str::to_owned),
        component: None,
        base: None,
    };
    crate::screen_access::resource_rule(&screen, list)
}

/// A view of a list (PHP `StaticConfigHelper::getListViews()`).
#[derive(Clone, Debug)]
pub struct ListView {
    pub key: String,
    pub app: String,
    pub title: String,
}

pub fn list_views(component: &str, channel: &str) -> Vec<ListView> {
    let app = naming::owner_app(component).unwrap_or_default().to_lowercase();
    let mut views = Vec::new();
    for (key, path) in loader::list_files(component, Some(&app), None) {
        if !loader::counts_on(&path, channel) {
            continue;
        }
        let title = match loader::parse_file(&path) {
            Ok(config) => config.get("title").map(crate::routes::scalar).unwrap_or_else(|| key.clone()),
            Err(_) if key == layout::DEFAULT_VIEW => key.clone(),
            Err(_) => continue,
        };
        views.push(ListView { key, app: app.clone(), title });
    }
    views
}

/// The form YAML of $component on $channel, unsafe field names dropped, the system theme on the screen
/// (PHP `StaticConfigHelper::getComponentFields()`).
pub fn detail_config(component: &str, channel: &str) -> Value {
    let mut config = loader::detail_config(component, channel, None);
    if let Some(fields) = config.get("fields").and_then(Value::as_array) {
        let fields = layout::without_unsafe_names(fields);
        config["fields"] = Value::Array(fields);
    }
    if channel == SCREEN && let Some(map) = config.as_object_mut() {
        map.insert("theme".into(), json!(crate::theme::FALLBACK));
    }
    config
}

/// Whether a channel opens a YAML at all.
pub fn channel_opens(config: &Value, channel: &str) -> bool {
    channels::known(config).contains(&channel)
}

/// The steps the quick-menu buttons run on records of $resource on $channel (PHP `QuickMenuConfig::actionsOf()`).
pub fn quick_menu_actions(resource: &str, channel: &str) -> Vec<String> {
    let mut names = Vec::new();
    for button in crate::shell::quick_menu_buttons() {
        for action in button.get("actions").and_then(Value::as_array).into_iter().flatten() {
            if !action.is_object() || action.get("resource").and_then(Value::as_str) != Some(resource) {
                continue;
            }
            let opens = if action.get("channels").is_some() { channels::entry_opens(action, channel) } else { channel != AGENT };
            if let Some(name) = layout::step_name(action).filter(|_| opens) {
                names.push(name.to_owned());
            }
        }
    }
    unique(names)
}

fn unique(names: Vec<String>) -> Vec<String> {
    let mut unique = Vec::new();
    for name in names {
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique
}
