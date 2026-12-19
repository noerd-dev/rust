//! The dialogs of a resource (PHP `Dialog`, `Answer`, `DialogController`, `DialogPage`, `StepRunner`, `DialogInput`,
//! `DialogFields`): a step that asks its input in a form first, for one record or the ticked rows of a list.

use indexmap::IndexMap;
use laravel::auth::Auth;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response};
use laravel::inertia::{self, Inertia, Props};
use serde_json::{Map, Value, json};

use crate::app_configs::loader;
use crate::ctx::Ctx;
use crate::models::NoerdUser;
use crate::presenters::{detail, list};
use crate::resources::call::{Call, ResourceContext, SCREEN};
use crate::resources::layout::{self, ResourceLayout};
use crate::resources::{self, DialogCall, Field, Record, ResourceAction, ResourceError, Result, Step, StepAnswer, gateway};
use crate::routes;
use crate::screens::{self, BULK_LIMIT, DELETE_SELECTED};

/// The session key of an answer the page shows once (PHP `RecordAnswer::SESSION`).
pub const ANSWER: &str = "noerd.record-answer";

/// The session key of the previous dialog's answer, shown above the next form (PHP `DialogPage::PREVIOUS`).
pub const PREVIOUS: &str = "noerd.dialog-previous";

/// The Inertia page of every dialog (PHP `DialogController::PAGE`).
pub const PAGE: &str = "noerd/Dialog";

/// The type of a field by its YAML type, when its field type binds nothing (PHP `DialogFields::TYPES`).
const TYPES: [(&str, &str); 17] = [
    ("text", "string"),
    ("textarea", "string"),
    ("richText", "string"),
    ("markdown", "string"),
    ("phone", "string"),
    ("password", "string"),
    ("email", "string"),
    ("time", "string"),
    ("file", "string"),
    ("color", "string"),
    ("checkbox", "boolean"),
    ("toggle", "boolean"),
    ("number", "number"),
    ("currency", "number"),
    ("date", "date"),
    ("datetime", "datetime"),
    ("map", "map"),
];

/// Laravel's `MessageSelector::choose()`: the part of `{0} None|{1} One|[2,*] :count` for $number.
pub fn choose(line: &str, number: i64, locale: &str) -> String {
    let segments: Vec<&str> = line.split('|').collect();
    for part in &segments {
        if let Some(value) = extract(part, number) {
            return value.trim().to_owned();
        }
    }
    let stripped: Vec<String> = segments.iter().map(|part| strip_condition(part).to_owned()).collect();
    let index = plural_index(locale, number);
    if stripped.len() == 1 || index >= stripped.len() {
        return stripped[0].clone();
    }
    stripped[index].clone()
}

fn condition_of(part: &str) -> Option<(&str, &str)> {
    let open = part.chars().next().filter(|first| *first == '{' || *first == '[')?;
    let rest = &part[open.len_utf8()..];
    let end = rest.find(['}', ']'])?;
    let condition = &rest[..end];
    if condition.contains(['[', '{']) {
        return None;
    }
    Some((condition, &rest[end + 1..]))
}

fn extract(part: &str, number: i64) -> Option<String> {
    let (condition, value) = condition_of(part)?;
    let matches = match condition.split_once(',') {
        Some((from, to)) => {
            let bound = |text: &str| text.trim().parse::<f64>().unwrap_or(0.0);
            let number = number as f64;
            if to == "*" {
                number >= bound(from)
            } else if from == "*" {
                number <= bound(to)
            } else {
                number >= bound(from) && number <= bound(to)
            }
        }
        None => condition.trim().parse::<f64>().is_ok_and(|exact| exact == number as f64),
    };
    matches.then(|| value.to_owned())
}

fn strip_condition(part: &str) -> &str {
    condition_of(part).map_or(part, |(_, value)| value)
}

