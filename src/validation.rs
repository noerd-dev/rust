//! Laravel's `Validator::make($data, $rules, $messages, $attributes)->validate()` for the rules
//! noerd uses, answering with Laravel's exact messages in English and German.
//!
//! The data is treated the way PHP sees a decoded JSON body: objects and lists are both arrays,
//! numbers are ints or floats, and the validated data is rebuilt like `Arr::set()` does.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use indexmap::IndexMap;
use regex::Regex;
use regex::bytes::Regex as BytesRegex;
use serde_json::{Map, Value};

/// The messages per attribute, in the order Laravel's `MessageBag` holds them.
pub type ValidationErrors = IndexMap<String, Vec<String>>;

/// One rule of a field, as Laravel's string rules name it.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    Required,
    Nullable,
    Sometimes,
    Bail,
    Filled,
    Present,
    String,
    Numeric,
    Integer,
    Boolean,
    Date,
    DateFormat(Vec<String>),
    Email,
    Url,
    Uuid,
    Array,
    List,
    Min(f64),
    Max(f64),
    Size(f64),
    Between(f64, f64),
    In(Vec<String>),
    NotIn(Vec<String>),
    Regex(String),
    RequiredWith(Vec<String>),
    RequiredWithout(Vec<String>),
}

impl Rule {
    /// Parses a Laravel string rule: `max:255`, `date_format:H:i,H:i:s`, `in:"a","b"`, `regex:/…/u`.
    pub fn parse(rule: &str) -> Option<Rule> {
        let (name, parameter) = match rule.split_once(':') {
            Some((name, parameter)) => (name, Some(parameter)),
            None => (rule, None),
        };
        let name = studly(name.trim());
        let list = || parameter.map(str_getcsv).unwrap_or_default();
        let number = |index: usize| list().get(index).and_then(|value| parse_number(value));

        Some(match name.as_str() {
            "Required" => Rule::Required,
            "Nullable" => Rule::Nullable,
            "Sometimes" => Rule::Sometimes,
            "Bail" => Rule::Bail,
            "Filled" => Rule::Filled,
            "Present" => Rule::Present,
            "String" => Rule::String,
            "Numeric" => Rule::Numeric,
            "Integer" | "Int" => Rule::Integer,
            "Boolean" | "Bool" => Rule::Boolean,
            "Date" => Rule::Date,
            "DateFormat" => Rule::DateFormat(non_empty(list())?),
            "Email" => Rule::Email,
            "Url" => Rule::Url,
            "Uuid" => Rule::Uuid,
            "Array" => Rule::Array,
            "List" => Rule::List,
            "Min" => Rule::Min(number(0)?),
            "Max" => Rule::Max(number(0)?),
            "Size" => Rule::Size(number(0)?),
            "Between" => Rule::Between(number(0)?, number(1)?),
            "In" => Rule::In(list()),
            "NotIn" => Rule::NotIn(list()),
            "Regex" => Rule::Regex(parameter?.to_string()),
            "RequiredWith" => Rule::RequiredWith(non_empty(list())?),
            "RequiredWithout" => Rule::RequiredWithout(non_empty(list())?),
            _ => return None,
        })
    }

    /// The snake name: the key of the message in `validation.php`.
    fn key(&self) -> &'static str {
        match self {
            Rule::Required => "required",
            Rule::Nullable => "nullable",
            Rule::Sometimes => "sometimes",
            Rule::Bail => "bail",
            Rule::Filled => "filled",
            Rule::Present => "present",
            Rule::String => "string",
            Rule::Numeric => "numeric",
            Rule::Integer => "integer",
            Rule::Boolean => "boolean",
            Rule::Date => "date",
            Rule::DateFormat(_) => "date_format",
            Rule::Email => "email",
            Rule::Url => "url",
            Rule::Uuid => "uuid",
            Rule::Array => "array",
            Rule::List => "list",
            Rule::Min(_) => "min",
            Rule::Max(_) => "max",
            Rule::Size(_) => "size",
            Rule::Between(..) => "between",
            Rule::In(_) => "in",
            Rule::NotIn(_) => "not_in",
            Rule::Regex(_) => "regex",
            Rule::RequiredWith(_) => "required_with",
            Rule::RequiredWithout(_) => "required_without",
        }
    }

    /// The parameters as the message replacers see them.
    fn parameters(&self) -> Vec<String> {
        match self {
            Rule::Min(n) | Rule::Max(n) | Rule::Size(n) => vec![php_float(*n)],
            Rule::Between(min, max) => vec![php_float(*min), php_float(*max)],
            Rule::DateFormat(list)
            | Rule::In(list)
            | Rule::NotIn(list)
            | Rule::RequiredWith(list)
            | Rule::RequiredWithout(list) => list.clone(),
            Rule::Regex(pattern) => vec![pattern.clone()],
            _ => Vec::new(),
        }
    }

    /// Implicit rules run on a missing or empty value as well.
    fn is_implicit(&self) -> bool {
        matches!(
            self,
            Rule::Required | Rule::Filled | Rule::Present | Rule::RequiredWith(_) | Rule::RequiredWithout(_)
        )
    }

    fn is_size(&self) -> bool {
        matches!(self, Rule::Min(_) | Rule::Max(_) | Rule::Size(_) | Rule::Between(..))
    }

    fn is_numeric_rule(&self) -> bool {
        matches!(self, Rule::Numeric | Rule::Integer)
    }

    fn depends_on_other_fields(&self) -> bool {
        matches!(self, Rule::RequiredWith(_) | Rule::RequiredWithout(_))
    }
}

/// `Validator::make($data, $rules, $messages, $attributes)->validate()`: the validated data, or the
/// messages per attribute. `messages` are inline messages (`"name.required"`, `"positions.*.amount"`),
/// `attributes` the display names of the fields.
pub fn validate(
    data: &Value,
    rules: &[(String, Vec<Rule>)],
    messages: &HashMap<String, String>,
    attributes: &HashMap<String, String>,
    locale: &str,
) -> Result<Map<String, Value>, ValidationErrors> {
    let (rules, implicit) = explode_rules(data, rules);
    let mut validator = Validator {
        data,
        rules,
        implicit,
        messages,
        attributes,
        lang: lang(locale),
        errors: ValidationErrors::new(),
        failed_implicit: HashSet::new(),
    };
    validator.run();

    if validator.errors.is_empty() {
        Ok(validator.validated())
    } else {
        Err(validator.errors)
    }
}

struct Validator<'a> {
    data: &'a Value,
    rules: IndexMap<String, Vec<Rule>>,
    /// Wildcard key => the concrete keys it expanded to.
    implicit: IndexMap<String, Vec<String>>,
    messages: &'a HashMap<String, String>,
    attributes: &'a HashMap<String, String>,
    lang: &'static Value,
    errors: ValidationErrors,
    /// Attributes whose `required`-like rule failed: their other rules are skipped.
    failed_implicit: HashSet<String>,
}

