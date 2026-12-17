//! One header filter of a list: its dropdown and the condition it puts on the query (PHP `ListFilter`).

use std::sync::Arc;

use indexmap::IndexMap;
use laravel::db::{Condition, col};
use laravel::time::civil::Date;
use laravel::time::{Span, ToSpan};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::picklists::{self, PicklistCall, php_text};
use crate::resources::{self, Call, ModelSpec, Operation, ResourceContext, ResourceError, gateway, layout};
use crate::shell::BoxFuture;

pub const KIND_PICKLIST: &str = "picklist";
pub const KIND_YEARS: &str = "years";
pub const KIND_RESOURCE: &str = "resource";
pub const KIND_DATE_FROM: &str = "dateFrom";
pub const KIND_DATE_UNTIL: &str = "dateUntil";

pub const KINDS: [&str; 5] = [
    KIND_PICKLIST,
    KIND_YEARS,
    KIND_RESOURCE,
    KIND_DATE_FROM,
    KIND_DATE_UNTIL,
];
pub const DATE_KINDS: [&str; 2] = [KIND_DATE_FROM, KIND_DATE_UNTIL];
pub const DATE_PRESETS: [&str; 7] = [
    "today",
    "this_week",
    "this_month",
    "last_month",
    "this_quarter",
    "last_quarter",
    "this_year",
];

const DATE_PRESET_LABELS: [&str; 7] = [
    "Today",
    "This Week",
    "This Month",
    "Last Month",
    "This Quarter",
    "Last Quarter",
    "This Year",
];

/// The condition of a selection on the table of $model, `None` to leave the query alone.
pub type Apply = Arc<dyn Fn(&ModelSpec, &str) -> Option<Condition> + Send + Sync>;

/// Options built per request from the model the list shows and the parent it is tied to.
pub type OptionsFn =
    Arc<dyn Fn(Ctx, Option<ModelSpec>, Map<String, Value>) -> BoxFuture<'static, laravel::Result<Value>> + Send + Sync>;

#[derive(Clone)]
enum Options {
    /// Rows as written: `value => label` pairs or `{value, label}` rows.
    Fixed(Value),
    DatePresets,
    Picklist(String),
    Years,
    Resource(String),
    Custom(OptionsFn),
}

#[derive(Clone)]
pub struct ListFilter {
    pub label: String,
    pub field: String,
    pub kind: &'static str,
    options: Options,
    default: Option<String>,
    apply: Option<Apply>,
    model: Option<ModelSpec>,
    scope: Map<String, Value>,
    resolved: Option<IndexMap<String, String>>,
}

impl ListFilter {
    fn new(label: &str, field: &str, kind: &'static str, options: Options) -> Self {
        Self {
            label: label.to_owned(),
            field: field.to_owned(),
            kind,
            options,
            default: None,
            apply: None,
            model: None,
            scope: Map::new(),
            resolved: None,
        }
    }

    /// A dropdown of fixed options, `value => label` pairs or detail-YAML option rows.
    pub fn options(label: &str, field: &str, options: Value) -> Self {
        Self::new(label, field, KIND_PICKLIST, Options::Fixed(options))
    }

    /// A dropdown whose options are built when the list renders.
    pub fn options_with(label: &str, field: &str, options: OptionsFn) -> Self {
        Self::new(label, field, KIND_PICKLIST, Options::Custom(options))
    }

    /// The records of a resource the person may list, named by their title.
    pub fn resource(label: &str, field: &str, resource: &str) -> Self {
        Self::new(label, field, KIND_RESOURCE, Options::Resource(resource.to_owned()))
    }

    /// The distinct years a date column holds, newest first.
    pub fn years(label: &str, field: &str) -> Self {
        let column = field.to_owned();
        Self::new(label, field, KIND_YEARS, Options::Years).apply(Arc::new(move |model: &ModelSpec, value: &str| {
            year_condition(&model.qualify(&column), value)
        }))
    }

    pub fn date_from(label: &str, field: &str) -> Self {
        Self::new(label, field, KIND_DATE_FROM, Options::DatePresets)
    }

    pub fn date_until(label: &str, field: &str) -> Self {
        Self::new(label, field, KIND_DATE_UNTIL, Options::DatePresets)
    }