/// Laravel's `MessageSelector::getPluralIndex()` for the languages noerd speaks.
fn plural_index(locale: &str, number: i64) -> usize {
    match locale.split(['-', '_']).next().unwrap_or("en") {
        "fr" | "pt" => usize::from(number > 1),
        _ => usize::from(number != 1),
    }
}

/// What a screen says after a step ran once or for several records (PHP `Answer::textOf()`).
pub fn answer_text(ctx: &Ctx, answers: &[StepAnswer]) -> Option<String> {
    let mut messages: Vec<&str> = Vec::new();
    for message in answers.iter().filter_map(|answer| answer.message.as_deref()).filter(|message| !message.is_empty()) {
        if !messages.contains(&message) {
            messages.push(message);
        }
    }
    if messages.is_empty() {
        return None;
    }
    if messages.len() > 1 {
        return Some(ctx.t_with("Done for :count records.", &[("count", answers.len().to_string())]));
    }
    let mut counts: Vec<(String, i64)> = Vec::new();
    for answer in answers {
        for (name, count) in &answer.counts {
            match counts.iter_mut().find(|(known, _)| known == name) {
                Some((_, sum)) => *sum += count,
                None => counts.push((name.clone(), *count)),
            }
        }
    }
    let text = ctx.t(messages[0]);
    if counts.is_empty() {
        return Some(text);
    }
    let count = counts.iter().find(|(name, _)| name == "count").or(counts.first()).map_or(0, |(_, count)| *count);
    let mut replacements: Vec<(&str, String)> = vec![("count", count.to_string())];
    replacements.extend(counts.iter().filter(|(name, _)| name != "count").map(|(name, value)| (name.as_str(), value.to_string())));
    let chosen = if text.contains('|') { choose(&ctx.t(&text), count, &ctx.locale) } else { text };
    Some(crate::i18n::replace(&chosen, &replacements))
}

/// What a machine client reads of an answer (PHP `Answer::toArray()`): empty for a silent step.
pub async fn to_array(ctx: &Ctx, answer: &StepAnswer, context: ResourceContext) -> laravel::Result<Map<String, Value>> {
    let mut answered = answer.data.clone();
    answered.extend(answer.counts.iter().map(|(name, count)| (name.clone(), json!(count))));
    if let Some(message) = answer_text(ctx, std::slice::from_ref(answer)) {
        answered.insert("message".into(), json!(message));
    }
    if !answer.lines.is_empty() {
        answered.insert("lines".into(), json!(answer.lines));
    }
    if let Some(url) = &answer.url {
        answered.insert("url".into(), json!(url));
    }
    if let Some(next) = &answer.then
        && follows(next, context).await?
    {
        answered.insert("then".into(), json!({ "resource": next.resource, "dialog": next.dialog, "id": next.id, "arguments": next.arguments }));
    }
    Ok(answered)
}

/// What a screen shows once, `None` while a message is enough (PHP `Answer::presented()`).
pub fn presented(ctx: &Ctx, answer: &StepAnswer) -> Option<Value> {
    if answer.lines.is_empty() {
        return None;
    }
    Some(json!({ "message": answer_text(ctx, std::slice::from_ref(answer)), "lines": answer.lines, "link": Value::Null }))
}

/// Where a screen goes on to after a step: only an address of this application (PHP `FollowUrl::of()`).
pub fn follow_url(ctx: &Ctx, answers: &[StepAnswer]) -> Option<String> {
    let [answer] = answers else { return None };
    let url = answer.url.as_deref()?;
    if url.starts_with('/') && !url.starts_with("//") && !url.contains('\\') {
        return Some(url.to_owned());
    }
    let relative = ctx.relative(url);
    (relative != url && relative.starts_with('/')).then_some(relative)
}