impl Validator<'_> {
    fn run(&mut self) {
        let rules = self.rules.clone();
        for (attribute, attribute_rules) in &rules {
            for rule in attribute_rules {
                self.validate_attribute(attribute, rule);
                if self.should_stop_validating(attribute) {
                    break;
                }
            }
        }
    }

    fn validate_attribute(&mut self, attribute: &str, rule: &Rule) {
        let mut parameters = rule.parameters();
        if rule.depends_on_other_fields() {
            parameters = self.replace_asterisks(attribute, parameters);
        }

        let value = self.value(attribute);
        if self.is_validatable(rule, attribute, value) && !self.passes(rule, attribute, value, &parameters) {
            self.add_failure(attribute, rule, &parameters);
        }
    }

    fn value(&self, attribute: &str) -> &Value {
        static NULL: Value = Value::Null;
        arr_get(self.data, attribute).unwrap_or(&NULL)
    }

    fn has(&self, attribute: &str) -> bool {
        arr_get(self.data, attribute).is_some()
    }

    fn has_rule(&self, attribute: &str, test: impl Fn(&Rule) -> bool) -> bool {
        self.rules.get(attribute).is_some_and(|rules| rules.iter().any(test))
    }

    fn is_validatable(&self, rule: &Rule, attribute: &str, value: &Value) -> bool {
        self.present_or_rule_is_implicit(rule, attribute, value)
            && self.passes_optional_check(attribute)
            && self.is_not_null_if_marked_as_nullable(rule, attribute)
    }

    fn present_or_rule_is_implicit(&self, rule: &Rule, attribute: &str, value: &Value) -> bool {
        if let Value::String(text) = value
            && php_trim(text).is_empty()
        {
            return rule.is_implicit();
        }

        self.has(attribute) || rule.is_implicit()
    }

    fn passes_optional_check(&self, attribute: &str) -> bool {
        if !self.has_rule(attribute, |rule| *rule == Rule::Sometimes) {
            return true;
        }

        self.has(attribute)
    }

    fn is_not_null_if_marked_as_nullable(&self, rule: &Rule, attribute: &str) -> bool {
        if rule.is_implicit() || !self.has_rule(attribute, |rule| *rule == Rule::Nullable) {
            return true;
        }

        !matches!(arr_get(self.data, attribute), Some(Value::Null))
    }

    fn should_stop_validating(&self, attribute: &str) -> bool {
        if self.has_rule(attribute, |rule| *rule == Rule::Bail) {
            return self.errors.contains_key(attribute);
        }

        self.failed_implicit.contains(attribute) && self.has_rule(attribute, Rule::is_implicit)
    }

    fn passes(&self, rule: &Rule, attribute: &str, value: &Value, parameters: &[String]) -> bool {
        match rule {
            Rule::Required => is_required(value),
            Rule::Filled => !self.has(attribute) || is_required(value),
            Rule::Present => self.has(attribute),
            Rule::Nullable | Rule::Sometimes | Rule::Bail => true,
            Rule::String => value.is_string(),
            Rule::Numeric => is_numeric(value),
            Rule::Integer => is_integer(value),
            Rule::Boolean => is_boolean(value),
            Rule::Date => string_or_numeric(value).is_some_and(|text| is_date(&text)),
            Rule::DateFormat(formats) => string_or_numeric(value)
                .is_some_and(|text| formats.iter().any(|format| matches_date_format(&text, format))),
            Rule::Email => value.as_str().is_some_and(is_email),
            Rule::Url => value.as_str().is_some_and(|text| url_regex().is_match(text)),
            Rule::Uuid => value.as_str().is_some_and(|text| uuid_regex().is_match(text)),
            Rule::Array => entries(value).is_some(),
            Rule::List => is_list(value),
            Rule::Min(min) => self.size(attribute, value) >= *min,
            Rule::Max(max) => self.size(attribute, value) <= *max,
            Rule::Size(size) => self.size(attribute, value) == *size,
            Rule::Between(min, max) => {
                let size = self.size(attribute, value);
                size >= *min && size <= *max
            }
            Rule::In(allowed) => self.passes_in(attribute, value, allowed, true),
            Rule::NotIn(denied) => self.passes_in(attribute, value, denied, false),
            Rule::Regex(pattern) => string_or_numeric(value)
                .is_some_and(|text| php_regex(pattern).is_some_and(|regex| regex.is_match(text.as_bytes()))),
            Rule::RequiredWith(_) => {
                parameters.iter().all(|other| !is_required(self.value(other))) || is_required(value)
            }
            Rule::RequiredWithout(_) => {
                !parameters.iter().any(|other| !is_required(self.value(other))) || is_required(value)
            }
        }
    }

    /// `in` / `not_in`: an array under the `array` rule is checked element by element.
    fn passes_in(&self, attribute: &str, value: &Value, list: &[String], wanted: bool) -> bool {
        let listed = |value: &Value| list.contains(&php_string(value).unwrap_or_default());

        if let Some(elements) = entries(value) {
            if !self.has_rule(attribute, |rule| *rule == Rule::Array) {
                return false;
            }
            if elements.iter().any(|(_, element)| entries(element).is_some()) {
                return false;
            }
            return elements.iter().all(|(_, element)| listed(element) == wanted);
        }

        listed(value) == wanted
    }

    /// The number a size rule compares: the value under a numeric rule, else the count or length.
    fn size(&self, attribute: &str, value: &Value) -> f64 {
        if is_numeric(value) && self.has_rule(attribute, Rule::is_numeric_rule) {
            return php_trim(&php_string(value).unwrap_or_default())
                .parse()
                .unwrap_or(f64::NAN);
        }
        if let Some(elements) = entries(value) {
            return elements.len() as f64;
        }

        php_string(value).unwrap_or_default().chars().count() as f64
    }

    fn add_failure(&mut self, attribute: &str, rule: &Rule, parameters: &[String]) {
        let message = self.message(attribute, rule);
        let message = self.make_replacements(&message, attribute, rule, parameters);

        let messages = self.errors.entry(attribute.to_string()).or_default();
        if !messages.contains(&message) {
            messages.push(message);
        }
        if rule.is_implicit() {
            self.failed_implicit.insert(attribute.to_string());
        }
    }

    fn message(&self, attribute: &str, rule: &Rule) -> String {
        if let Some(message) = self.inline_message(attribute, rule.key()) {
            return message;
        }

        let line = if rule.is_size() {
            self.lang
                .get(rule.key())
                .and_then(|variants| variants.get(self.attribute_type(attribute)))
        } else {
            self.lang.get(rule.key())
        };

        match line.and_then(Value::as_str) {
            Some(line) => line.to_string(),
            None => format!("validation.{}", rule.key()),
        }
    }

    /// `getFromLocalArray()`: `attribute.rule`, then `rule`, then `attribute`, wildcards allowed.
    fn inline_message(&self, attribute: &str, rule: &str) -> Option<String> {
        let keys = [format!("{attribute}.{rule}"), rule.to_string(), attribute.to_string()];

        keys.iter().find_map(|key| lookup(self.messages, key))
    }

    fn attribute_type(&self, attribute: &str) -> &'static str {
        if self.has_rule(attribute, Rule::is_numeric_rule) {
            "numeric"
        } else if self.has_rule(attribute, |rule| matches!(rule, Rule::Array | Rule::List)) {
            "array"
        } else {
            "string"
        }
    }

    fn primary_attribute<'k>(&'k self, attribute: &'k str) -> &'k str {
        self.implicit
            .iter()
            .find(|(_, keys)| keys.iter().any(|key| key == attribute))
            .map_or(attribute, |(pattern, _)| pattern.as_str())
    }

    fn displayable_attribute(&self, attribute: &str) -> String {
        let primary = self.primary_attribute(attribute);
        let names: &[&str] = if primary == attribute {
            &[attribute]
        } else {
            &[attribute, primary]
        };
        let translated = self.lang.get("attributes").and_then(Value::as_object);

        for name in names {
            if let Some(display) = lookup(self.attributes, name).filter(|display| is_truthy(display)) {
                return display;
            }
            let from_lang = translated.and_then(|map| map.get(*name)).and_then(Value::as_str);
            if let Some(display) = from_lang.filter(|display| is_truthy(display)) {
                return display.to_string();
            }
        }

        if self.implicit.contains_key(primary) {
            return attribute.to_string();
        }

        snake(attribute).replace('_', " ")
    }

    fn make_replacements(&self, message: &str, attribute: &str, rule: &Rule, parameters: &[String]) -> String {
        let display = replace_index_placeholders(&self.displayable_attribute(attribute), attribute);
        let mut values = vec![
            (":attribute", display.clone()),
            (":ATTRIBUTE", display.to_uppercase()),
            (":Attribute", ucfirst(&display)),
        ];
        if message.contains(":input") {
            values.push((":input", displayable_value(self.value(attribute))));
        }

        // The attribute goes in last, so a name holding `:max` is never replaced.
        let tokens: Vec<String> = (0..values.len()).map(|index| format!("\0{index}\0")).collect();
        let to_tokens: Vec<(&str, &str)> = values
            .iter()
            .zip(&tokens)
            .map(|((key, _), token)| (*key, token.as_str()))
            .collect();
        let mut message = strtr(message, &to_tokens);
        message = replace_index_placeholders(&message, attribute);
        message = self.replace_rule_placeholders(&message, rule, parameters);

        let from_tokens: Vec<(&str, &str)> = tokens
            .iter()
            .zip(&values)
            .map(|(token, (_, value))| (token.as_str(), value.as_str()))
            .collect();
        strtr(&message, &from_tokens)
    }

    fn replace_rule_placeholders(&self, message: &str, rule: &Rule, parameters: &[String]) -> String {
        let first = parameters.first().map(String::as_str).unwrap_or_default();
        match rule {
            Rule::Between(..) => message.replace(":min", first).replace(":max", &parameters[1]),
            Rule::DateFormat(_) => message.replace(":format", first),
            Rule::Min(_) => message.replace(":min", first),
            Rule::Max(_) => message.replace(":max", first),
            Rule::Size(_) => message.replace(":size", first),
            Rule::In(_) | Rule::NotIn(_) => replace_values(message, parameters.to_vec(), ", "),
            Rule::RequiredWith(_) | Rule::RequiredWithout(_) => {
                let names = parameters
                    .iter()
                    .map(|other| self.displayable_attribute(other))
                    .collect();
                replace_values(message, names, " / ")
            }
            _ => message.to_string(),
        }
    }

    /// Replaces the `*` of a dependent rule's field names with the keys of this attribute.
    fn replace_asterisks(&self, attribute: &str, parameters: Vec<String>) -> Vec<String> {
        let primary = self.primary_attribute(attribute);
        let Some(keys) = wildcard_captures(primary, attribute) else {
            return parameters;
        };

        parameters
            .into_iter()
            .map(|field| {
                let mut keys = keys.iter();
                field
                    .split('*')
                    .enumerate()
                    .fold(String::new(), |mut out, (index, part)| {
                        if index > 0 {
                            out.push_str(keys.next().map(String::as_str).unwrap_or_default());
                        }
                        out.push_str(part);
                        out
                    })
            })
            .collect()
    }

    /// `validated()`: the values of the keys with rules, an array with nested rules only through those.
    fn validated(&self) -> Map<String, Value> {
        let parents: HashSet<&str> = self
            .rules
            .keys()
            .flat_map(|key| key.match_indices('.').map(move |(index, _)| &key[..index]))
            .collect();

        let mut results = Map::new();
        for (key, rules) in &self.rules {
            let Some(value) = data_get(self.data, key) else {
                continue;
            };
            let is_array_rule = rules.iter().any(|rule| matches!(rule, Rule::Array | Rule::List));
            if is_array_rule && !value.is_null() && parents.contains(key.as_str()) {
                continue;
            }
            arr_set(&mut results, key, value.clone());
        }

        match php_arrays(Value::Object(results)) {
            Value::Object(results) => results,
            _ => Map::new(),
        }
    }
}

/// Expands wildcard keys against the data. Expanded keys follow the explicit ones, as in Laravel.
fn explode_rules(
    data: &Value,
    rules: &[(String, Vec<Rule>)],
) -> (IndexMap<String, Vec<Rule>>, IndexMap<String, Vec<String>>) {
    let mut exploded: IndexMap<String, Vec<Rule>> = IndexMap::new();
    let mut implicit: IndexMap<String, Vec<String>> = IndexMap::new();

    for (key, key_rules) in rules.iter().filter(|(key, _)| !key.contains('*')) {
        exploded
            .entry(key.clone())
            .or_default()
            .extend(key_rules.iter().cloned());
    }

    for (pattern, key_rules) in rules.iter().filter(|(key, _)| key.contains('*')) {
        let segments: Vec<&str> = pattern.split('.').collect();
        let mut keys = Vec::new();
        expand_wildcard(Some(data), &segments, String::new(), &mut keys);

        for key in keys {
            exploded
                .entry(key.clone())
                .or_default()
                .extend(key_rules.iter().cloned());
            implicit.entry(pattern.clone()).or_default().push(key);
        }
    }

    (exploded, implicit)
}

