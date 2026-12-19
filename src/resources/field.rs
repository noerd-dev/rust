//! A field of a resource's contract (PHP `Noerd\Resources\Field`): its type,
//! its flags and the validation rules that follow from them.

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

pub const YAML_TYPES: [&str; 12] = ["string", "integer", "number", "boolean", "date", "datetime", "enum", "reference", "list", "map", "file", "mixed"];

pub const YAML_KEYS: [&str; 24] = [
    "type", "values", "resource", "fields", "required", "nullable", "readOnly", "createOnly", "writeOnly", "sortable", "filterable", "description", "options",
    "max", "min", "size", "between", "format", "pattern", "requiredWithout", "rules", "accept", "maxSize", "multiple",
];

#[derive(Clone, Debug, Default)]
pub struct Field {
    pub name: String,
    pub kind: String,
    pub values: Vec<String>,
    pub children: Vec<Field>,
    pub reference: Option<String>,
    pub required: bool,
    pub nullable: bool,
    pub create_only: bool,
    pub read_only: bool,
    pub write_only: bool,
    pub sortable: bool,
    pub filterable: bool,
    pub description: String,
    pub options_name: Option<String>,
    pub rules: Vec<String>,
    pub file_spec: Map<String, Value>,
}

fn number_text(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn strings(value: Option<&Value>, path: &str, key: &str) -> Result<Vec<String>, String> {
    match value {
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|item| match item {
                Value::String(text) => Ok(text.clone()),
                Value::Number(number) => Ok(number.to_string()),
                _ => Err(format!("Field [{path}]: {key} is a list.")),
            })
            .collect(),
        _ => Err(format!("Field [{path}]: {key} is a list.")),
    }
}

impl Field {
    pub fn new(name: &str, kind: &str) -> Self {
        Self { name: name.to_owned(), kind: kind.to_owned(), ..Self::default() }
    }

    pub fn integer(name: &str) -> Self {
        Self::new(name, "integer")
    }

    pub fn object(name: &str, children: Vec<Field>) -> Self {
        Self { children, ..Self::new(name, "object") }
    }