/// The spec of an input field of a dialog (PHP `DialogFields::spec()`).
fn field_spec(field: &Value, optional: bool) -> Value {
    let kind = field.get("type").and_then(Value::as_str).unwrap_or("text");
    let mut spec = if matches!(kind, "select" | "radio") {
        choice_spec(field)
    } else if kind.ends_with("Relation") {
        relation_spec(kind)
    } else {
        let mut spec = json!({ "type": TYPES.iter().find(|(name, _)| *name == kind).map_or("mixed", |(_, type_name)| type_name) });
        if kind == "email" {
            spec["format"] = json!("email");
        }
        spec
    };
    let map = spec.as_object_mut().expect("spec");
    if !optional && crate::link::truthy(field.get("required")) {
        map.insert("required".into(), json!(true));
        map.remove("nullable");
    } else {
        map.remove("required");
        map.insert("nullable".into(), json!(true));
    }
    let description = field.get("description").or_else(|| field.get("helpText")).and_then(Value::as_str).filter(|text| !text.is_empty());
    if let Some(description) = description
        && !map.contains_key("description")
    {
        map.insert("description".into(), json!(description));
    }
    spec
}

fn choice_spec(field: &Value) -> Value {
    if let Some(picklist) = layout::picklist(field) {
        return if crate::picklists::has(picklist) { json!({ "type": "mixed", "options": picklist }) } else { json!({ "type": "mixed" }) };
    }
    let mut values: Vec<String> = Vec::new();
    if let Some(rows) = layout::option_rows(field) {
        for (_, option) in layout::option_entries(&rows) {
            let value = if option.is_object() { option.get("value").cloned().unwrap_or(Value::Null) } else { option };
            if !matches!(value, Value::Null | Value::Array(_) | Value::Object(_)) {
                let text = routes::scalar(&value);
                if !text.is_empty() && !values.contains(&text) {
                    values.push(text);
                }
            }
        }
    }
    if values.is_empty() { json!({ "type": "mixed" }) } else { json!({ "type": "enum", "values": values }) }
}

fn relation_spec(kind: &str) -> Value {
    let owner = crate::relation_fields::get(kind).and_then(|relation| relation.model_class.clone()).and_then(|class| resources::owner_of_class(&class));
    match owner {
        Some(owner) => json!({ "type": "reference", "resource": owner.key() }),
        None => json!({ "type": "mixed" }),
    }
}

/// The input fields of a dialog YAML, whatever their conditions (PHP `DialogFields::of()`).
pub fn fields_of(config: &Value, optional: bool) -> Vec<Field> {
    let fields = config.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut specs: IndexMap<String, Value> = IndexMap::new();
    layout::walk(&fields, &mut |field| {
        let Some(name) = layout::field_name(field) else { return };
        if layout::is_computed(field) || crate::link::truthy(field.get("readOnly")) || specs.contains_key(name) {
            return;
        }
        specs.insert(name.to_owned(), field_spec(field, optional));
    });
    specs.into_iter().filter_map(|(name, spec)| Field::from_spec(&name, &spec, "").ok()).collect()
}

/// The dialog YAML of $dialog on the call's channel, with a list of fields (PHP `StaticConfigHelper::getDialogFields()`).
pub fn config(dialog: &str, channel: &str) -> Value {
    let mut config = loader::dialog_config(dialog, channel, None);
    if !config.is_object() {
        config = json!({});
    }
    if !config.get("fields").is_some_and(Value::is_array) {
        config["fields"] = json!([]);
    }
    config
}