fn expand_wildcard(value: Option<&Value>, segments: &[&str], prefix: String, keys: &mut Vec<String>) {
    let Some((segment, rest)) = segments.split_first() else {
        keys.push(prefix);
        return;
    };
    let join = |key: &str| {
        if prefix.is_empty() {
            key.to_string()
        } else {
            format!("{prefix}.{key}")
        }
    };

    if *segment == "*" {
        for (key, child) in value.and_then(entries).unwrap_or_default() {
            expand_wildcard(Some(child), rest, join(&key), keys);
        }
    } else {
        expand_wildcard(value.and_then(|value| child(value, segment)), rest, join(segment), keys);
    }
}

fn lang(locale: &str) -> &'static Value {
    static EN: OnceLock<Value> = OnceLock::new();
    static DE: OnceLock<Value> = OnceLock::new();

    let en = EN.get_or_init(|| parse_lang(include_str!("../resources/validation/en.json")));
    match locale {
        "de" => DE.get_or_init(|| {
            overlay(
                en.clone(),
                parse_lang(include_str!("../resources/validation/de.json")),
            )
        }),
        _ => en,
    }
}

fn parse_lang(json: &str) -> Value {
    serde_json::from_str(json).expect("the validation messages are valid JSON")
}

/// A key missing in a locale falls back to English, key by key.
fn overlay(base: Value, over: Value) -> Value {
    match (base, over) {
        (Value::Object(mut base), Value::Object(over)) => {
            for (key, value) in over {
                let merged = match base.remove(&key) {
                    Some(existing) => overlay(existing, value),
                    None => value,
                };
                base.insert(key, merged);
            }
            Value::Object(base)
        }
        (_, over) => over,
    }
}

// ---------------------------------------------------------------------------------------------
// PHP array semantics on JSON values
// ---------------------------------------------------------------------------------------------

/// The entries of a PHP array: a JSON list or object.
fn entries(value: &Value) -> Option<Vec<(String, &Value)>> {
    match value {
        Value::Array(list) => Some(
            list.iter()
                .enumerate()
                .map(|(index, value)| (index.to_string(), value))
                .collect(),
        ),
        Value::Object(map) => Some(map.iter().map(|(key, value)| (key.clone(), value)).collect()),
        _ => None,
    }
}

fn child<'v>(value: &'v Value, key: &str) -> Option<&'v Value> {
    match value {
        Value::Object(map) => map.get(key),
        Value::Array(list) => key
            .parse::<usize>()
            .ok()
            .filter(|index| index.to_string() == key)
            .and_then(|index| list.get(index)),
        _ => None,
    }
}

/// `Arr::get()`: the literal key first, then the dot path.
fn arr_get<'v>(data: &'v Value, key: &str) -> Option<&'v Value> {
    if let Some(value) = child(data, key) {
        return Some(value);
    }
    if !key.contains('.') {
        return None;
    }

    key.split('.').try_fold(data, |value, segment| child(value, segment))
}

/// `data_get()`: the dot path only.
fn data_get<'v>(data: &'v Value, key: &str) -> Option<&'v Value> {
    key.split('.').try_fold(data, |value, segment| child(value, segment))
}

/// `Arr::set()`: a missing or scalar parent becomes an array.
fn arr_set(results: &mut Map<String, Value>, key: &str, value: Value) {
    let mut segments: Vec<&str> = key.split('.').collect();
    let last = segments.pop().unwrap_or_default();

    let mut current = results;
    for segment in segments {
        let entry = current.entry(segment).or_insert_with(|| Value::Object(Map::new()));
        if let Value::Array(list) = entry {
            let map = std::mem::take(list)
                .into_iter()
                .enumerate()
                .map(|(index, value)| (index.to_string(), value))
                .collect();
            *entry = Value::Object(map);
        } else if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        current = entry.as_object_mut().expect("the parent is an array now");
    }
    current.insert(last.to_string(), value);
}

/// How `json_encode()` writes a PHP array: keys `0..n` in order make a list.
fn php_arrays(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let is_list = map.keys().enumerate().all(|(index, key)| *key == index.to_string());
            if is_list {
                Value::Array(map.into_iter().map(|(_, value)| php_arrays(value)).collect())
            } else {
                Value::Object(map.into_iter().map(|(key, value)| (key, php_arrays(value))).collect())
            }
        }
        Value::Array(list) => Value::Array(list.into_iter().map(php_arrays).collect()),
        other => other,
    }
}

fn is_list(value: &Value) -> bool {
    match value {
        Value::Array(_) => true,
        Value::Object(map) => map.keys().enumerate().all(|(index, key)| *key == index.to_string()),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// PHP scalar semantics
// ---------------------------------------------------------------------------------------------

/// `(string) $value` for scalars and null.
fn php_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) if number.is_i64() || number.is_u64() => Some(number.to_string()),
        Value::Number(number) => number.as_f64().map(php_float),
        Value::Bool(true) => Some("1".to_string()),
        Value::Bool(false) | Value::Null => Some(String::new()),
        _ => None,
    }
}

/// A float as PHP 8 prints it (`serialize_precision = -1`).
fn php_float(number: f64) -> String {
    if number.is_nan() {
        return "NAN".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 { "INF" } else { "-INF" }.to_string();
    }

    let magnitude = number.abs();
    if magnitude != 0.0 && !(1e-4..1e15).contains(&magnitude) {
        let formatted = format!("{number:e}");
        let (mantissa, exponent) = formatted.split_once('e').unwrap_or((&formatted, "0"));
        let mantissa = if mantissa.contains('.') {
            mantissa.to_string()
        } else {
            format!("{mantissa}.0")
        };
        let exponent = exponent
            .strip_prefix('-')
            .map_or_else(|| format!("+{exponent}"), |rest| format!("-{rest}"));
        return format!("{mantissa}E{exponent}");
    }

    format!("{number}")
}

fn string_or_numeric(value: &Value) -> Option<String> {
    match value {
        Value::String(_) | Value::Number(_) => php_string(value),
        _ => None,
    }
}

const PHP_TRIM: &[char] = &[' ', '\t', '\n', '\r', '\0', '\x0B'];

fn php_trim(text: &str) -> &str {
    text.trim_matches(PHP_TRIM)
}

fn is_required(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !php_trim(text).is_empty(),
        other => entries(other).is_none_or(|entries| !entries.is_empty()),
    }
}

/// Laravel's `isNumeric()`: `is_numeric()` without vertical tab or form feed.
fn is_numeric(value: &Value) -> bool {
    match value {
        Value::Number(_) => true,
        Value::String(text) => !text.contains(['\x0B', '\x0C']) && is_numeric_string(text),
        _ => false,
    }
}

/// PHP 8's `is_numeric()` for strings: blanks around, sign, digits, fraction, exponent.
fn is_numeric_string(text: &str) -> bool {
    const BLANKS: &[char] = &[' ', '\t', '\n', '\r', '\x0B', '\x0C'];
    let text = text.trim_start_matches(BLANKS).trim_end_matches(BLANKS);
    let bytes = text.as_bytes();
    let mut index = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));

    let digits = |index: &mut usize| {
        let start = *index;
        while bytes.get(*index).is_some_and(u8::is_ascii_digit) {
            *index += 1;
        }
        *index - start
    };

    let mut mantissa = digits(&mut index);
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        mantissa += digits(&mut index);
    }
    if mantissa == 0 {
        return false;
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        let mut exponent = index + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if digits(&mut exponent) == 0 {
            return false;
        }
        index = exponent;
    }

    index == bytes.len()
}

/// `filter_var($value, FILTER_VALIDATE_INT) !== false`.
fn is_integer(value: &Value) -> bool {
    match value {
        Value::Number(number) if number.is_i64() || number.is_u64() => number.is_i64(),
        Value::Number(_) | Value::String(_) | Value::Bool(_) => {
            php_string(value).is_some_and(|text| is_integer_string(&text))
        }
        _ => false,
    }
}

fn is_integer_string(text: &str) -> bool {
    let text = text.trim_matches(&[' ', '\t', '\n', '\r', '\x0B'][..]);
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let canonical = unsigned == "0"
        || (unsigned.starts_with(|c: char| ('1'..='9').contains(&c)) && unsigned.bytes().all(|b| b.is_ascii_digit()));

    canonical && text.parse::<i64>().is_ok()
}

fn is_boolean(value: &Value) -> bool {
    match value {
        Value::Bool(_) => true,
        Value::Number(number) => matches!(number.as_i64(), Some(0 | 1)) && !number.is_f64(),
        Value::String(text) => text == "0" || text == "1",
        _ => false,
    }
}

/// `str_getcsv()` for rule parameters: `"a","b""c"` gives `a` and `b"c`.
fn str_getcsv(text: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut at_start = true;
    let mut quoted = false;

    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if at_start => quoted = true,
            ',' if !quoted => {
                fields.push(std::mem::take(&mut field));
                at_start = true;
                continue;
            }
            other => field.push(other),
        }
        at_start = false;
    }
    fields.push(field);

    fields
}

fn non_empty(list: Vec<String>) -> Option<Vec<String>> {
    (!list.is_empty()).then_some(list)
}

fn parse_number(text: &str) -> Option<f64> {
    let text = php_trim(text);
    is_numeric_string(text).then(|| text.parse().ok()).flatten()
}

/// `Str::studly()`: `date_format` and `dateFormat` both give `DateFormat`.
fn studly(name: &str) -> String {
    name.split(['-', '_', ' ']).map(ucfirst).collect()
}

/// `Str::snake()`, which only rewrites a name that is not all lowercase ASCII letters.
fn snake(name: &str) -> String {
    if !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase()) {
        return name.to_string();
    }

    let mut words = String::new();
    let mut word_start = true;
    for c in name.chars() {
        if c.is_whitespace() {
            word_start = true;
            continue;
        }
        words.push(if word_start { c.to_ascii_uppercase() } else { c });
        word_start = false;
    }

    let mut snake = String::new();
    for (index, c) in words.chars().enumerate() {
        if index > 0 && c.is_ascii_uppercase() {
            snake.push('_');
        }
        snake.push(c);
    }

    snake.to_lowercase()
}