    /// A filter from a list YAML `filters:` entry (PHP `fromArray()`); with $locale its labels are translated.
    pub fn from_array(filter: &Value, model: Option<ModelSpec>, locale: Option<&str>) -> Result<Self, String> {
        let translate =
            |text: &str| locale.map_or_else(|| text.to_owned(), |locale| crate::i18n::translate(locale, text));
        let label = translate(&php_text(filter.get("label").unwrap_or(&Value::Null)));
        let field = php_text(filter.get("field").unwrap_or(&Value::Null));
        let kind = match filter.get("type") {
            None | Some(Value::Null) => KIND_PICKLIST,
            Some(Value::String(kind)) => KINDS
                .into_iter()
                .find(|known| known == kind)
                .ok_or_else(|| unknown_kind(kind, &field))?,
            Some(other) => return Err(unknown_kind(debug_type(other), &field)),
        };

        let mut instance = match kind {
            KIND_DATE_FROM => Self::date_from(&label, &field),
            KIND_DATE_UNTIL => Self::date_until(&label, &field),
            KIND_YEARS => Self::years(&label, &field),
            KIND_RESOURCE => Self::resource(
                &label,
                &field,
                &php_text(filter.get("resource").unwrap_or(&Value::Null)),
            ),
            _ => match layout::picklist(filter) {
                Some(name) => Self::new(&label, &field, KIND_PICKLIST, Options::Picklist(name.to_owned())),
                None => Self::options(
                    &label,
                    &field,
                    translated_rows(layout::option_rows(filter).unwrap_or(json!([])), locale),
                ),
            },
        };
        if model.is_some() {
            instance = instance.for_model(model);
        }
        if let Some(default) = filter.get("default").filter(|default| !default.is_null()) {
            instance = instance.default(Some(php_text(default)));
        }
        Ok(instance)
    }

    /// The value assumed while the filter has no stored selection.
    pub fn default(mut self, value: Option<String>) -> Self {
        self.default = value;
        self
    }

    pub fn default_value(&self) -> Option<&str> {
        self.default.as_deref()
    }

    /// The condition for a virtual column, instead of the equality on the column.
    pub fn apply(mut self, apply: Apply) -> Self {
        self.apply = Some(apply);
        self
    }

    /// The list applies this filter in its own query; it is never written into SQL.
    pub fn manual(self) -> Self {
        self.apply(Arc::new(|_: &ModelSpec, _: &str| None))
    }

    /// The model whose rows the options are built from.
    pub fn for_model(mut self, model: Option<ModelSpec>) -> Self {
        if let Some(model) = model
            && self
                .model
                .as_ref()
                .is_none_or(|known| known.class != model.class || known.table != model.table)
        {
            self.model = Some(model);
            self.resolved = None;
        }
        self
    }

    /// The parent the list is tied to; a picklist is called with it.
    pub fn within(mut self, scope: Map<String, Value>) -> Self {
        if self.scope != scope {
            self.scope = scope;
            self.resolved = None;
        }
        self
    }

    /// The options as `value => label`, built once.
    pub async fn resolved_options(&mut self, ctx: &Ctx) -> laravel::Result<&IndexMap<String, String>> {
        if self.resolved.is_none() {
            let options = self.raw_options(ctx).await?;
            self.resolved = Some(normalize_options(&options));
        }
        Ok(self.resolved.get_or_insert_default())
    }

    async fn raw_options(&self, ctx: &Ctx) -> laravel::Result<Value> {
        match &self.options {
            Options::Fixed(options) => Ok(options.clone()),
            Options::DatePresets => Ok(date_preset_options(&ctx.locale)),
            Options::Picklist(name) => {
                let call = PicklistCall {
                    ctx: ctx.clone(),
                    search: None,
                    scope: self.scope.clone(),
                };
                Ok(Value::Array(picklists::options(name, call).await?.unwrap_or_default()))
            }
            Options::Years => years_of(ctx, self.model.as_ref(), &self.field).await,
            Options::Resource(resource) => resource_options(ctx, resource).await,
            Options::Custom(options) => options(ctx.clone(), self.model.clone(), self.scope.clone()).await,
        }
    }