/// The validated input of a dialog (PHP `DialogInput::validated()`): a field the dialog starts with a value for may
/// be left out, never emptied.
pub async fn validated(call: &Call, dialog: &str, starts: &Map<String, Value>, data: &Map<String, Value>) -> Result<Map<String, Value>> {
    let config = config(dialog, call.context.channel);
    let mut state = starts.clone();
    for (key, value) in data {
        state.insert(key.clone(), value.clone());
    }
    let locale = call.context.ctx.locale.clone();
    let form = ResourceLayout::of_form(&config, &Value::Object(state), &|key| crate::i18n::translate(&locale, key));

    let fields = fields_of(&config, true);
    let mut rules: IndexMap<String, Vec<String>> = IndexMap::new();
    for field in &fields {
        for (name, field_rules) in field.validation_rules(true, "") {
            rules.entry(name).or_insert(field_rules);
        }
        if let Some(target) = &field.reference {
            rules.get_mut(&field.name).expect("rule").push(format!("noerd_reference:{target}"));
        }
        if let Some(options) = &field.options_name {
            rules.get_mut(&field.name).expect("rule").push(format!("noerd_options:{options}"));
        }
    }
    let layout_fields = config.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    layout::walk(&layout_fields, &mut |layout_field| {
        let Some(entry) = layout::field_name(layout_field).and_then(|name| rules.get_mut(name)) else { return };
        for rule in gateway::field_rules(layout_field, &[], &Value::Null) {
            if rule != "required" && rule != "nullable" && !entry.contains(&rule) {
                entry.push(rule);
            }
        }
    });
    for name in &form.required {
        if form.is_readonly(name) {
            continue;
        }
        let Some(entry) = rules.get_mut(name) else { continue };
        let required: Vec<String> = entry.iter().map(|rule| if rule == "nullable" { "required".to_owned() } else { rule.clone() }).collect();
        let started = crate::link::data_get(&Value::Object(starts.clone()), name).is_some_and(|value| !blank(value));
        *entry = if started && !required.iter().any(|rule| rule == "sometimes") { [vec!["sometimes".to_owned()], required].concat() } else { required };
    }

    let data = match gateway::clean(Value::Object(data.clone())) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    gateway::validate_checked(call, &data, &rules, &Map::new()).await
}

/// PHP `blank()`.
fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// What a dialog starts with: $values, the YAML defaults, then the resource's own (PHP `StepRunner::starts()`).
pub async fn starts(call: &Call, action: &ResourceAction, record: Option<&Record>, values: Map<String, Value>, arguments: &Map<String, Value>) -> Result<Map<String, Value>> {
    let Some(dialog) = action.dialog else {
        return Ok(Map::new());
    };
    let mut starts = values;
    let fields = config(dialog, call.context.channel).get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    starts.extend(layout::defaults(&fields));
    starts.extend(call.resource.dialog_defaults(call, action.name, record, arguments).await?);
    Ok(starts)
}

/// Run an action or a dialog the same way on every channel: available, validated, in one transaction (PHP
/// `StepRunner::run()`).
pub async fn run(call: &Call, action: &ResourceAction, record: Option<&Record>, starts: &Map<String, Value>, data: &Map<String, Value>, auth: &Auth<NoerdUser>, request: &Request) -> Result<StepAnswer> {
    if let Some(reason) = call.resource.unavailable(call, action.name, record).await? {
        return Err(ResourceError::Refused(reason));
    }
    let input = match action.dialog {
        Some(dialog) => validated(call, dialog, starts, data).await?,
        None => Map::new(),
    };
    let step = Step { auth, request, input: &input };
    gateway::in_transaction(async || call.resource.run_action(call, action.name, record, &step).await).await
}

/// Whether the person may run $action (PHP `Resource::permitsAction()` + `ResourceContext::mayPerform()`).
pub async fn permits(call: &Call, action: &ResourceAction) -> laravel::Result<bool> {
    Ok(call.reaches(Some(action.permission)).await? && call.permitted_for(action.permission).await?)
}

/// Run the step $action of the call on the record $id (PHP `ResourceGateway::act()`).
pub async fn act(call: &Call, action: &ResourceAction, id: Option<&str>, data: &Map<String, Value>, auth: &Auth<NoerdUser>, request: &Request) -> Result<StepAnswer> {
    if !permits(call, action).await? {
        return Err(ResourceError::Forbidden(call.t("This action is unauthorized.")));
    }
    let record = match (action.needs_record, id) {
        (true, Some(id)) => Some(gateway::find(call, &gateway::id_identifier(id)).await?),
        (true, None) => return Err(ResourceError::NotFound),
        (false, _) => None,
    };
    let values = match &record {
        Some(record) if action.opens_dialog() => gateway::values(call, record, &[]),
        _ => Map::new(),
    };
    let starts = starts(call, action, record.as_ref(), values, &Map::new()).await?;
    run(call, action, record.as_ref(), &starts, data, auth, request).await
}

