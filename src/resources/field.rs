//! A field of a resource (PHP `Field`): its type, its flags, and the
//! validation rules a write of it is checked with.

use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    String,
    Integer,
    Number,
    Boolean,
    Date,
    DateTime,
    Enum,
    Reference,
    Object,
    Map,
    List,
    Mixed,
}

impl FieldType {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "string" => Self::String,
            "integer" => Self::Integer,
            "number" => Self::Number,
            "boolean" => Self::Boolean,
            "date" => Self::Date,
            "datetime" => Self::DateTime,
            "enum" => Self::Enum,
            "reference" => Self::Reference,
            "object" => Self::Object,
            "map" => Self::Map,
            "list" => Self::List,
            "mixed" => Self::Mixed,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::DateTime => "datetime",
            Self::Enum => "enum",
            Self::Reference => "reference",
            Self::Object => "object",
            Self::Map => "map",
            Self::List => "list",
            Self::Mixed => "mixed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: FieldType,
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
    pub options: Option<String>,
    pub rules: Vec<String>,
}

impl Field {
    pub fn new(name: impl Into<String>, ty: FieldType) -> Self {
        Self {
            name: name.into(),
            ty,
            values: Vec::new(),
            children: Vec::new(),
            reference: None,
            required: false,
            nullable: false,
            create_only: false,
            read_only: false,
            write_only: false,
            sortable: false,
            filterable: false,
            description: String::new(),
            options: None,
            rules: Vec::new(),
        }
    }

    pub fn integer(name: impl Into<String>) -> Self {
        Self::new(name, FieldType::Integer)
    }

    pub fn mixed(name: impl Into<String>) -> Self {
        Self::new(name, FieldType::Mixed)
    }