    /// The condition of the selection $value on the table of $model; a virtual column without `apply()` adds none.
    pub async fn apply_to(&self, model: &ModelSpec, value: &str) -> laravel::Result<Option<Condition>> {
        if let Some(apply) = &self.apply {
            return Ok(apply(model, value));
        }
        if !resources::model::has_column(&model.table, &self.field).await? {
            return Ok(None);
        }
        Ok(self.condition(&model.qualify(&self.field), value))
    }

    fn condition(&self, column: &str, value: &str) -> Option<Condition> {
        match self.kind {
            KIND_DATE_FROM => resolve_date(value).map(|date| col(column).ge(date)),
            KIND_DATE_UNTIL => resolve_date(value).map(|date| col(column).le(date)),
            _ => Some(col(column).eq(value.to_owned())),
        }
    }

    /// `{label, field, type, options}` as the page receives it.
    pub async fn to_array(&mut self, ctx: &Ctx) -> laravel::Result<Value> {
        let options = php_array(self.resolved_options(ctx).await?);
        Ok(json!({"label": self.label, "field": self.field, "type": self.kind, "options": options}))
    }
}

fn unknown_kind(kind: &str, field: &str) -> String {
    format!(
        "Unknown list filter type [{kind}] on field [{field}]. Known types: {}.",
        KINDS.join(", ")
    )
}

/// PHP `get_debug_type()` of a non-string YAML value.
fn debug_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "string",
        Value::Array(_) | Value::Object(_) => "array",
    }
}

fn translated_rows(rows: Value, locale: Option<&str>) -> Value {
    let Some(locale) = locale else {
        return rows;
    };
    let translate = |option: &Value| match option {
        Value::Object(row) => {
            let mut row = row.clone();
            let label = [row.get("label"), row.get("value")]
                .into_iter()
                .flatten()
                .find(|text| !text.is_null())
                .map(php_text)
                .unwrap_or_default();
            row.insert("label".to_owned(), json!(crate::i18n::translate(locale, &label)));
            Value::Object(row)
        }
        Value::Array(_) => option.clone(),
        scalar => json!(crate::i18n::translate(locale, &php_text(scalar))),
    };
    match rows {
        Value::Array(items) => Value::Array(items.iter().map(translate).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, option)| (key.clone(), translate(option)))
                .collect(),
        ),
        other => other,
    }
}

fn date_preset_options(locale: &str) -> Value {
    Value::Object(
        DATE_PRESETS
            .iter()
            .zip(DATE_PRESET_LABELS)
            .map(|(preset, label)| ((*preset).to_owned(), json!(crate::i18n::translate(locale, label))))
            .collect(),
    )
}

/// Both option shapes as `value => label`; an empty value is dropped, the label already means "all".
pub fn normalize_options(options: &Value) -> IndexMap<String, String> {
    let mut normalized = IndexMap::new();
    for (key, option) in layout::option_entries(options) {
        let (value, label) = match &option {
            Value::Object(row) => {
                let value = php_text(row.get("value").unwrap_or(&Value::Null));
                let label = row
                    .get("label")
                    .filter(|label| !label.is_null())
                    .map_or_else(|| value.clone(), php_text);
                (value, label)
            }
            Value::Array(_) => (String::new(), String::new()),
            scalar => (key, php_text(scalar)),
        };
        if !value.is_empty() {
            normalized.insert(value, label);
        }
    }
    normalized
}

/// The JSON PHP writes for the array $options: a list while its keys are 0, 1, 2, …, else an object.
pub fn php_array(options: &IndexMap<String, String>) -> Value {
    if options.keys().enumerate().all(|(index, key)| *key == index.to_string()) {
        return Value::Array(options.values().map(|label| json!(label)).collect());
    }
    Value::Object(options.iter().map(|(key, label)| (key.clone(), json!(label))).collect())
}

/// `YYYY` as the dates of that year.
fn year_condition(column: &str, value: &str) -> Option<Condition> {
    let year = value.strip_suffix('\n').unwrap_or(value);
    if year.len() != 4 || !year.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let next = year.parse::<i64>().ok()? + 1;
    Some(col(column).ge(format!("{year}-01-01")) & col(column).lt(format!("{next}-01-01")))
}