fn ucfirst(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// PHP treats `""` and `"0"` as false.
fn is_truthy(text: &str) -> bool {
    !text.is_empty() && text != "0"
}

/// `strtr()` with an array: at each position the longest key wins, replaced text is not rescanned.
fn strtr(text: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(c) = rest.chars().next() {
        let found = pairs
            .iter()
            .filter(|(from, _)| !from.is_empty() && rest.starts_with(from))
            .max_by_key(|(from, _)| from.len());
        match found {
            Some((from, to)) => {
                out.push_str(to);
                rest = &rest[from.len()..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }

    out
}

fn replace_values(message: &str, values: Vec<String>, separator: &str) -> String {
    let joined = values.join(separator);
    let capitalized = values
        .iter()
        .map(|value| ucfirst(value))
        .collect::<Vec<_>>()
        .join(separator);
    strtr(
        message,
        &[
            (":values", &joined),
            (":VALUES", &joined.to_uppercase()),
            (":Values", &capitalized),
        ],
    )
}

fn displayable_value(value: &Value) -> String {
    match value {
        Value::Bool(flag) => if *flag { "true" } else { "false" }.to_string(),
        Value::Null => "empty".to_string(),
        Value::Array(_) | Value::Object(_) => "array".to_string(),
        other => php_string(other).unwrap_or_default(),
    }
}

/// `:index`, `:position` and `:first-index` … `:tenth-position` from the numeric key segments.
fn replace_index_placeholders(message: &str, attribute: &str) -> String {
    const WORDS: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    ];
    let mut message = message.to_string();

    for (placeholder, offset) in [("index", 0), ("position", 1)] {
        let lower = message.to_lowercase();
        if !lower.contains(&format!(":{placeholder}")) && !lower.contains(&format!("-{placeholder}")) {
            continue;
        }

        let numbers = attribute.split('.').filter(|segment| is_numeric_string(segment));
        for (index, segment) in numbers.enumerate() {
            let number = (segment.trim().parse::<f64>().unwrap_or_default() as i64 + offset).to_string();
            if index == 0 {
                message = replace_ignore_case(&message, &format!(":{placeholder}"), &number);
            }
            let word = WORDS.get(index).copied().unwrap_or("other");
            message = replace_ignore_case(&message, &format!(":{word}-{placeholder}"), &number);
        }
    }

    message
}

fn replace_ignore_case(text: &str, search: &str, replacement: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let search = search.to_ascii_lowercase();
    let mut out = String::new();
    let mut last = 0;
    for (index, _) in lower.match_indices(&search) {
        out.push_str(&text[last..index]);
        out.push_str(replacement);
        last = index + search.len();
    }
    out.push_str(&text[last..]);
    out
}

/// A custom message or attribute name: the exact key, else a `*` key matching one segment.
fn lookup(source: &HashMap<String, String>, key: &str) -> Option<String> {
    if let Some(value) = source.get(key) {
        return Some(value.clone());
    }

    let mut patterns: Vec<&String> = source.keys().filter(|pattern| pattern.contains('*')).collect();
    patterns.sort();
    patterns
        .into_iter()
        .find(|pattern| wildcard_captures(pattern, key).is_some())
        .map(|pattern| source[pattern].clone())
}

/// Matches `positions.*.amount` against `positions.3.amount`; `*` stands for one segment part.
fn wildcard_captures(pattern: &str, key: &str) -> Option<Vec<String>> {
    if !pattern.contains('*') {
        return (pattern == key).then(Vec::new);
    }
    let regex = format!("^{}\\z", regex::escape(pattern).replace("\\*", "([^.]*)"));
    let captures = Regex::new(&regex).ok()?.captures(key)?;

    Some(
        captures
            .iter()
            .skip(1)
            .map(|capture| capture.map_or_else(String::new, |m| m.as_str().to_string()))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// Formats: email, URL, UUID, regex
// ---------------------------------------------------------------------------------------------

/// The `RFCValidation` of egulias/email-validator for the addresses forms send.
fn is_email(text: &str) -> bool {
    if text.len() > 254 || text.contains(['\r', '\n']) {
        return false;
    }

    let (local, domain) = if text.starts_with('"') {
        let Some(end) = quoted_end(text) else {
            return false;
        };
        match text[end + 1..].strip_prefix('@') {
            Some(domain) => (&text[..=end], domain),
            None => return false,
        }
    } else {
        let Some(split) = text.split_once('@') else {
            return false;
        };
        if !is_dot_atom(split.0) {
            return false;
        }
        split
    };

    !local.is_empty() && is_email_domain(domain)
}

/// The index of the quote closing a quoted local part.
fn quoted_end(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(index),
            _ => {}
        }
    }
    None
}

fn is_dot_atom(local: &str) -> bool {
    const SPECIALS: &str = "!#$%&'*+-/=?^_`{|}~";
    !local.is_empty()
        && local.split('.').all(|atom| {
            !atom.is_empty()
                && atom
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || SPECIALS.contains(c) || !c.is_ascii())
        })
}

fn is_email_domain(domain: &str) -> bool {
    if let Some(literal) = domain.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return literal.parse::<std::net::Ipv4Addr>().is_ok()
            || literal
                .strip_prefix("IPv6:")
                .is_some_and(|ip| ip.parse::<std::net::Ipv6Addr>().is_ok());
    }

    !domain.is_empty()
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

fn uuid_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\z")
            .expect("valid UUID regex")
    })
}

/// `Str::isUrl()`. Its possessive quantifiers never backtrack into a separator, so greedy ones match alike.
fn url_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        let pattern = URL_PATTERN.replace("LARAVEL_PROTOCOLS", URL_PROTOCOLS);
        Regex::new(&format!("(?i)^{pattern}\\n?\\z")).expect("valid URL regex")
    })
}

const URL_PROTOCOLS: &str = r"aaa|aaas|about|acap|acct|acd|acr|adiumxtra|adt|afp|afs|aim|amss|android|appdata|apt|ark|attachment|aw|barion|beshare|bitcoin|bitcoincash|blob|bolo|browserext|calculator|callto|cap|cast|casts|chrome|chrome-extension|cid|coap|coap\+tcp|coap\+ws|coaps|coaps\+tcp|coaps\+ws|com-eventbrite-attendee|content|conti|crid|cvs|dab|data|dav|diaspora|dict|did|dis|dlna-playcontainer|dlna-playsingle|dns|dntp|dpp|drm|drop|dtn|dvb|ed2k|elsi|example|facetime|fax|feed|feedready|file|filesystem|finger|first-run-pen-experience|fish|fm|ftp|fuchsia-pkg|geo|gg|git|gizmoproject|go|gopher|graph|gtalk|h323|ham|hcap|hcp|http|https|hxxp|hxxps|hydrazone|iax|icap|icon|im|imap|info|iotdisco|ipn|ipp|ipps|irc|irc6|ircs|iris|iris\.beep|iris\.lwz|iris\.xpc|iris\.xpcs|isostore|itms|jabber|jar|jms|keyparc|lastfm|ldap|ldaps|leaptofrogans|lorawan|lvlt|magnet|mailserver|mailto|maps|market|message|mid|mms|modem|mongodb|moz|ms-access|ms-browser-extension|ms-calculator|ms-drive-to|ms-enrollment|ms-excel|ms-eyecontrolspeech|ms-gamebarservices|ms-gamingoverlay|ms-getoffice|ms-help|ms-infopath|ms-inputapp|ms-lockscreencomponent-config|ms-media-stream-id|ms-mixedrealitycapture|ms-mobileplans|ms-officeapp|ms-people|ms-project|ms-powerpoint|ms-publisher|ms-restoretabcompanion|ms-screenclip|ms-screensketch|ms-search|ms-search-repair|ms-secondary-screen-controller|ms-secondary-screen-setup|ms-settings|ms-settings-airplanemode|ms-settings-bluetooth|ms-settings-camera|ms-settings-cellular|ms-settings-cloudstorage|ms-settings-connectabledevices|ms-settings-displays-topology|ms-settings-emailandaccounts|ms-settings-language|ms-settings-location|ms-settings-lock|ms-settings-nfctransactions|ms-settings-notifications|ms-settings-power|ms-settings-privacy|ms-settings-proximity|ms-settings-screenrotation|ms-settings-wifi|ms-settings-workplace|ms-spd|ms-sttoverlay|ms-transit-to|ms-useractivityset|ms-virtualtouchpad|ms-visio|ms-walk-to|ms-whiteboard|ms-whiteboard-cmd|ms-word|msnim|msrp|msrps|mss|mtqp|mumble|mupdate|mvn|news|nfs|ni|nih|nntp|notes|ocf|oid|onenote|onenote-cmd|opaquelocktoken|openpgp4fpr|pack|palm|paparazzi|payto|pkcs11|platform|pop|pres|prospero|proxy|pwid|psyc|pttp|qb|query|redis|rediss|reload|res|resource|rmi|rsync|rtmfp|rtmp|rtsp|rtsps|rtspu|s3|secondlife|service|session|sftp|sgn|shttp|sieve|simpleledger|sip|sips|skype|smb|sms|smtp|snews|snmp|soap\.beep|soap\.beeps|soldat|spiffe|spotify|ssh|steam|stun|stuns|submit|svn|tag|teamspeak|tel|teliaeid|telnet|tftp|tg|things|thismessage|tip|tn3270|tool|ts3server|turn|turns|tv|udp|unreal|urn|ut2004|v-event|vemmi|ventrilo|videotex|vnc|view-source|wais|webcal|wpid|ws|wss|wtai|wyciwyg|xcon|xcon-userid|xfire|xmlrpc\.beep|xmlrpc\.beeps|xmpp|xri|ymsgr|z39\.50|z39\.50r|z39\.50s";