    pub fn object(name: impl Into<String>, children: Vec<Field>) -> Self {
        let mut field = Self::new(name, FieldType::Object);
        field.children = children;
        field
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

    /// A field from its YAML spec (`{type: string, required: true, max: 20}`).
    pub fn from_spec(name: &str, spec: &Value) -> Result<Self, String> {
        let ty = spec.get("type").and_then(Value::as_str).and_then(FieldType::parse).filter(|ty| *ty != FieldType::Object);
        let Some(ty) = ty else {
            return Err(format!("Field [{name}]: type must be one of string, integer, number, boolean, date, datetime, enum, reference, list, map, mixed."));
        };
        let mut field = Self::new(name, ty);
        if ty == FieldType::Enum {
            field.values = spec.get("values").and_then(Value::as_array).map(|values| values.iter().map(crate::routes::scalar).collect()).unwrap_or_default();
        }
        if ty == FieldType::Reference {
            field.reference = spec.get("resource").and_then(Value::as_str).map(str::to_owned);
        }
        if ty == FieldType::List
            && let Some(children) = spec.get("fields").and_then(Value::as_object)
        {
            for (child, child_spec) in children {
                field.children.push(Self::from_spec(child, child_spec)?);
            }
        }
        let Some(map) = spec.as_object() else {
            return Ok(field);
        };
        for (key, value) in map {
            let on = value.as_bool() == Some(true);
            match key.as_str() {
                "required" => field.required |= on,
                "nullable" => field.nullable |= on,
                "readOnly" => field.read_only |= on,
                "createOnly" => field.create_only |= on,
                "writeOnly" => field.write_only |= on,
                "sortable" => field.sortable |= on,
                "filterable" => field.filterable |= on,
                "description" => field.description = crate::routes::scalar(value),
                "options" => field.options = value.as_str().map(str::to_owned),
                "max" | "min" | "size" => field.rules.push(format!("{key}:{}", crate::routes::scalar(value))),
                "between" => {
                    let bounds: Vec<String> = value.as_array().into_iter().flatten().map(crate::routes::scalar).collect();
                    field.rules.push(format!("between:{}", bounds.join(",")));
                }
                "format" => field.rules.push(crate::routes::scalar(value)),
                "pattern" => field.rules.push(format!("regex:{}", crate::routes::scalar(value))),
                "requiredWithout" => {
                    let names: Vec<String> = match value {
                        Value::Array(items) => items.iter().map(crate::routes::scalar).collect(),
                        other => vec![crate::routes::scalar(other)],
                    };
                    field.rules.push(format!("required_without:{}", names.join(",")));
                }
                "rules" => field.rules.extend(value.as_array().into_iter().flatten().map(crate::routes::scalar)),
                _ => {}
            }
        }
        Ok(field)
    }

    pub fn is_object(&self) -> bool {
        self.ty == FieldType::Object
    }

    /// The validation rules of the field by input path (PHP `validationRules`).
    pub fn validation_rules(&self, creating: bool, prefix: &str) -> Vec<(String, Vec<String>)> {
        let key = format!("{prefix}{}", self.name);
        let mut own: Vec<String> = Vec::new();
        if !creating {
            own.push("sometimes".to_owned());
        }
        own.push(if self.required { "required" } else { "nullable" }.to_owned());
        own.extend(self.type_rules());
        own.extend(self.rules.iter().cloned());
        let mut rules = vec![(key.clone(), own)];
        if self.ty == FieldType::Object {
            for child in &self.children {
                for (path, child_rules) in child.validation_rules(creating, &format!("{key}.")) {
                    if !rules.iter().any(|(known, _)| *known == path) {
                        rules.push((path, child_rules));
                    }
                }
            }
        }
        if self.ty == FieldType::List {
            for child in &self.children {
                for (path, child_rules) in child.validation_rules(true, &format!("{key}.*.")) {
                    if !rules.iter().any(|(known, _)| *known == path) {
                        rules.push((path, child_rules));
                    }
                }
            }
        }
        rules
    }

    fn type_rules(&self) -> Vec<String> {
        match self.ty {
            FieldType::String => vec!["string".to_owned()],
            FieldType::Integer | FieldType::Reference => vec!["integer".to_owned()],
            FieldType::Number => vec!["numeric".to_owned()],
            FieldType::Boolean => vec!["boolean".to_owned()],
            FieldType::Date => vec!["date_format:Y-m-d".to_owned()],
            FieldType::DateTime => vec!["date".to_owned()],
            FieldType::Enum => vec![format!("in:{}", self.values.iter().map(|value| format!("\"{}\"", value.replace('"', "\"\""))).collect::<Vec<_>>().join(","))],
            FieldType::Object | FieldType::Map | FieldType::List => vec!["array".to_owned()],
            FieldType::Mixed => Vec::new(),
        }
    }

    /// The spec of the field as the contract describes it (PHP `toArray`).
    pub fn to_spec(&self) -> Value {
        let mut spec = Map::new();
        spec.insert("type".to_owned(), json!(self.ty.name()));
        if self.ty == FieldType::Enum {
            spec.insert("values".to_owned(), json!(self.values));
        }
        if let Some(reference) = &self.reference {
            spec.insert("resource".to_owned(), json!(reference));
        }
        for (flag, on) in [
            ("required", self.required),
            ("nullable", self.nullable),
            ("readOnly", self.read_only),
            ("createOnly", self.create_only),
            ("writeOnly", self.write_only),
            ("sortable", self.sortable),
            ("filterable", self.filterable),
        ] {
            if on {
                spec.insert(flag.to_owned(), json!(true));
            }
        }
        if !self.description.is_empty() {
            spec.insert("description".to_owned(), json!(self.description));
        }
        if let Some(options) = &self.options {
            spec.insert("options".to_owned(), json!(options));
        }
        for rule in &self.rules {
            let (name, argument) = rule.split_once(':').map_or((rule.as_str(), None), |(name, argument)| (name, Some(argument)));
            match (name, argument) {
                ("max" | "min" | "size", Some(argument)) if !spec.contains_key(name) => {
                    let number = argument.parse::<i64>().map(Value::from).unwrap_or_else(|_| argument.parse::<f64>().map(Value::from).unwrap_or(json!(argument)));
                    spec.insert(name.to_owned(), number);
                }
                ("email" | "url" | "uuid", None) if !spec.contains_key("format") => {
                    spec.insert("format".to_owned(), json!(name));
                }
                ("regex", Some(argument)) if !spec.contains_key("pattern") => {
                    spec.insert("pattern".to_owned(), json!(argument));
                }
                _ => {
                    let rules = spec.entry("rules").or_insert_with(|| json!([]));
                    if let Some(rules) = rules.as_array_mut() {
                        rules.push(json!(rule));
                    }
                }
            }
        }
        if matches!(self.ty, FieldType::Object | FieldType::List) {
            let children: Map<String, Value> = self.children.iter().map(|child| (child.name.clone(), child.to_spec())).collect();
            spec.insert("fields".to_owned(), Value::Object(children));
        }
        Value::Object(spec)
    }

    /// The field as `describe` shows it (PHP `describe`).
    pub fn describe(&self) -> Value {
        let mut out = Map::new();
        out.insert("name".to_owned(), json!(self.name));
        out.insert("type".to_owned(), json!(self.ty.name()));
        for (key, on) in [
            ("required", self.required),
            ("nullable", self.nullable),
            ("read_only", self.read_only),
            ("create_only", self.create_only),
            ("write_only", self.write_only),
            ("sortable", self.sortable),
            ("filterable", self.filterable),
            ("has_options", self.options.is_some()),
        ] {
            if on {
                out.insert(key.to_owned(), json!(true));
            }
        }
        if !self.values.is_empty() {
            out.insert("values".to_owned(), json!(self.values));
        }
        if let Some(reference) = &self.reference {
            out.insert("reference".to_owned(), json!(reference));
        }
        if !self.description.is_empty() {
            out.insert("description".to_owned(), json!(self.description));
        }
        if !self.children.is_empty() {
            out.insert("fields".to_owned(), Value::Array(self.children.iter().map(Field::describe).collect()));
        }
        Value::Object(out)
    }

    /// The type a column filter of the field parses its expression as.
    pub fn filter_type(&self) -> &'static str {
        match self.ty {
            FieldType::Integer | FieldType::Number | FieldType::Reference => "number",
            FieldType::Boolean => "bool",
            FieldType::Date => "date",
            FieldType::DateTime => "datetime",
            FieldType::Enum => "badge",
            _ => "text",
        }
    }
}