async fn years_of(ctx: &Ctx, model: Option<&ModelSpec>, field: &str) -> laravel::Result<Value> {
    let Some(model) = model else {
        return Ok(json!([]));
    };
    let column = model.qualify(field);
    let years: Vec<Option<i64>> = model
        .query(ctx.tenant_id())
        .filter(col(column.clone()).is_not_null())
        .select([col(column).year().alias("filter_year")])
        .distinct()
        .order_by(col("filter_year").desc())
        .pluck("filter_year")
        .await?;
    Ok(Value::Object(
        years
            .into_iter()
            .flatten()
            .map(|year| (year.to_string(), json!(year.to_string())))
            .collect(),
    ))
}

/// The records of $resource the person may list, by id, named by their title.
async fn resource_options(ctx: &Ctx, resource: &str) -> laravel::Result<Value> {
    if !resources::has(resource) {
        return Ok(json!([]));
    }
    let call = Call::of(resource, ResourceContext::screen(ctx)).await?;
    match gateway::authorize(&call, Operation::List).await {
        Ok(()) => {}
        Err(ResourceError::Forbidden(_)) => return Ok(json!([])),
        Err(error) => return Err(error.into_laravel()),
    }
    let mut input = Map::new();
    input.insert("per_page".to_owned(), json!(gateway::SCREEN_MAX_PER_PAGE));
    let page = gateway::page(&call, &input, None)
        .await
        .map_err(ResourceError::into_laravel)?;
    let title_column = title_column(&call)?;
    let mut options = Map::new();
    for record in &page.rows {
        let id = php_text(record.get("id").unwrap_or(&Value::Null));
        options.insert(
            id,
            json!(record_title(&call, record, title_column.as_ref(), &ctx.locale)),
        );
    }
    Ok(Value::Object(options))
}

const UNTITLED_COLUMN_TYPES: [&str; 10] = [
    "date",
    "datetime",
    "time",
    "currency",
    "number",
    "badge",
    "relationBadge",
    "bool",
    "boolCheck",
    "preview",
];