/// Whether the person may run the dialog that follows, on the channel of $context (PHP `ResourceGateway::followUp()`).
async fn follows(next: &DialogCall, context: ResourceContext) -> laravel::Result<bool> {
    if !resources::has(&next.resource) {
        return Ok(false);
    }
    let call = Call::of(&next.resource, context).await?;
    let Some(offered) = call.actions().into_iter().rfind(|action| action.name == next.dialog) else {
        return Ok(false);
    };
    Ok(offered.opens_dialog() && offered.needs_record == next.id.is_some() && permits(&call, &offered).await?)
}

/// The address of the dialog that follows (PHP `DialogPage::thenUrl()`).
async fn then_url(ctx: &Ctx, answer: &StepAnswer) -> laravel::Result<Option<(String, String)>> {
    let Some(next) = &answer.then else { return Ok(None) };
    if !follows(next, ResourceContext::screen(ctx)).await? {
        return Ok(None);
    }
    let Some(base) = crate::custom_pages::resource_base(&next.resource) else {
        return Ok(None);
    };
    let mut arguments = next.arguments.clone();
    arguments.insert("dialog".into(), json!(next.dialog));
    let url = match &next.id {
        Some(id) => {
            arguments.insert("modelId".into(), json!(id));
            crate::link::url(&format!("{base}.dialog"), &arguments)
        }
        None => crate::link::url(&format!("{base}.type-dialog"), &arguments),
    };
    Ok(url.map(|url| (next.dialog.clone(), url)))
}