const URL_PATTERN: &str = r##"(LARAVEL_PROTOCOLS)://(((?:[_\.\pL\pN-]|%[0-9A-Fa-f]{2})+:)?((?:[_\.\pL\pN-]|%[0-9A-Fa-f]{2})+)@)?((?:(?:(?:[\pL\pN\pS\pM\-_]+\.)+(?:(?:xn--[a-z0-9-]+)|(?:[\pL\pN\pM]+)))|[a-z0-9\-_]+)\.?|\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}|\[(?:(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){6})(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:::(?:(?:(?:[0-9a-f]{1,4})):){5})(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:(?:(?:(?:[0-9a-f]{1,4})))?::(?:(?:(?:[0-9a-f]{1,4})):){4})(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){0,1}(?:(?:[0-9a-f]{1,4})))?::(?:(?:(?:[0-9a-f]{1,4})):){3})(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){0,2}(?:(?:[0-9a-f]{1,4})))?::(?:(?:(?:[0-9a-f]{1,4})):){2})(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){0,3}(?:(?:[0-9a-f]{1,4})))?::(?:(?:[0-9a-f]{1,4})):)(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){0,4}(?:(?:[0-9a-f]{1,4})))?::)(?:(?:(?:(?:(?:[0-9a-f]{1,4})):(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9]))\.){3}(?:(?:25[0-5]|(?:[1-9]|1[0-9]|2[0-4])?[0-9])))))))|(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){0,5}(?:(?:[0-9a-f]{1,4})))?::)(?:(?:[0-9a-f]{1,4})))|(?:(?:(?:(?:(?:(?:[0-9a-f]{1,4})):){0,6}(?:(?:[0-9a-f]{1,4})))?::))))\])(:[0-9]+)?(?:/(?:[\pL\pN\-._~!$&'()*+,;=:@]|%[0-9A-Fa-f]{2})*)*(?:\?(?:[\pL\pN\-._~!$&'\[\]()*+,;=:@/?]|%[0-9A-Fa-f]{2})*)?(?:#(?:[\pL\pN\-._~!$&'()*+,;=:@/?]|%[0-9A-Fa-f]{2})*)?"##;

/// A PHP `preg_match()` pattern as a Rust regex over bytes; `None` where PHP's PCRE features have no
/// counterpart (look-around, back references), which fails the rule like an invalid pattern in PHP.
fn php_regex(pattern: &str) -> Option<BytesRegex> {
    let pattern = pattern.trim_start();
    let open = pattern.chars().next()?;
    if open.is_alphanumeric() || open == '\\' || open.is_whitespace() {
        return None;
    }
    let close = match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        other => other,
    };
    let end = pattern.rfind(close).filter(|end| *end >= open.len_utf8())?;
    let body = &pattern[open.len_utf8()..end];
    let modifiers = &pattern[end + close.len_utf8()..];

    let mut flags = String::new();
    for modifier in modifiers.chars() {
        match modifier {
            'i' | 'm' | 's' | 'x' | 'U' => flags.push(modifier),
            'u' | 'D' | 'S' | '\n' | ' ' => {}
            _ => return None,
        }
    }
    // Without `u` PCRE works on bytes with ASCII classes.
    if !modifiers.contains('u') {
        flags.push_str("-u");
    }
    let dollar_is_end = modifiers.contains('D') || modifiers.contains('m');
    let body = translate_pcre(body, open, dollar_is_end);

    let flags = if flags.is_empty() {
        String::new()
    } else {
        format!("(?{flags})")
    };

    BytesRegex::new(&format!("{flags}{body}")).ok()
}

/// Rewrites what PCRE and Rust spell differently: escaped delimiters, `$` and `\Z` before a final
/// newline, a literal `[`, `&` or `~` inside a class.
fn translate_pcre(body: &str, delimiter: char, dollar_is_end: bool) -> String {
    const RUST_META: &str = "\\.+*?()|[]{}^$#&-~";
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    let mut in_class = false;
    let mut class_start = false;

    while let Some(c) = chars.next() {
        let at_class_start = std::mem::take(&mut class_start);
        match c {
            '\\' => match chars.next() {
                Some('Z') => out.push_str(r"(?:\n?\z)"),
                Some(next) if next.is_ascii_punctuation() || next == delimiter => {
                    if RUST_META.contains(next) {
                        out.push('\\');
                    }
                    out.push(next);
                }
                Some(next) => {
                    out.push('\\');
                    out.push(next);
                }
                None => out.push_str(r"\\"),
            },
            '[' if !in_class => {
                in_class = true;
                class_start = true;
                out.push('[');
                if chars.peek() == Some(&'^') {
                    out.push(chars.next().unwrap_or('^'));
                }
                if chars.peek() == Some(&']') {
                    chars.next();
                    out.push_str(r"\]");
                }
            }
            '[' if chars.peek() == Some(&':') => out.push('['),
            '[' | '&' | '~' if in_class => {
                out.push('\\');
                out.push(c);
            }
            ']' if in_class && !at_class_start => {
                in_class = false;
                out.push(']');
            }
            '$' if !in_class && !dollar_is_end => out.push_str(r"(?:\n?\z)"),
            other => out.push(other),
        }
    }

    out
}

// ---------------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------------

/// `strtotime()` + `checkdate()` for the written dates PHP understands: ISO dates with an optional
/// time and zone, `d.m.Y`, `d-m-Y`, `m/d/Y`, `Y/m/d`, `Ymd` and English month names.
fn is_date(text: &str) -> bool {
    static FORMS: OnceLock<Vec<Regex>> = OnceLock::new();
    const TIME: &str =
        r"(?:[T ](?P<h>\d{1,2}):(?P<i>\d{2})(?::(?P<s>\d{2})(?:\.\d+)?)?(?:\s*(?:Z|[+-]\d{2}(?::?\d{2})?))?)?";
    let forms = FORMS.get_or_init(|| {
        [
            r"(?P<y>\d{4})-(?P<m>\d{1,2})-(?P<d>\d{1,2})",
            r"(?P<y>\d{4})/(?P<m>\d{1,2})/(?P<d>\d{1,2})",
            r"(?P<d>\d{1,2})\.(?P<m>\d{1,2})\.(?P<y>\d{4})",
            r"(?P<d>\d{1,2})-(?P<m>\d{1,2})-(?P<y>\d{4})",
            r"(?P<m>\d{1,2})/(?P<d>\d{1,2})/(?P<y>\d{4})",
            r"(?P<d>\d{1,2})\.? (?P<month>[A-Za-z]+)\.? (?P<y>\d{4})",
            r"(?P<month>[A-Za-z]+)\.? (?P<d>\d{1,2})(?:st|nd|rd|th)?,? (?P<y>\d{4})",
        ]
        .iter()
        .map(|date| Regex::new(&format!("^{date}{TIME}$")).expect("valid date regex"))
        .chain([Regex::new(r"^(?P<y>\d{4})(?P<m>\d{2})(?P<d>\d{2})$").expect("valid date regex")])
        .collect()
    });

    let text = text.trim();
    let Some(captures) = forms.iter().find_map(|form| form.captures(text)) else {
        return false;
    };
    let number = |name: &str| captures.name(name).map(|m| m.as_str().parse::<i64>().unwrap_or(-1));
    let month = match captures.name("month") {
        Some(name) => month_number(name.as_str()),
        None => number("m"),
    };

    let time_valid = number("h").is_none_or(|h| h <= 24)
        && number("i").is_none_or(|i| i <= 59)
        && number("s").is_none_or(|s| s <= 60);

    match (number("y"), month, number("d")) {
        (Some(year), Some(month), Some(day)) => time_valid && checkdate(year, month, day),
        _ => false,
    }
}

fn month_number(name: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let name = name.to_ascii_lowercase();
    let position = MONTHS.iter().position(|month| {
        *month == name || (name.len() == 3 && month.starts_with(&name)) || (name == "sept" && *month == "september")
    })?;
    Some(position as i64 + 1)
}