/// The list column that names a record: `recordTitle: true`, else the first text column (PHP `titleColumn()`).
pub fn title_column(call: &Call) -> laravel::Result<Option<Map<String, Value>>> {
    if call.resource.list_yaml().is_none() {
        return Ok(None);
    }
    let config = call
        .list_config(None)
        .map_err(ResourceError::into_laravel)?
        .unwrap_or_default();
    let columns: Vec<&Map<String, Value>> = config
        .get("columns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect();
    if let Some(marked) = columns.iter().find(|column| {
        column.get("recordTitle") == Some(&Value::Bool(true)) && column.get("field").is_some_and(Value::is_string)
    }) {
        return Ok(Some((*marked).clone()));
    }
    Ok(columns
        .into_iter()
        .find(|column| {
            column
                .get("field")
                .and_then(Value::as_str)
                .is_some_and(|field| !field.is_empty() && field != "action")
                && column.get("show") != Some(&Value::Bool(false))
                && !UNTITLED_COLUMN_TYPES.contains(&column.get("type").and_then(Value::as_str).unwrap_or("text"))
        })
        .cloned())
}

/// PHP `Resource::title()`.
pub fn record_title(
    call: &Call,
    record: &Map<String, Value>,
    column: Option<&Map<String, Value>>,
    language: &str,
) -> String {
    if let Some(column) = column {
        let field = column.get("field").map(php_text).unwrap_or_default();
        let value = call.resource.current_value(call, record, &field);
        let no_titles = |_: &str, _: &Value| None;
        let title = crate::cells::format(
            &value,
            column,
            &crate::cells::Formatting::for_language(language),
            &no_titles,
        );
        let title = title.trim();
        if !title.is_empty() {
            return title.to_owned();
        }
    }
    for attribute in ["name", "title", "label", "number"] {
        if let Some(value) = record
            .get(attribute)
            .filter(|value| !matches!(value, Value::Null | Value::Array(_) | Value::Object(_)))
        {
            let text = php_text(value);
            if !text.is_empty() {
                return text;
            }
        }
    }
    format!("#{}", php_text(record.get("id").unwrap_or(&Value::Null)))
}

/// A date-filter value as a day `Y-m-d`: a relative preset or a picked date.
pub fn resolve_date(value: &str) -> Option<String> {
    resolve_date_with(value, laravel::time::today)
}

/// [`resolve_date`] with today being $today.
pub fn resolve_date_on(value: &str, today: Date) -> Option<String> {
    resolve_date_with(value, || today)
}

fn resolve_date_with(value: &str, today: impl Fn() -> Date) -> Option<String> {
    if value.trim().is_empty() {
        return None;
    }
    let date = match value {
        "today" => today(),
        "this_week" => today()
            .checked_sub(i64::from(today().weekday().to_monday_zero_offset()).days())
            .ok()?,
        "this_month" => today().first_of_month(),
        "last_month" => sub_months(today(), 1)?.first_of_month(),
        "this_quarter" => first_of_quarter(today())?,
        "last_quarter" => first_of_quarter(sub_months(today(), 3)?)?,
        "this_year" => Date::new(today().year(), 1, 1).ok()?,
        _ => parse_date(value, &today)?,
    };
    Some(day(date))
}

fn day(date: Date) -> String {
    date.strftime("%Y-%m-%d").to_string()
}

fn first_of_quarter(date: Date) -> Option<Date> {
    Date::new(date.year(), (date.month() - 1) / 3 * 3 + 1, 1).ok()
}

/// Carbon's `subMonths()`: a day past the end of the target month overflows into the next one (March 31 minus a
/// month is March 3).
fn sub_months(date: Date, months: i32) -> Option<Date> {
    let index = i32::from(date.year()) * 12 + i32::from(date.month()) - 1 - months;
    overflowing(index.div_euclid(12), index.rem_euclid(12) + 1, i32::from(date.day()))
}

/// The day $day of $month, counted on past the month's end as PHP does.
fn overflowing(year: i32, month: i32, day: i32) -> Option<Date> {
    let first = Date::new(i16::try_from(year).ok()?, i8::try_from(month).ok()?, 1).ok()?;
    first.checked_add(Span::new().days(i64::from(day - 1))).ok()
}

/// The dates Carbon reads from a picker or a hand-typed value: `Y-m-d[ time]`, `d.m.Y`, `m/d/Y` and the words
/// `today`, `now`, `tomorrow`, `yesterday`.
fn parse_date(value: &str, today: &dyn Fn() -> Date) -> Option<Date> {
    let text = value.trim();
    match text.to_ascii_lowercase().as_str() {
        "today" | "now" | "midnight" => return Some(today()),
        "tomorrow" => return today().checked_add(1.day()).ok(),
        "yesterday" => return today().checked_sub(1.day()).ok(),
        _ => {}
    }
    let (date, rest) = text
        .split_once([' ', 'T'])
        .map_or((text, ""), |(date, rest)| (date, rest));
    if !rest.is_empty() && !rest.starts_with(|character: char| character.is_ascii_digit()) {
        return None;
    }
    let numbers = |separator: char| -> Option<Vec<i32>> {
        let parts: Vec<&str> = date.split(separator).collect();
        (parts.len() == 3
            && parts.iter().all(|part| {
                !part.is_empty() && part.len() <= 4 && part.chars().all(|character| character.is_ascii_digit())
            }))
        .then(|| parts.iter().filter_map(|part| part.parse().ok()).collect())
    };
    let (year, month, day) = if let Some(parts) =
        numbers('-').filter(|_| date.split('-').next().is_some_and(|year| year.len() == 4))
    {
        (parts[0], parts[1], parts[2])
    } else if let Some(parts) = numbers('.').filter(|_| date.rsplit('.').next().is_some_and(|year| year.len() == 4)) {
        (parts[2], parts[1], parts[0])
    } else {
        let parts = numbers('/').filter(|_| date.rsplit('/').next().is_some_and(|year| year.len() == 4))?;
        (parts[2], parts[0], parts[1])
    };
    if !(1..=12).contains(&month) || !(0..=31).contains(&day) {
        return None;
    }
    overflowing(year, month, day)
}

#[cfg(test)]
mod tests {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::{DatabaseManager, IntoCondition, Value as Binding};
    use laravel::time::civil::date;

    use super::*;

    fn sql(condition: impl IntoCondition) -> (String, Vec<Binding<'static>>) {
        let connection = DatabaseManager::new(&Database::default(), "/tmp")
            .connect(ConnectionConfig::new("mysql://root@127.0.0.1/unused"))
            .expect("connection");
        let sql = connection.table("orders").filter(condition).to_sql().expect("sql");
        (sql.text().to_owned(), sql.bindings().to_vec())
    }

    fn bound(values: &[&str]) -> Vec<Binding<'static>> {
        values
            .iter()
            .map(|value| -> Binding<'static> { (*value).to_owned().into() })
            .collect()
    }

    fn german() {
        crate::i18n::add("noerd/noerd-php", "de", include_str!("../resources/lang/de.json"));
    }

    fn presets(today: Date) -> Vec<String> {
        DATE_PRESETS
            .iter()
            .map(|preset| resolve_date_on(preset, today).unwrap_or_default())
            .collect()
    }

    #[test]
    fn date_presets_match_carbon() {
        assert_eq!(
            presets(date(2026, 12, 17)),
            [
                "2026-12-17",
                "2026-12-14",
                "2026-12-01",
                "2026-11-01",
                "2026-10-01",
                "2026-07-01",
                "2026-01-01"
            ]
        );
        assert_eq!(
            presets(date(2026, 1, 1)),
            [
                "2026-01-01",
                "2025-12-29",
                "2026-01-01",
                "2025-12-01",
                "2026-01-01",
                "2025-10-01",
                "2026-01-01"
            ]
        );
        assert_eq!(
            presets(date(2026, 3, 31)),
            [
                "2026-03-31",
                "2026-03-30",
                "2026-03-01",
                "2026-03-01",
                "2026-01-01",
                "2025-10-01",
                "2026-01-01"
            ]
        );
        assert_eq!(
            presets(date(2026, 5, 31)),
            [
                "2026-05-31",
                "2026-05-25",
                "2026-05-01",
                "2026-05-01",
                "2026-04-01",
                "2026-01-01",
                "2026-01-01"
            ]
        );
        assert_eq!(
            presets(date(2026, 12, 27)),
            [
                "2026-12-27",
                "2026-12-21",
                "2026-12-01",
                "2026-11-01",
                "2026-10-01",
                "2026-07-01",
                "2026-01-01"
            ]
        );
        assert_eq!(
            presets(date(2026, 3, 1)),
            [
                "2026-03-01",
                "2026-02-23",
                "2026-03-01",
                "2026-02-01",
                "2026-01-01",
                "2025-10-01",
                "2026-01-01"
            ]
        );
    }

    #[test]
    fn picked_dates_match_carbon() {
        let today = date(2026, 12, 17);
        let cases = [
            ("", None),
            ("  ", None),
            ("2026-02-03", Some("2026-02-03")),
            ("03.02.2026", Some("2026-02-03")),
            ("02/03/2026", Some("2026-02-03")),
            ("2026-02-03 14:00", Some("2026-02-03")),
            ("garbage", None),
            ("2026-02-30", Some("2026-03-02")),
            ("tomorrow", Some("2026-12-18")),
            ("2026-02-03T10:00:00Z", Some("2026-02-03")),
            ("31.12.2026", Some("2026-12-31")),
        ];
        for (value, expected) in cases {
            assert_eq!(resolve_date_on(value, today).as_deref(), expected, "{value:?}");
        }
    }

    #[test]
    fn from_array_rejects_unknown_types() {
        assert_eq!(
            ListFilter::from_array(&json!({"field": "f", "type": "bogus"}), None, None)
                .err()
                .as_deref(),
            Some(
                "Unknown list filter type [bogus] on field [f]. Known types: picklist, years, resource, dateFrom, dateUntil."
            )
        );
        assert_eq!(
            ListFilter::from_array(&json!({"field": "f", "type": 5}), None, None)
                .err()
                .as_deref(),
            Some(
                "Unknown list filter type [int] on field [f]. Known types: picklist, years, resource, dateFrom, dateUntil."
            )
        );
        assert_eq!(
            ListFilter::from_array(&json!({"field": "f", "type": null}), None, None).map(|filter| filter.kind),
            Ok(KIND_PICKLIST)
        );
    }

    /// The options of a filter that needs no database, as `toArray()` writes them.
    fn fixed(filter: &Value, locale: &str) -> (ListFilter, Value) {
        let filter = ListFilter::from_array(filter, None, Some(locale)).expect("filter");
        let options = match &filter.options {
            Options::Fixed(options) => options.clone(),
            Options::DatePresets => date_preset_options(locale),
            _ => panic!("not fixed"),
        };
        let shown = php_array(&normalize_options(&options));
        (filter, shown)
    }

    #[test]
    fn fixed_options_match_php_to_array() {
        german();
        let (filter, options) = fixed(
            &json!({"label": "Status", "field": "status", "options": ["No", "Yes"]}),
            "de",
        );
        assert_eq!(
            (filter.label.as_str(), filter.default_value(), options),
            ("Status", None, json!(["Nein", "Ja"]))
        );

        let (filter, options) = fixed(
            &json!({"label": "Status", "field": "status", "default": "open", "options": [{"value": "", "label": "All"}, {"value": "open", "label": "Open"}, {"value": "done", "label": "Done"}]}),
            "de",
        );
        assert_eq!(
            (filter.default_value(), options),
            (Some("open"), json!({"open": "Offen", "done": "Erledigt"}))
        );

        let (_, options) = fixed(&json!({"field": "status", "options": {"1": "One", "0": "Zero"}}), "de");
        assert_eq!(options.to_string(), r#"{"1":"One","0":"Zero"}"#);

        let (filter, options) = fixed(&json!({"label": "Today", "field": "date", "type": "dateFrom"}), "de");
        assert_eq!(filter.label, "Heute");
        assert_eq!(
            options.to_string(),
            r#"{"today":"Heute","this_week":"Diese Woche","this_month":"Diesen Monat","last_month":"Letzten Monat","this_quarter":"Dieses Quartal","last_quarter":"Letztes Quartal","this_year":"Dieses Jahr"}"#
        );

        let (_, options) = fixed(&json!({"field": "x", "options": []}), "de");
        assert_eq!(options, json!([]));

        let (filter, options) = fixed(
            &json!({"field": "x", "default": 5, "options": [{"value": 1, "label": "A"}, {"value": 2}]}),
            "de",
        );
        assert_eq!(
            (filter.default_value(), options),
            (Some("5"), json!({"1": "A", "2": "2"}))
        );
    }

    #[test]
    fn picklist_entries_name_their_provider() {
        let filter = ListFilter::from_array(
            &json!({"field": "user_id", "options": {"picklist": "tenantUsers"}}),
            None,
            None,
        )
        .expect("filter");
        assert!(matches!(&filter.options, Options::Picklist(name) if name == "tenantUsers"));
    }

    #[test]
    fn years_select_the_dates_of_a_year() {
        let model = ModelSpec::noerd("App\\Order", "orders");
        let filter = ListFilter::years("Year", "ordered_at");
        let apply = filter.apply.as_ref().expect("apply");
        let (text, bindings) = sql(apply(&model, "2025").expect("condition"));
        assert!(
            text.contains("`orders`.`ordered_at` >= ?") && text.contains("`orders`.`ordered_at` < ?"),
            "{text}"
        );
        assert_eq!(bindings, bound(&["2025-01-01", "2026-01-01"]));
        assert!(apply(&model, "25").is_none());
        assert!(apply(&model, "2025-01").is_none());
        assert!(
            filter
                .manual()
                .apply
                .as_ref()
                .is_some_and(|apply| apply(&model, "2025").is_none())
        );
    }

    #[test]
    fn date_filters_compare_with_the_resolved_day() {
        let from = ListFilter::date_from("From", "date");
        let (text, bindings) = sql(from.condition("orders.date", "03.02.2026").expect("condition"));
        assert!(text.contains(">= ?"), "{text}");
        assert_eq!(bindings, bound(&["2026-02-03"]));
        assert!(
            ListFilter::date_until("Until", "date")
                .condition("orders.date", "garbage")
                .is_none()
        );
        let (text, _) = sql(ListFilter::options("Status", "status", json!([]))
            .condition("orders.status", "open")
            .expect("condition"));
        assert!(text.contains("`orders`.`status` = ?"), "{text}");
    }

    #[test]
    fn scope_and_model_reset_resolved_options() {
        let mut filter = ListFilter::options("S", "s", json!(["a"]));
        filter.resolved = Some(IndexMap::new());
        let mut scope = Map::new();
        scope.insert("customer_id".to_owned(), json!(3));
        let filter = filter.within(scope.clone());
        assert!(filter.resolved.is_none());
        let mut filter = filter;
        filter.resolved = Some(IndexMap::new());
        let filter = filter.within(scope).for_model(None);
        assert!(filter.resolved.is_some());
    }
}