    pub fn mixed(name: &str) -> Self {
        Self::new(name, "mixed")
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn nullable(mut self) -> Self {
        self.nullable = true;
        self
    }

    pub fn optional(mut self) -> Self {
        self.required = false;
        self.nullable = true;
        self
    }

    pub fn with_rules(mut self, rules: impl IntoIterator<Item = String>) -> Self {
        self.rules.extend(rules);
        self
    }

    /// PHP `Field::fromArray()`: a field of a YAML or contract spec.
    pub fn from_spec(name: &str, spec: &Value, path: &str) -> Result<Self, String> {
        let path = if path.is_empty() { name.to_owned() } else { path.to_owned() };
        let Some(spec) = spec.as_object() else {
            return Err(format!("Field [{path}]: a field is a map."));
        };
        let kind = spec.get("type").and_then(Value::as_str).filter(|kind| YAML_TYPES.contains(kind)).ok_or_else(|| {
            format!("Field [{path}]: type must be one of {}.", YAML_TYPES.join(", "))
        })?;
        if let Some(unknown) = spec.keys().find(|key| !YAML_KEYS.contains(&key.as_str())) {
            return Err(format!("Field [{path}]: unknown key [{unknown}]."));
        }

        let mut field = Self::new(name, kind);
        match kind {
            "enum" => field.values = strings(spec.get("values"), &path, "values")?,
            "reference" => {
                field.reference = Some(
                    spec.get("resource")
                        .and_then(Value::as_str)
                        .filter(|resource| !resource.is_empty())
                        .ok_or_else(|| format!("Field [{path}]: a reference names its resource."))?
                        .to_owned(),
                );
            }
            "list" => match spec.get("fields").and_then(Value::as_object).filter(|fields| !fields.is_empty()) {
                Some(fields) => {
                    for (child, child_spec) in fields {
                        field.children.push(Self::from_spec(child, child_spec, &format!("{path}.{child}"))?);
                    }
                }
                None => return Err(format!("Field [{path}]: fields is a map of the child fields by name.")),
            },
            _ => {}
        }

        for (key, value) in spec {
            let flag = value == &Value::Bool(true);
            match key.as_str() {
                "required" => field.required |= flag,
                "nullable" => field.nullable |= flag,
                "readOnly" => field.read_only |= flag,
                "createOnly" => field.create_only |= flag,
                "writeOnly" => field.write_only |= flag,
                "sortable" => field.sortable |= flag,
                "filterable" => field.filterable |= flag,
                "description" => field.description = crate::routes::scalar(value),
                "options" => match value.as_str().filter(|name| !name.is_empty()) {
                    Some(name) => field.options_name = Some(name.to_owned()),
                    None => return Err(format!("Field [{path}]: options names a picklist.")),
                },
                "max" | "min" | "size" => match number_text(value) {
                    Some(number) => field.rules.push(format!("{key}:{number}")),
                    None => return Err(format!("Field [{path}]: {key} is a number.")),
                },
                "between" => match value.as_array().filter(|bounds| bounds.len() == 2) {
                    Some(bounds) => field.rules.push(format!("between:{}", bounds.iter().map(crate::routes::scalar).collect::<Vec<_>>().join(","))),
                    None => return Err(format!("Field [{path}]: between is a list of two numbers.")),
                },
                "format" => match value.as_str() {
                    Some(format @ ("email" | "url" | "uuid")) => field.rules.push(format.to_owned()),
                    _ => return Err(format!("Field [{path}]: format is email, url or uuid.")),
                },
                "pattern" => match value.as_str().filter(|pattern| !pattern.is_empty()) {
                    Some(pattern) => field.rules.push(format!("regex:{pattern}")),
                    None => return Err(format!("Field [{path}]: pattern is a regular expression.")),
                },
                "requiredWithout" => {
                    let names = match value {
                        Value::Array(_) => strings(Some(value), &path, "requiredWithout")?,
                        other => vec![crate::routes::scalar(other)],
                    };
                    field.rules.push(format!("required_without:{}", names.join(",")));
                }
                "rules" => field.rules.extend(strings(Some(value), &path, "rules")?),
                "accept" | "maxSize" | "multiple" => {
                    field.file_spec.insert(key.clone(), value.clone());
                }
                _ => {}
            }
        }

        Ok(field)
    }

    /// The fields of a map of specs by name (PHP `ResourceDefinition::buildFields()`).
    pub fn all_from(specs: &Map<String, Value>) -> Result<Vec<Self>, String> {
        specs.iter().map(|(name, spec)| Self::from_spec(name, spec, "")).collect()
    }

    /// The choices of the field by value and label (PHP `Field::optionsFor()`), from its picklist.
    pub async fn options_for(&self, ctx: &crate::ctx::Ctx) -> laravel::Result<Option<Vec<Value>>> {
        let Some(name) = &self.options_name else { return Ok(None) };
        match crate::picklists::options(name, crate::picklists::PicklistCall::new(ctx)).await? {
            Some(rows) => Ok(Some(crate::picklists::normalize(&Value::Array(rows)))),
            None => Err(crate::error(500, format!("No picklist [{name}] is registered."))),
        }
    }

    pub fn has_options(&self) -> bool {
        self.options_name.is_some()
    }

    /// A copy under another name.
    pub fn renamed(&self, name: &str) -> Self {
        Self { name: name.to_owned(), ..self.clone() }
    }

    /// PHP `Field::readValue()`: what a reader sees of a stored value.
    pub fn read_value(&self, value: Value) -> Value {
        match (&*self.kind, &value) {
            ("date", Value::String(text)) if text.len() >= 10 && text.contains('T') => json!(text[..10].to_owned()),
            _ => value,
        }
    }

    fn presence(&self, creating: bool) -> Vec<String> {
        let mut rules = Vec::new();
        if !creating {
            rules.push("sometimes".to_owned());
        }
        rules.push(if self.required { "required" } else { "nullable" }.to_owned());
        rules
    }

    fn type_rules(&self) -> Vec<String> {
        match &*self.kind {
            "string" => vec!["string".to_owned()],
            "integer" | "reference" => vec!["integer".to_owned()],
            "number" => vec!["numeric".to_owned()],
            "boolean" => vec!["boolean".to_owned()],
            "date" => vec!["date_format:Y-m-d".to_owned()],
            "datetime" => vec!["date".to_owned()],
            "enum" => vec![format!("in:{}", self.values.join(","))],
            "object" | "map" => vec!["array".to_owned()],
            "list" => vec!["list".to_owned()],
            _ => Vec::new(),
        }
    }

    /// PHP `Field::validationRules()`: the rules by input path.
    pub fn validation_rules(&self, creating: bool, prefix: &str) -> IndexMap<String, Vec<String>> {
        let key = format!("{prefix}{}", self.name);
        let mut rules = IndexMap::new();
        rules.insert(key.clone(), [self.presence(creating), self.type_rules(), self.rules.clone()].concat());

        if self.kind == "object" {
            for child in &self.children {
                for (name, child_rules) in child.validation_rules(creating, &format!("{key}.")) {
                    rules.entry(name).or_insert(child_rules);
                }
            }
        }
        if self.kind == "list" {
            for child in &self.children {
                for (name, child_rules) in child.validation_rules(true, &format!("{key}.*.")) {
                    rules.entry(name).or_insert(child_rules);
                }
            }
        }

        rules
    }

    /// PHP `ResourceCall::filterType()`: the column filter kind of the field.
    pub fn filter_type(&self) -> &'static str {
        match &*self.kind {
            "integer" | "number" | "reference" => "number",
            "boolean" => "bool",
            "date" => "date",
            "datetime" => "datetime",
            "enum" => "badge",
            _ => "text",
        }
    }

    /// PHP `Field::describe()`.
    pub fn describe(&self) -> Value {
        let mut out = Map::new();
        out.insert("name".into(), json!(self.name));
        out.insert("type".into(), json!(self.kind));
        for (key, flag) in [
            ("required", self.required),
            ("nullable", self.nullable),
            ("read_only", self.read_only),
            ("create_only", self.create_only),
            ("write_only", self.write_only),
            ("sortable", self.sortable),
            ("filterable", self.filterable),
            ("has_options", self.has_options()),
        ] {
            if flag {
                out.insert(key.into(), json!(true));
            }
        }
        if !self.values.is_empty() {
            out.insert("values".into(), json!(self.values));
        }
        if let Some(reference) = &self.reference {
            out.insert("reference".into(), json!(reference));
        }
        if !self.description.is_empty() {
            out.insert("description".into(), json!(self.description));
        }
        for (key, value) in &self.file_spec {
            out.insert(key.clone(), value.clone());
        }
        if !self.children.is_empty() {
            out.insert("fields".into(), Value::Array(self.children.iter().map(Field::describe).collect()));
        }
        Value::Object(out)
    }
}

/// The paths of $fields (and of the children of an object) $flagged picks (PHP `Resource::flaggedPaths()`).
pub fn flagged_paths(fields: &[Field], flagged: impl Fn(&Field) -> bool) -> Vec<String> {
    let mut paths = Vec::new();
    for field in fields {
        if flagged(field) {
            paths.push(field.name.clone());
        }
        if field.kind == "object" {
            for child in &field.children {
                if flagged(child) {
                    paths.push(format!("{}.{}", field.name, child.name));
                }
            }
        }
    }
    paths
}