fn checkdate(year: i64, month: i64, day: i64) -> bool {
    (1..=32767).contains(&year) && (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `DateTime::createFromFormat('!' . $format, $value)` and `$date->format($format) == $value`.
fn matches_date_format(value: &str, format: &str) -> bool {
    let Some(date) = parse_date_format(value, format) else {
        return false;
    };
    let Some(formatted) = format_date(&date, format) else {
        return false;
    };

    if is_numeric_string(&formatted) && is_numeric_string(value) {
        return formatted.trim().parse::<f64>().ok() == value.trim().parse::<f64>().ok();
    }
    formatted == value
}

#[derive(Default)]
struct DateParts {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    micro: i64,
}

fn parse_date_format(value: &str, format: &str) -> Option<DateParts> {
    let mut date = DateParts {
        year: 1970,
        month: 1,
        day: 1,
        ..DateParts::default()
    };
    let mut meridian: Option<bool> = None;
    let mut twelve_hour = false;
    let mut rest = value;
    let mut format_chars = format.chars();

    while let Some(c) = format_chars.next() {
        match c {
            'd' | 'j' => date.day = take_digits(&mut rest, 1, 2)?,
            'm' | 'n' => date.month = take_digits(&mut rest, 1, 2)?,
            'Y' => date.year = take_digits(&mut rest, 1, 4)?,
            'y' => {
                let year = take_digits(&mut rest, 2, 2)?;
                date.year = if year < 70 { 2000 + year } else { 1900 + year };
            }
            'H' | 'G' => date.hour = take_digits(&mut rest, 1, 2)?,
            'h' | 'g' => {
                date.hour = take_digits(&mut rest, 1, 2)?;
                twelve_hour = true;
                if date.hour > 12 {
                    return None;
                }
            }
            'i' => date.minute = take_digits(&mut rest, 2, 2)?,
            's' => date.second = take_digits(&mut rest, 2, 2)?,
            'v' => date.micro = take_digits(&mut rest, 3, 3)? * 1000,
            'u' => {
                let digits = rest.bytes().take(6).take_while(u8::is_ascii_digit).count();
                date.micro = take_digits(&mut rest, 1, 6)? * 10_i64.pow(6 - digits as u32);
            }
            'A' | 'a' => {
                let lower = rest.get(..2)?.to_ascii_lowercase();
                meridian = Some(match lower.as_str() {
                    "am" => false,
                    "pm" => true,
                    _ => return None,
                });
                rest = &rest[2..];
            }
            'M' | 'F' => {
                let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
                date.month = month_number(&rest[..letters])?;
                rest = &rest[letters..];
            }
            '!' | '|' => {}
            '?' => {
                let next = rest.chars().next()?;
                rest = &rest[next.len_utf8()..];
            }
            '\\' => rest = rest.strip_prefix(format_chars.next()?)?,
            c if c.is_ascii_alphabetic() => return None,
            literal => rest = rest.strip_prefix(literal)?,
        }
    }
    if !rest.is_empty() {
        return None;
    }

    if twelve_hour && let Some(pm) = meridian {
        date.hour = date.hour % 12 + if pm { 12 } else { 0 };
    }

    Some(normalize(date))
}

fn take_digits(rest: &mut &str, min: usize, max: usize) -> Option<i64> {
    let count = rest.bytes().take(max).take_while(u8::is_ascii_digit).count();
    if count < min {
        return None;
    }
    let number = rest[..count].parse().ok()?;
    *rest = &rest[count..];
    Some(number)
}

/// Rolls overflowing fields over the way PHP does: the 30th of February is the 1st of March.
fn normalize(date: DateParts) -> DateParts {
    let months = date.year * 12 + date.month - 1;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    let seconds = date.hour * 3600 + date.minute * 60 + date.second;
    let days = days_from_civil(year, month, 1) + date.day - 1 + seconds.div_euclid(86_400);
    let seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);

    DateParts {
        year,
        month,
        day,
        hour: seconds / 3600,
        minute: seconds % 3600 / 60,
        second: seconds % 60,
        micro: date.micro,
    }
}

fn format_date(date: &DateParts, format: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut out = String::new();
    let mut chars = format.chars();
    let twelve = if date.hour % 12 == 0 { 12 } else { date.hour % 12 };
    let month_name = MONTHS[(date.month - 1) as usize];

    while let Some(c) = chars.next() {
        match c {
            'd' => out.push_str(&format!("{:02}", date.day)),
            'j' => out.push_str(&date.day.to_string()),
            'm' => out.push_str(&format!("{:02}", date.month)),
            'n' => out.push_str(&date.month.to_string()),
            'Y' => out.push_str(&format!("{:04}", date.year)),
            'y' => out.push_str(&format!("{:02}", date.year.rem_euclid(100))),
            'H' => out.push_str(&format!("{:02}", date.hour)),
            'G' => out.push_str(&date.hour.to_string()),
            'h' => out.push_str(&format!("{twelve:02}")),
            'g' => out.push_str(&twelve.to_string()),
            'i' => out.push_str(&format!("{:02}", date.minute)),
            's' => out.push_str(&format!("{:02}", date.second)),
            'v' => out.push_str(&format!("{:03}", date.micro / 1000)),
            'u' => out.push_str(&format!("{:06}", date.micro)),
            'A' => out.push_str(if date.hour < 12 { "AM" } else { "PM" }),
            'a' => out.push_str(if date.hour < 12 { "am" } else { "pm" }),
            'F' => out.push_str(month_name),
            'M' => out.push_str(&month_name[..3]),
            '!' | '|' => {}
            '\\' => out.push(chars.next()?),
            c if c.is_ascii_alphabetic() => return None,
            literal => out.push(literal),
        }
    }

    Some(out)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// Every expectation is what Laravel answered for the same case (`php artisan tinker`, noerd-php).
#[cfg(test)]
mod tests {
    use super::*;

    fn strings(value: &Value) -> HashMap<String, String> {
        value
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn check(case: &str, expected: &str) {
        let case: Value = serde_json::from_str(case).expect("valid case");
        let rules: Vec<(String, Vec<Rule>)> = case["rules"]
            .as_object()
            .expect("rules")
            .iter()
            .map(|(key, rules)| {
                let rules = rules.as_array().expect("rule list").iter().map(|rule| {
                    let rule = rule.as_str().expect("rule string");
                    Rule::parse(rule).unwrap_or_else(|| panic!("unparsed rule {rule}"))
                });
                (key.clone(), rules.collect())
            })
            .collect();
        let locale = case["locale"].as_str().unwrap_or("en");

        let actual = match validate(
            &case["data"],
            &rules,
            &strings(&case["messages"]),
            &strings(&case["attributes"]),
            locale,
        ) {
            Ok(validated) => serde_json::json!({ "validated": validated }),
            Err(errors) => serde_json::json!({ "errors": errors }),
        };
        let expected: Value = serde_json::from_str(expected).expect("valid expectation");

        assert_eq!(
            serde_json::to_string(&actual).unwrap(),
            serde_json::to_string(&expected).unwrap()
        );
    }

    /// Pass or fail of single values, as Laravel judged them.
    #[test]
    fn format_rules_match_php() {
        let table: &[(&str, &str, bool)] = &[
            ("email", "a@b.de", true),
            ("email", "a@b", true),
            ("email", "a.b@c.de", true),
            ("email", ".a@b.de", false),
            ("email", "a..b@c.de", false),
            ("email", "a@-b.de", false),
            ("email", "a@b-.de", false),
            ("email", "a@b..de", false),
            ("email", "a@b.de.", false),
            ("email", "\"a b\"@c.de", true),
            ("email", "ä@ö.de", true),
            ("email", "a@[127.0.0.1]", true),
            ("email", "a@b_c.de", false),
            ("email", "a b@c.de", false),
            (
                "email",
                "a@xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.de",
                false,
            ),
            ("email", "@b.de", false),
            ("email", "a@", false),
            ("email", "a@b@c.de", false),
            ("email", "a+tag@b.de", true),
            (
                "email",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa@b.de",
                true,
            ),
            ("email", "a@b.d-e", true),
            ("email", "a@localhost.", false),
            ("email", "a@b.de ", false),
            ("email", "a@b.c-d.de", true),
            ("email", "a@1.2", true),
            ("date", "2024-01-15", true),
            ("date", "2024-02-30", false),
            ("date", "2024-13-01", false),
            ("date", "2024-01-15 10:00", true),
            ("date", "2024-01-15T10:00:00Z", true),
            ("date", "2024-01-15T10:00:00+02:00", true),
            ("date", "15.01.2024", true),
            ("date", "01/15/2024", true),
            ("date", "2024/01/15", true),
            ("date", "15-01-2024", true),
            ("date", "now", false),
            ("date", "tomorrow", false),
            ("date", "1 January 2024", true),
            ("date", "abc", false),
            ("date", "", true),
            ("date", "2024-01-15 25:00", false),
            ("date", "2024-1-5", true),
            ("date", "20240115", true),
            ("date", "2024", false),
            ("date", "10:00", false),
            ("date", "2024-01-15 10:00:00.123", true),
            ("url", "https://example.com", true),
            ("url", "http://localhost:8000/a?b=c#d", true),
            ("url", "example.com", false),
            ("url", "https://exa mple.com", false),
            ("url", "ftp://x.y/z", true),
            ("url", "https://example.com/ä", true),
            ("url", "https://example.com\n", true),
            ("url", "https://-a.com", true),
            ("url", "mailto://x", true),
            ("integer", "5", true),
            ("integer", " 5", true),
            ("integer", "5 ", true),
            ("integer", "+5", true),
            ("integer", "-0", true),
            ("integer", "007", false),
            ("integer", "5.0", false),
            ("integer", "1e3", false),
            ("integer", "abc", false),
            ("integer", "", true),
            ("numeric", "5", true),
            ("numeric", " 5", true),
            ("numeric", "5 ", true),
            ("numeric", "5.", true),
            ("numeric", ".5", true),
            ("numeric", "1e3", true),
            ("numeric", "0x1A", false),
            ("numeric", "abc", false),
            ("numeric", " ", true),
            ("numeric", "-1.5e-3", true),
        ];

        for (rule, value, passes) in table {
            let rules = vec![("v".to_string(), vec![Rule::parse(rule).expect("rule")])];
            let data = serde_json::json!({ "v": value });
            let result = validate(&data, &rules, &HashMap::new(), &HashMap::new(), "en");
            assert_eq!(result.is_ok(), *passes, "{rule} {value:?}");
        }
    }

    #[test]
    fn parses_string_rules() {
        assert_eq!(Rule::parse("max:255"), Some(Rule::Max(255.0)));
        assert_eq!(Rule::parse("size:2"), Some(Rule::Size(2.0)));
        assert_eq!(
            Rule::parse("date_format:H:i,H:i:s"),
            Some(Rule::DateFormat(vec!["H:i".into(), "H:i:s".into()]))
        );
        assert_eq!(Rule::parse("regex:/^a,b$/u"), Some(Rule::Regex("/^a,b$/u".into())));
        assert_eq!(
            Rule::parse(r#"in:"a","b""c""#),
            Some(Rule::In(vec!["a".into(), "b\"c".into()]))
        );
        assert_eq!(Rule::parse("in:a,b"), Some(Rule::In(vec!["a".into(), "b".into()])));
        assert_eq!(Rule::parse("int"), Some(Rule::Integer));
        assert_eq!(Rule::parse("max:abc"), None);
        assert_eq!(Rule::parse("unknown_rule"), None);
    }

    #[test]
    fn required_missing_en() {
        check(
            r##"{"name":"required_missing_en","data":{},"rules":{"name":["required","string","max:255"]}}"##,
            r##"{"errors":{"name":["The name field is required."]}}"##,
        );
    }

    #[test]
    fn required_missing_de() {
        check(
            r##"{"name":"required_missing_de","data":{},"rules":{"name":["required","string","max:255"]},"locale":"de"}"##,
            r##"{"errors":{"name":["Das Feld name ist erforderlich."]}}"##,
        );
    }

    #[test]
    fn required_empty_and_blank() {
        check(
            r##"{"name":"required_empty_and_blank","data":{"a":"","b":"   ","c":[]},"rules":{"a":["required"],"b":["required"],"c":["required"]},"locale":"de"}"##,
            r##"{"errors":{"a":["Das Feld a ist erforderlich."],"b":["Das Feld b ist erforderlich."],"c":["Das Feld c ist erforderlich."]}}"##,
        );
    }

    #[test]
    fn nullable_null_skips_rules() {
        check(
            r##"{"name":"nullable_null_skips_rules","data":{"name":null,"note":"  "},"rules":{"name":["nullable","string","max:3"],"note":["nullable","string","max:1"]}}"##,
            r##"{"validated":{"name":null,"note":"  "}}"##,
        );
    }

    #[test]
    fn null_without_nullable_fails_type() {
        check(
            r##"{"name":"null_without_nullable_fails_type","data":{"name":null,"age":null},"rules":{"name":["string"],"age":["integer","min:3"]},"locale":"de"}"##,
            r##"{"errors":{"name":["Das Feld name muss ein Text sein."],"age":["Das Feld age muss eine ganze Zahl sein.","Das Feld age muss mindestens 3 sein."]}}"##,
        );
    }

    #[test]
    fn string_on_number() {
        check(
            r##"{"name":"string_on_number","data":{"name":5},"rules":{"name":["required","string"]}}"##,
            r##"{"errors":{"name":["The name field must be a string."]}}"##,
        );
    }

    #[test]
    fn max_string_multibyte() {
        check(
            r##"{"name":"max_string_multibyte","data":{"name":"Hällo!"},"rules":{"name":["string","max:5"]},"locale":"de"}"##,
            r##"{"errors":{"name":["Das Feld name darf höchstens 5 Zeichen lang sein."]}}"##,
        );
    }

    #[test]
    fn max_string_multibyte_pass() {
        check(
            r##"{"name":"max_string_multibyte_pass","data":{"name":"Hällo"},"rules":{"name":["string","max:5"]}}"##,
            r##"{"validated":{"name":"Hällo"}}"##,
        );
    }

    #[test]
    fn max_numeric() {
        check(
            r##"{"name":"max_numeric","data":{"amount":7,"price":"12.5"},"rules":{"amount":["numeric","max:5"],"price":["numeric","max:10"]}}"##,
            r##"{"errors":{"amount":["The amount field must not be greater than 5."],"price":["The price field must not be greater than 10."]}}"##,
        );
    }

    #[test]
    fn max_numeric_de() {
        check(
            r##"{"name":"max_numeric_de","data":{"amount":7},"rules":{"amount":["integer","max:5"]},"locale":"de"}"##,
            r##"{"errors":{"amount":["Das Feld amount darf höchstens 5 sein."]}}"##,
        );
    }

    #[test]
    fn max_number_without_numeric_rule() {
        check(
            r##"{"name":"max_number_without_numeric_rule","data":{"code":12345},"rules":{"code":["max:3"]}}"##,
            r##"{"errors":{"code":["The code field must not be greater than 3 characters."]}}"##,
        );
    }

    #[test]
    fn size_string_de() {
        check(
            r##"{"name":"size_string_de","data":{"country":"DEU"},"rules":{"country":["nullable","string","size:2"]},"locale":"de"}"##,
            r##"{"errors":{"country":["Das Feld country muss 2 Zeichen lang sein."]}}"##,
        );
    }

    #[test]
    fn size_array() {
        check(
            r##"{"name":"size_array","data":{"tags":["a"]},"rules":{"tags":["array","size:2"]},"locale":"de"}"##,
            r##"{"errors":{"tags":["Das Feld tags muss 2 Einträge enthalten."]}}"##,
        );
    }

    #[test]
    fn min_string() {
        check(
            r##"{"name":"min_string","data":{"name":"ab"},"rules":{"name":["required","string","min:3"]},"locale":"de"}"##,
            r##"{"errors":{"name":["Das Feld name muss mindestens 3 Zeichen lang sein."]}}"##,
        );
    }

    #[test]
    fn between_numeric() {
        check(
            r##"{"name":"between_numeric","data":{"qty":11,"text":"x"},"rules":{"qty":["numeric","between:1,10"],"text":["between:2,4"]}}"##,
            r##"{"errors":{"qty":["The qty field must be between 1 and 10."],"text":["The text field must be between 2 and 4 characters."]}}"##,
        );
    }

    #[test]
    fn in_fails_en_de() {
        check(
            r##"{"name":"in_fails_en_de","data":{"status":"c"},"rules":{"status":["required","in:a,b"]},"locale":"de"}"##,
            r##"{"errors":{"status":["Der gewählte Wert für status ist ungültig."]}}"##,
        );
    }

    #[test]
    fn in_quoted_passes() {
        check(
            r##"{"name":"in_quoted_passes","data":{"status":"b \"x\"","n":1},"rules":{"status":["in:\"a\",\"b \"\"x\"\"\""],"n":["in:\"1\",\"2\""]}}"##,
            r##"{"validated":{"status":"b \"x\"","n":1}}"##,
        );
    }

    #[test]
    fn in_array_value() {
        check(
            r##"{"name":"in_array_value","data":{"tags":["a","z"],"ok":["a","b"]},"rules":{"tags":["array","in:a,b"],"ok":["array","in:a,b"]}}"##,
            r##"{"errors":{"tags":["The selected tags is invalid."]}}"##,
        );
    }

    #[test]
    fn regex_fail_pass() {
        check(
            r##"{"name":"regex_fail_pass","data":{"slug":"Abc","code":"abc"},"rules":{"slug":["regex:/^[a-z]+$/u"],"code":["regex:/^[a-z]+$/u"]},"locale":"de"}"##,
            r##"{"errors":{"slug":["Das Format des Feldes slug ist ungültig."]}}"##,
        );
    }

    #[test]
    fn regex_escaped_delimiter() {
        check(
            r##"{"name":"regex_escaped_delimiter","data":{"a":"2024/01","b":"2024-01","c":"abc\n"},"rules":{"a":["regex:/^\\d{4}\\/\\d{2}$/u"],"b":["regex:/^\\d{4}\\/\\d{2}$/u"],"c":["regex:/^abc$/"]}}"##,
            r##"{"errors":{"b":["The b field format is invalid."]}}"##,
        );
    }

    #[test]
    fn date_rule() {
        check(
            r##"{"name":"date_rule","data":{"a":"2024-01-15","b":"2024-02-30","c":"15.01.2024","d":"tomorrow","e":"2024-01-15T10:00:00+02:00"},"rules":{"a":["date"],"b":["date"],"c":["date"],"d":["date"],"e":["date"]},"locale":"de"}"##,
            r##"{"errors":{"b":["Das Feld b muss ein gültiges Datum sein."],"d":["Das Feld d muss ein gültiges Datum sein."]}}"##,
        );
    }

    #[test]
    fn date_format_ymd() {
        check(
            r##"{"name":"date_format_ymd","data":{"a":"2024-02-30","b":"2024-02-29","c":"2024-2-29","d":"24.12.2024"},"rules":{"a":["date_format:Y-m-d"],"b":["date_format:Y-m-d"],"c":["date_format:Y-m-d"],"d":["date_format:d.m.Y"]}}"##,
            r##"{"errors":{"a":["The a field must match the format Y-m-d."],"c":["The c field must match the format Y-m-d."]}}"##,
        );
    }

    #[test]
    fn date_format_time() {
        check(
            r##"{"name":"date_format_time","data":{"a":"10:30:15","b":"25:00","c":"9:30","d":"09:30"},"rules":{"a":["date_format:H:i,H:i:s"],"b":["date_format:H:i,H:i:s"],"c":["date_format:H:i,H:i:s"],"d":["date_format:H:i,H:i:s"]},"locale":"de"}"##,
            r##"{"errors":{"b":["Das Feld b muss dem Format H:i entsprechen."],"c":["Das Feld c muss dem Format H:i entsprechen."]}}"##,
        );
    }

    #[test]
    fn email_en_de() {
        check(
            r##"{"name":"email_en_de","data":{"a":"no-at","b":"a@b.de","c":"a@b_c.de","d":"ä@ö.de"},"rules":{"a":["email"],"b":["email"],"c":["email"],"d":["email"]},"locale":"de"}"##,
            r##"{"errors":{"a":["Das Feld a muss eine gültige E-Mail-Adresse sein."],"c":["Das Feld c muss eine gültige E-Mail-Adresse sein."]}}"##,
        );
    }

    #[test]
    fn email_en() {
        check(
            r##"{"name":"email_en","data":{"email":"x@"},"rules":{"email":["required","email","max:255"]}}"##,
            r##"{"errors":{"email":["The email field must be a valid email address."]}}"##,
        );
    }

    #[test]
    fn url_uuid() {
        check(
            r##"{"name":"url_uuid","data":{"site":"example.com","ok":"https://example.com/a?b=c#d","id":"not-a-uuid","id2":"123e4567-e89b-12d3-a456-426614174000"},"rules":{"site":["url"],"ok":["url"],"id":["uuid"],"id2":["uuid"]}}"##,
            r##"{"errors":{"site":["The site field must be a valid URL."],"id":["The id field must be a valid UUID."]}}"##,
        );
    }

    #[test]
    fn url_uuid_de() {
        check(
            r##"{"name":"url_uuid_de","data":{"site":"exa mple.com","id":"123e4567-e89b-12d3-a456-42661417400Z"},"rules":{"site":["url"],"id":["uuid"]},"locale":"de"}"##,
            r##"{"errors":{"site":["Das Feld site muss eine gültige URL sein."],"id":["Das Feld id muss eine gültige UUID sein."]}}"##,
        );
    }

    #[test]
    fn integer_numeric() {
        check(
            r##"{"name":"integer_numeric","data":{"a":"1.5","b":"abc","c":"007","d":" 42 ","e":true,"f":"1e3"},"rules":{"a":["integer"],"b":["numeric"],"c":["integer"],"d":["integer"],"e":["integer"],"f":["numeric"]},"locale":"de"}"##,
            r##"{"errors":{"a":["Das Feld a muss eine ganze Zahl sein."],"b":["Das Feld b muss eine Zahl sein."],"c":["Das Feld c muss eine ganze Zahl sein."]}}"##,
        );
    }

    #[test]
    fn boolean_rule() {
        check(
            r##"{"name":"boolean_rule","data":{"a":"yes","b":1,"c":"0","d":true,"e":2},"rules":{"a":["boolean"],"b":["boolean"],"c":["boolean"],"d":["boolean"],"e":["boolean"]}}"##,
            r##"{"errors":{"a":["The a field must be true or false."],"e":["The e field must be true or false."]}}"##,
        );
    }

    #[test]
    fn custom_attributes_de() {
        check(
            r##"{"name":"custom_attributes_de","data":{},"rules":{"first_name":["required"],"last_name":["required"]},"attributes":{"first_name":"Vorname"},"locale":"de"}"##,
            r##"{"errors":{"first_name":["Das Feld Vorname ist erforderlich."],"last_name":["Das Feld last name ist erforderlich."]}}"##,
        );
    }

    #[test]
    fn camel_case_attribute() {
        check(
            r##"{"name":"camel_case_attribute","data":{"firstName":5,"URL":5},"rules":{"firstName":["string"],"URL":["string"]}}"##,
            r##"{"errors":{"firstName":["The first name field must be a string."],"URL":["The u r l field must be a string."]}}"##,
        );
    }

    #[test]
    fn custom_messages() {
        check(
            r##"{"name":"custom_messages","data":{"name":"","title":"abcdef"},"rules":{"name":["required"],"title":["max:3"]},"messages":{"name.required":"Bitte Namen angeben","max":"Zu lang: :Attribute darf :max haben"}}"##,
            r##"{"errors":{"name":["Bitte Namen angeben"],"title":["Zu lang: Title darf 3 haben"]}}"##,
        );
    }

    #[test]
    fn custom_message_for_attribute() {
        check(
            r##"{"name":"custom_message_for_attribute","data":{"code":"x"},"rules":{"code":["integer","min:3"]},"messages":{"code":"Code falsch: :attribute"}}"##,
            r##"{"errors":{"code":["Code falsch: code"]}}"##,
        );
    }

    #[test]
    fn wildcard_errors() {
        check(
            r##"{"name":"wildcard_errors","data":{"positions":[{"amount":1},{"name":"x"},{"amount":"x"}]},"rules":{"positions":["required","array"],"positions.*.amount":["required","numeric"]}}"##,
            r##"{"errors":{"positions.1.amount":["The positions.1.amount field is required."],"positions.2.amount":["The positions.2.amount field must be a number."]}}"##,
        );
    }

    #[test]
    fn wildcard_custom_attribute_de() {
        check(
            r##"{"name":"wildcard_custom_attribute_de","data":{"positions":[{"amount":"x"},{}]},"rules":{"positions.*.amount":["required","numeric"]},"attributes":{"positions.*.amount":"Betrag"},"locale":"de"}"##,
            r##"{"errors":{"positions.0.amount":["Das Feld Betrag muss eine Zahl sein."],"positions.1.amount":["Das Feld Betrag ist erforderlich."]}}"##,
        );
    }

    #[test]
    fn wildcard_custom_message() {
        check(
            r##"{"name":"wildcard_custom_message","data":{"positions":[{"amount":1},{}]},"rules":{"positions.*.amount":["required"]},"messages":{"positions.*.amount.required":"Betrag in Position :position fehlt (:index)"}}"##,
            r##"{"errors":{"positions.1.amount":["Betrag in Position 2 fehlt (1)"]}}"##,
        );
    }

    #[test]
    fn wildcard_order_after_explicit() {
        check(
            r##"{"name":"wildcard_order_after_explicit","data":{"items":[{"q":null}],"title":null},"rules":{"items.*.q":["required"],"title":["required"]}}"##,
            r##"{"errors":{"title":["The title field is required."],"items.0.q":["The items.0.q field is required."]}}"##,
        );
    }

    #[test]
    fn wildcard_scalar_elements() {
        check(
            r##"{"name":"wildcard_scalar_elements","data":{"tags":["a",5,null]},"rules":{"tags.*":["string","max:1"]}}"##,
            r##"{"errors":{"tags.1":["The tags.1 field must be a string."],"tags.2":["The tags.2 field must be a string."]}}"##,
        );
    }

    #[test]
    fn nested_validated() {
        check(
            r##"{"name":"nested_validated","data":{"address":{"city":"Kiel","zip":"24103"},"extra":1,"name":"A"},"rules":{"name":["required"],"address":["array"],"address.city":["string"]}}"##,
            r##"{"validated":{"name":"A","address":{"city":"Kiel"}}}"##,
        );
    }

    #[test]
    fn nested_validated_without_parent_rule() {
        check(
            r##"{"name":"nested_validated_without_parent_rule","data":{"address":{"city":"Kiel","zip":"24103"}},"rules":{"address.city":["string"],"address.street":["nullable","string"]}}"##,
            r##"{"validated":{"address":{"city":"Kiel"}}}"##,
        );
    }

    #[test]
    fn wildcard_validated() {
        check(
            r##"{"name":"wildcard_validated","data":{"positions":[{"amount":1,"x":2},{"amount":"3","x":4}],"note":"n"},"rules":{"positions":["array"],"positions.*.amount":["numeric"]}}"##,
            r##"{"validated":{"positions":[{"amount":1},{"amount":"3"}]}}"##,
        );
    }

    #[test]
    fn array_without_children_kept_whole() {
        check(
            r##"{"name":"array_without_children_kept_whole","data":{"meta":{"a":1,"b":[1,2]},"list":{"0":"x","1":"y"},"empty":{}},"rules":{"meta":["array"],"list":["array"],"empty":["array"]}}"##,
            r##"{"validated":{"meta":{"a":1,"b":[1,2]},"list":["x","y"],"empty":[]}}"##,
        );
    }

    #[test]
    fn parent_without_array_rule_kept_whole() {
        check(
            r##"{"name":"parent_without_array_rule_kept_whole","data":{"address":{"city":"Kiel","zip":"1"}},"rules":{"address":["nullable"],"address.city":["string"]}}"##,
            r##"{"validated":{"address":{"city":"Kiel","zip":"1"}}}"##,
        );
    }

    #[test]
    fn sometimes_rules() {
        check(
            r##"{"name":"sometimes_rules","data":{"b":"","c":{"d":["x"]}},"rules":{"a":["sometimes","required"],"b":["sometimes","required"],"c.d":["sometimes","string"]}}"##,
            r##"{"errors":{"b":["The b field is required."],"c.d":["The c.d field must be a string."]}}"##,
        );
    }

    #[test]
    fn required_without() {
        check(
            r##"{"name":"required_without","data":{"email":null},"rules":{"email":["required_without:phone,mobile_phone"],"phone":["nullable"]},"locale":"de"}"##,
            r##"{"errors":{"email":["Das Feld email ist erforderlich, wenn phone / mobile phone nicht vorhanden ist."]}}"##,
        );
    }

    #[test]
    fn required_with_en() {
        check(
            r##"{"name":"required_with_en","data":{"street":"x"},"rules":{"city":["required_with:street"]}}"##,
            r##"{"errors":{"city":["The city field is required when street is present."]}}"##,
        );
    }

    #[test]
    fn filled_present() {
        check(
            r##"{"name":"filled_present","data":{"a":null},"rules":{"a":["filled"],"b":["present"],"c":["filled"]},"locale":"de"}"##,
            r##"{"errors":{"a":["Das Feld a muss einen Wert haben."],"b":["Das Feld b muss vorhanden sein."]}}"##,
        );
    }

    #[test]
    fn many_failures_one_field() {
        check(
            r##"{"name":"many_failures_one_field","data":{"email":123456},"rules":{"email":["string","email","max:5"]},"locale":"de"}"##,
            r##"{"errors":{"email":["Das Feld email muss ein Text sein.","Das Feld email muss eine gültige E-Mail-Adresse sein.","Das Feld email darf höchstens 5 Zeichen lang sein."]}}"##,
        );
    }

    #[test]
    fn numeric_non_numeric_max() {
        check(
            r##"{"name":"numeric_non_numeric_max","data":{"price":"abc"},"rules":{"price":["nullable","numeric","max:10","min:1"]}}"##,
            r##"{"errors":{"price":["The price field must be a number."]}}"##,
        );
    }

    #[test]
    fn list_rule() {
        check(
            r##"{"name":"list_rule","data":{"a":{"x":1},"b":["x"]},"rules":{"a":["list"],"b":["list"]},"locale":"de"}"##,
            r##"{"errors":{"a":["Das Feld a muss eine Liste sein."]}}"##,
        );
    }

    #[test]
    fn locale_fallback_fr() {
        check(
            r##"{"name":"locale_fallback_fr","data":{},"rules":{"name":["required"]},"locale":"fr"}"##,
            r##"{"errors":{"name":["The name field is required."]}}"##,
        );
    }

    #[test]
    fn validated_passes_scalars() {
        check(
            r##"{"name":"validated_passes_scalars","data":{"n":"5","f":1.5,"b":false,"s":"x","skip":1},"rules":{"n":["integer"],"f":["numeric"],"b":["boolean"],"s":["string"],"missing":["nullable"]}}"##,
            r##"{"validated":{"n":"5","f":1.5,"b":false,"s":"x"}}"##,
        );
    }

    #[test]
    fn bail_stops() {
        check(
            r##"{"name":"bail_stops","data":{"x":5},"rules":{"x":["bail","string","max:0","email"]}}"##,
            r##"{"errors":{"x":["The x field must be a string."]}}"##,
        );
    }

    #[test]
    fn not_in_rule() {
        check(
            r##"{"name":"not_in_rule","data":{"x":"a"},"rules":{"x":["not_in:a,b"]}}"##,
            r##"{"errors":{"x":["The selected x is invalid."]}}"##,
        );
    }

    #[test]
    fn integer_size_decimal_param() {
        check(
            r##"{"name":"integer_size_decimal_param","data":{"x":3},"rules":{"x":["numeric","min:3.5","max:2.25"]},"locale":"de"}"##,
            r##"{"errors":{"x":["Das Feld x muss mindestens 3.5 sein.","Das Feld x darf höchstens 2.25 sein."]}}"##,
        );
    }
}

/// The message of the rule $key for $attribute (`__('validation.unique')`), for a rule the validator does not run
/// itself (a lookup in the database).
pub fn line(locale: &str, key: &str, attribute: &str) -> String {
    let lang = lang(locale);
    let name = lang
        .get("attributes")
        .and_then(|attributes| attributes.get(attribute))
        .and_then(Value::as_str)
        .map_or_else(|| attribute.replace('_', " "), str::to_owned);
    let message = lang.get(key).and_then(Value::as_str).unwrap_or(key);
    strtr(message, &[(":attribute", &name), (":ATTRIBUTE", &name.to_uppercase()), (":Attribute", &ucfirst(&name))])
}