/// Whether a list of the resource offers $action for the ticked rows (PHP `ListPresenter::offersBulkAction()`).
pub async fn offers_bulk_action(call: &Call, action: &str, query: &Map<String, Value>) -> Result<bool> {
    let list_call = Call::of(call.key(), ResourceContext::screen(call.ctx())).await?;
    for view in list_call.view_keys() {
        let config = list::config(&list_call, &view, query).await?;
        if action == DELETE_SELECTED {
            if layout::offers_bulk_delete(&config) {
                return Ok(true);
            }
            continue;
        }
        if config.get("bulkActions").and_then(Value::as_array).into_iter().flatten().any(|entry| layout::step_name(entry) == Some(action)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The request on a dialog route of a resource.
struct Visit {
    ctx: Ctx,
    call: Call,
    action: ResourceAction,
    model_id: Option<String>,
    request: Request,
}

impl Visit {
    fn data(&self) -> bool {
        crate::frame::active(&self.request) || self.ctx.expects_data || self.request.wants_json()
    }

    fn abort(&self, status: u16) -> Response {
        screens::status_answer(&self.ctx, status, "", self.data())
    }

    fn name(&self) -> String {
        format!("{}-{}", self.ctx.route.clone().unwrap_or_default().replace('.', "-"), self.action.name)
    }

    fn layout(&self) -> Value {
        config(self.action.dialog.unwrap_or_default(), SCREEN)
    }

    /// The URI the request was sent to, its query as the client wrote it (PHP `Request::getRequestUri()`).
    fn uri(&self) -> String {
        crate::middleware::request_uri(&self.request)
    }

    /// The query it was opened with, without the ticked ids.
    fn arguments(&self) -> Map<String, Value> {
        let mut arguments = self.ctx.query.clone();
        arguments.remove("ids");
        arguments
    }

    /// Where a dialog opened as a browser page goes once it is done: the form of its record, else the list (PHP
    /// `DialogController::leaveUrl()`).
    fn leave_url(&self) -> Option<String> {
        let route = self.ctx.route.as_deref()?;
        let route = route.strip_suffix(".store").unwrap_or(route);
        let base = route.strip_suffix(".type-dialog").or_else(|| route.strip_suffix(".dialog")).unwrap_or(route);
        let of_record = self.model_id.as_ref().and_then(|id| {
            let arguments = Map::from_iter([("modelId".to_owned(), json!(id))]);
            ["edit", "show"].iter().map(|page| format!("{base}.{page}")).filter(|name| routes::has(name)).find_map(|name| crate::link::url(&name, &arguments))
        });
        of_record.or_else(|| crate::link::url(&format!("{base}.index"), &Map::new()))
    }

    fn refusal(&self, inertia: &Inertia, error: ResourceError) -> Response {
        let data = self.data();
        match error {
            ResourceError::Validation(errors) => crate::frame::invalid(&self.ctx, inertia, data, errors),
            ResourceError::Refused(message) | ResourceError::Unknown(message) => refused(inertia, message, false, data),
            ResourceError::Conflict(message) => refused(inertia, message, true, data),
            ResourceError::NotFound => screens::status_answer(&self.ctx, 404, "Not Found", data),
            ResourceError::Forbidden(message) => screens::status_answer(&self.ctx, 403, &message, data),
            ResourceError::Other(error) => error.into_response(),
        }
    }
}

fn refused(inertia: &Inertia, message: String, conflict: bool, data: bool) -> Response {
    if data {
        let status = if conflict { laravel::http::StatusCode::CONFLICT } else { laravel::http::StatusCode::UNPROCESSABLE_ENTITY };
        return (status, Json(json!({ "message": message, "conflict": conflict }))).into_response();
    }
    inertia.flash("error", message);
    Redirect::back().into_response()
}

/// PHP `DialogController::dialogOf()` + `DialogPage::offered()`: the dialog as offered to the person.
async fn enter(request: Request) -> std::result::Result<Visit, Response> {
    let (ctx, screen, request) = screens::enter(request).await?;
    if !crate::screen_access::opens_on_screen(&screen) {
        return Err(screens::errors_page(&ctx, 404));
    }
    let data = crate::frame::active(&request) || ctx.expects_data || request.wants_json();
    let fail = |ctx: &Ctx, status: u16| screens::status_answer(ctx, status, "", data);
    let Some(resource) = screen.resource.as_deref().and_then(resources::get) else {
        return Err(fail(&ctx, 404));
    };
    let name = request.route("dialog").unwrap_or_default().to_owned();
    if !resource.actions().iter().any(|action| action.name == name && action.opens_dialog()) {
        return Err(fail(&ctx, 404));
    }
    let call = Call::of(resource.key(), ResourceContext::screen(&ctx)).await.map_err(IntoResponse::into_response)?;
    let Some(action) = call.actions().into_iter().find(|action| action.name == name) else {
        return Err(fail(&ctx, 404));
    };
    if !permits(&call, &action).await.map_err(IntoResponse::into_response)? {
        return Err(fail(&ctx, 403));
    }
    let model_id = request.route("modelId").map(str::to_owned);
    Ok(Visit { ctx, call, action, model_id, request })
}

/// The digit-only ids among $sent and the query's `id` (PHP `DialogController::ids()`).
fn ids(sent: Option<&Value>, id: Option<&Value>) -> Vec<String> {
    let mut candidates: Vec<Value> = match sent {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(map)) => map.values().cloned().collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(other) => vec![other.clone()],
    };
    candidates.push(id.cloned().unwrap_or(Value::Null));
    let mut ids: Vec<String> = Vec::new();
    for candidate in candidates {
        if matches!(candidate, Value::Null | Value::Array(_) | Value::Object(_)) {
            continue;
        }
        let text = routes::scalar(&candidate);
        if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) && !ids.contains(&text) {
            ids.push(text);
        }
    }
    ids
}

/// `GET {uri}[/{modelId}]/dialogs/{dialog}` (PHP `DialogController::show()` + `DialogPage::show()`).
pub async fn show(inertia: Inertia, _auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    let visit = match enter(request).await {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    match page(&visit).await {
        Ok(response) => Ok(response),
        Err(error) => Ok(visit.refusal(&inertia, error)),
    }
}

async fn page(visit: &Visit) -> Result<Response> {
    let ctx = &visit.ctx;
    let call = &visit.call;
    let action = &visit.action;
    let ids = match &visit.model_id {
        Some(id) => vec![id.clone()],
        None => ids(ctx.query.get("ids"), ctx.query.get("id")),
    };
    let answer: Option<Value> = ctx.session.pull(ANSWER);
    let previous: Option<Value> = ctx.session.pull(PREVIOUS);
    let mut layout = visit.layout();

    let mut records: Vec<Record> = Vec::new();
    if action.needs_record {
        for id in &ids {
            match gateway::get(call, &gateway::id_identifier(id)).await {
                Ok(record) => records.push(record),
                Err(ResourceError::NotFound) if ids.len() != 1 => {}
                Err(error) => return Err(error),
            }
        }
    }
    let record = if records.len() == 1 { records.first() } else { None };
    if action.needs_record && records.len() > 1 {
        let column = crate::list_filter::title_column(call)?;
        let titles: Vec<String> = records.iter().map(|record| crate::list_filter::record_title(call, record, column.as_ref(), &ctx.locale)).collect();
        push_field(&mut layout, json!({ "type": "notice", "span": 12, "label": ctx.t_with("Selected: :titles", &[("titles", titles.join(", "))]) }), false);
    }

    let unavailable = call.resource.unavailable(call, action.name, record).await?;
    let mut values = match record {
        Some(record) => gateway::shape(call, record).await?,
        None => Map::new(),
    };
    let fields = layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    values.extend(layout::defaults(&fields));
    values.extend(call.resource.dialog_defaults(call, action.name, record, &visit.arguments()).await?);

    if let Some(reason) = &unavailable {
        push_field(&mut layout, json!({ "type": "notice", "tone": "warning", "span": 12, "label": reason }), true);
    }

    let can_save = unavailable.is_none() && (!action.needs_record || !records.is_empty());
    let model_id = record.and_then(|record| record.get("id")).map(routes::scalar);
    let detail = crate::settings::present_form_with(ctx, &visit.name(), layout, values, Some(visit.uri()), can_save, model_id.as_deref(), action.confirm).await?;
    let previous = previous.filter(|previous| previous.get("dialog").and_then(Value::as_str) == Some(action.name)).and_then(|previous| previous.get("presented").cloned());

    let mut props = Props::new();
    props.insert("answer", answer.filter(Value::is_object).unwrap_or(Value::Null));
    props.insert("leave", json!(visit.leave_url()));
    props.insert("previous", previous.unwrap_or(Value::Null));
    props.insert("detail", detail);
    Ok(inertia::render(PAGE, props).into_response())
}

fn push_field(layout: &mut Value, field: Value, first: bool) {
    let mut fields = layout.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    if first {
        fields.insert(0, field);
    } else {
        fields.push(field);
    }
    layout["fields"] = Value::Array(fields);
}

/// `POST {uri}[/{modelId}]/dialogs/{dialog}` (PHP `DialogController::store()` + `DialogPage::store()`): the bulk save
/// runs only while a list of the resource offers the dialog.
pub async fn store(inertia: Inertia, auth: Auth<NoerdUser>, request: Request) -> laravel::Result<Response> {
    let visit = match enter(request).await {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let input = match visit.request.json::<Value>() {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let (ids, strict) = match &visit.model_id {
        Some(id) => (vec![id.clone()], true),
        None => {
            let ids = ids(input.get("ids").or_else(|| visit.ctx.query.get("ids")), visit.ctx.query.get("id"));
            if ids.len() > BULK_LIMIT {
                return Ok(visit.abort(422));
            }
            match offers_bulk_action(&visit.call, visit.action.name, &visit.ctx.query).await {
                Ok(offered) if !ids.is_empty() && !offered => return Ok(visit.abort(403)),
                Err(error) => return Ok(visit.refusal(&inertia, error)),
                _ => {}
            }
            (ids, false)
        }
    };
    match save(&visit, &inertia, &auth, &input, &ids, strict).await {
        Ok(response) => Ok(response),
        Err(error) => Ok(visit.refusal(&inertia, error)),
    }
}

async fn save(visit: &Visit, inertia: &Inertia, auth: &Auth<NoerdUser>, input: &Map<String, Value>, ids: &[String], strict: bool) -> Result<Response> {
    let ctx = &visit.ctx;
    let action = &visit.action;
    let sent = match input.get("record") {
        Some(Value::Object(record)) => Value::Object(record.clone()),
        _ => json!({}),
    };
    let fields = visit.layout().get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut data = Map::new();
    for name in detail::writable_fields(&fields) {
        if let Some(value) = crate::link::data_get(&sent, &name) {
            crate::link::data_set(&mut data, &name, value.clone());
        }
    }
    if action.needs_record && ids.is_empty() {
        return Err(ResourceError::field("id", ctx.t("Choose the record first.")));
    }

    let targets: Vec<Option<&str>> = if action.needs_record { ids.iter().map(|id| Some(id.as_str())).collect() } else { vec![None] };
    let mut answers: Vec<StepAnswer> = Vec::new();
    for id in targets {
        match act(&visit.call, action, id, &data, auth, &visit.request).await {
            Ok(answer) => answers.push(answer),
            Err(ResourceError::NotFound) if !strict => {}
            Err(error) => return Err(error),
        }
    }

    let data_answer = crate::frame::active(&visit.request) || visit.request.wants_json();
    let single = if answers.len() == 1 { answers.first() } else { None };
    if let Some(single) = single
        && let Some((dialog, url)) = then_url(ctx, single).await?
    {
        let presented = presented(ctx, single).unwrap_or_else(|| json!({ "message": answer_text(ctx, answers.as_slice()), "lines": [], "link": Value::Null }));
        ctx.session.flash(PREVIOUS, json!({ "dialog": dialog, "presented": presented }));
        return Ok(go_on(data_answer, &url));
    }
    if let Some(presented) = single.and_then(|single| presented(ctx, single)) {
        ctx.session.flash(ANSWER, presented);
        return Ok(go_on(data_answer, &visit.uri()));
    }
    let message = answer_text(ctx, &answers).unwrap_or_else(|| ctx.t("Done."));
    // A modal closes on its own; a dialog opened as a browser page leaves it, or it would stay on the filled form.
    let target = follow_url(ctx, &answers).or_else(|| if data_answer { None } else { visit.leave_url() });
    Ok(crate::frame::done(inertia, &visit.request, Some(message), target, true))
}

fn go_on(data: bool, url: &str) -> Response {
    if data {
        return Json(json!({ "flash": Value::Null, "redirect": url, "close": false })).into_response();
    }
    Redirect::to(url).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_picks_the_part_of_the_number() {
        let line = "{0} No request was approved.|{1} One request approved.|[2,*] :count requests approved.";
        assert_eq!(choose(line, 0, "en"), "No request was approved.");
        assert_eq!(choose(line, 1, "en"), "One request approved.");
        assert_eq!(choose(line, 7, "de"), ":count requests approved.");
        assert_eq!(choose("apple|apples", 1, "en"), "apple");
        assert_eq!(choose("apple|apples", 3, "en"), "apples");
        assert_eq!(choose("[*,1] few|[2,*] many", 0, "en"), "few");
    }

    #[test]
    fn ids_keep_digits_once() {
        assert_eq!(ids(Some(&json!(["1", 2, "x", "1", "-3"])), Some(&json!("4"))), vec!["1", "2", "4"]);
        assert_eq!(ids(None, None), Vec::<String>::new());
    }
}
