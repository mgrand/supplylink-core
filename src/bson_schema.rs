//! Checks BSON data against schemas.
//!
//! The data is read directly. Converting it to JSON first would lose the types of values and
//! the exact values of numbers.
//!
//! The rules are the same as for JSON wherever the formats have the same kinds of values.
//! The others are in decision 58.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::{fmt, slice};

use bson::raw::{RawArray, RawBsonRef};
use bson::spec::ElementType;
use bson::{Decimal128, RawDocument};
use jsonschema::Validator;
use serde_json::{Map, Value};

use crate::Error;
use crate::schema::{compile, shorten};
use crate::schema_safety::quote;

/// The types that schemas can name.
const TYPES: [(&str, ElementType); 14] = [
    ("double", ElementType::Double),
    ("string", ElementType::String),
    ("object", ElementType::EmbeddedDocument),
    ("array", ElementType::Array),
    ("binData", ElementType::Binary),
    ("objectId", ElementType::ObjectId),
    ("bool", ElementType::Boolean),
    ("date", ElementType::DateTime),
    ("null", ElementType::Null),
    ("regex", ElementType::RegularExpression),
    ("int", ElementType::Int32),
    ("timestamp", ElementType::Timestamp),
    ("long", ElementType::Int64),
    ("decimal", ElementType::Decimal128),
];

const NUMBERS: &[ElementType] = &[
    ElementType::Double,
    ElementType::Int32,
    ElementType::Int64,
    ElementType::Decimal128,
];
const TEXT: &[ElementType] = &[ElementType::String];
const OBJECT: &[ElementType] = &[ElementType::EmbeddedDocument];
const ARRAY: &[ElementType] = &[ElementType::Array];

/// The types that each keyword applies to. Values of other types are not affected by it.
const KEYWORDS: [(&str, &[ElementType]); 11] = [
    ("properties", OBJECT),
    ("required", OBJECT),
    ("additionalProperties", OBJECT),
    ("items", ARRAY),
    ("minItems", ARRAY),
    ("maxItems", ARRAY),
    ("minLength", TEXT),
    ("maxLength", TEXT),
    ("pattern", TEXT),
    ("minimum", NUMBERS),
    ("maximum", NUMBERS),
];

/// The largest number that the digits of a [`Decimal`] may form, which is 34 digits. This is the
/// limit of the type `decimal`.
const MAX_DIGITS: u128 = 10_u128.pow(34) - 1;
/// The largest exponent that a number may be written with, ignoring its sign. This covers every
/// `decimal` and `double`, and is far too small for calculations with exponents to overflow.
const MAX_EXPONENT: i32 = 9_999;

/// A schema for BSON data that is ready for use.
#[derive(Clone)]
pub(crate) struct BsonSchema {
    root: Rule,
    /// These include every definition that a rule refers to.
    definitions: HashMap<String, Rule>,
}

/// A schema or subschema.
#[derive(Clone, Default)]
struct Rule {
    types: Option<Vec<ElementType>>,
    constant: Option<Fixed>,
    choices: Option<Vec<Fixed>>,
    /// The name of a definition that applies too.
    reference: Option<String>,
    any_of: Option<Vec<Rule>>,
    minimum: Option<Limit>,
    maximum: Option<Limit>,
    /// Checks text. This is the checker for JSON, so that the results are the same.
    text: Option<Validator>,
    properties: HashMap<String, Rule>,
    required: BTreeSet<String>,
    other_fields: OtherFields,
    items: Option<Box<Rule>>,
    min_items: Option<u64>,
    max_items: Option<u64>,
}

/// What `additionalProperties` says about the fields that `properties` does not list.
#[derive(Clone, Default)]
enum OtherFields {
    #[default]
    Allowed,
    Forbidden,
    Conform(Box<Rule>),
}

/// A value in `const` or `enum`.
///
/// The functions for this type are recursive. They go only as deep as the schema, which
/// `serde_json` limits to about 128 levels when it reads a schema document.
#[derive(Clone)]
enum Fixed {
    Null,
    Boolean(bool),
    Number(Limit),
    Text(String),
    Array(Vec<Fixed>),
    Object(HashMap<String, Fixed>),
}

/// A number in a schema.
#[derive(Clone)]
struct Limit {
    exact: Decimal,
    /// The nearest `double`. This is for comparing with a `double`, which is rounded too.
    double: f64,
}

/// A number in data.
enum Number {
    /// This includes infinity and NaN in a `decimal`.
    Double(f64),
    Exact(Decimal),
}

/// An exact number, which is `digits * 10^exponent`. Equal numbers have the same form: the
/// digits do not end with a zero, and zero is positive and has the exponent 0. The digits are
/// at most [`MAX_DIGITS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Decimal {
    is_negative: bool,
    digits: u128,
    exponent: i32,
}

impl BsonSchema {
    /// Prepares a schema that conforms to the schema for schemas and is safe to use.
    ///
    /// Definitions are checked even if nothing uses them.
    pub(crate) fn new(schema: &Value) -> Result<Self, Error> {
        let definitions = read_named(schema, "$defs", "#", schema)?;
        Ok(Self {
            root: Rule::new(schema, "#", schema)?,
            definitions,
        })
    }

    /// Checks data that [`strict_bson::check_document`](crate::strict_bson::check_document) has
    /// already accepted, as is the case for the data of every document.
    ///
    /// That check rejects repeated field names, which BSON itself allows. This one relies on it,
    /// because it counts fields. With a repeated name, it could miss that a required field is
    /// not there.
    pub(crate) fn check(&self, data: &[u8]) -> Result<(), Error> {
        let data = RawDocument::from_bytes(data).map_err(malformed)?;
        let mut run = Run {
            schema: self,
            tasks: vec![Task::Check(&self.root, RawBsonRef::Document(data))],
            open_choices: 0,
        };
        while let Some(task) = run.tasks.pop() {
            if let Err(problem) = run.advance(task)? {
                run.recover(problem)?;
            }
        }
        Ok(())
    }
}

/// Why a value does not conform. This is empty if the reason does not matter.
type Problem = String;

/// A check that is in progress.
///
/// Recursive functions would be simpler, but they could overflow the stack of a small thread,
/// because both the data and the schema can be deeply nested.
struct Run<'a> {
    schema: &'a BsonSchema,
    /// What remains to be done, with the next task at the end. The tasks for the objects and
    /// arrays that contain the current value come before its own.
    tasks: Vec<Task<'a>>,
    /// The number of tasks that are trying the alternatives of an `anyOf`.
    open_choices: usize,
}

enum Task<'a> {
    /// Check a value against a rule.
    Check(&'a Rule, RawBsonRef<'a>),
    /// Check the remaining fields of an object.
    Fields {
        rule: &'a Rule,
        object: &'a RawDocument,
        remaining: <&'a RawDocument as IntoIterator>::IntoIter,
        /// The field that is being checked.
        current: Option<&'a str>,
        required_count: usize,
    },
    /// Check the remaining items of an array.
    Items {
        rule: &'a Rule,
        remaining: <&'a RawArray as IntoIterator>::IntoIter,
        /// How many items have been checked, including the current one.
        count: usize,
    },
    /// Find an alternative of an `anyOf` that a value conforms to. When this is the next task
    /// again, the value conforms to the last one that was tried.
    Choice {
        value: RawBsonRef<'a>,
        remaining: slice::Iter<'a, Rule>,
    },
}

impl<'a> Run<'a> {
    /// Does one step of a task. The inner result says if there is a problem with the data.
    fn advance(&mut self, task: Task<'a>) -> Result<Result<(), Problem>, Error> {
        let is_quiet = self.open_choices > 0;
        match task {
            Task::Check(rule, value) => {
                if let Err(problem) = rule.check_alone(value, is_quiet) {
                    return Ok(Err(problem));
                }
                Ok(self.add_inner_tasks(rule, value))
            }
            Task::Fields {
                rule,
                object,
                mut remaining,
                mut required_count,
                ..
            } => {
                let Some(element) = remaining.next() else {
                    return Ok(rule.check_required(object, required_count, is_quiet));
                };
                let (name, value) = element.map_err(malformed)?;
                let name = name.as_str();
                if rule.required.contains(name) {
                    required_count += 1;
                }
                let field_rule = match (rule.properties.get(name), &rule.other_fields) {
                    (Some(field_rule), _) => Some(field_rule),
                    (None, OtherFields::Conform(field_rule)) => Some(&**field_rule),
                    (None, OtherFields::Allowed) => None,
                    (None, OtherFields::Forbidden) => {
                        return Ok(problem(is_quiet, || {
                            format!("the field {} is not allowed", quote(name))
                        }));
                    }
                };
                self.tasks.push(Task::Fields {
                    rule,
                    object,
                    remaining,
                    current: Some(name),
                    required_count,
                });
                let check = field_rule.map(|field_rule| Task::Check(field_rule, value));
                self.tasks.extend(check);
                Ok(Ok(()))
            }
            Task::Items {
                rule,
                mut remaining,
                count,
            } => {
                let Some(item) = remaining.next() else {
                    return Ok(rule.check_count(count, is_quiet));
                };
                let item = item.map_err(malformed)?;
                self.tasks.push(Task::Items {
                    rule,
                    remaining,
                    count: count + 1,
                });
                let check = rule.items.as_ref().map(|rule| Task::Check(rule, item));
                self.tasks.extend(check);
                Ok(Ok(()))
            }
            Task::Choice { .. } => {
                self.open_choices -= 1;
                Ok(Ok(()))
            }
        }
    }

    /// Adds the tasks that a rule leads to by means of other rules.
    fn add_inner_tasks(&mut self, rule: &'a Rule, value: RawBsonRef<'a>) -> Result<(), Problem> {
        match value {
            RawBsonRef::Document(object) if rule.has_field_rules() => {
                self.tasks.push(Task::Fields {
                    rule,
                    object,
                    remaining: object.iter(),
                    current: None,
                    required_count: 0,
                });
            }
            RawBsonRef::Array(array) if rule.has_item_rules() => self.tasks.push(Task::Items {
                rule,
                remaining: array.into_iter(),
                count: 0,
            }),
            _ => {}
        }
        if let Some(name) = &rule.reference {
            let definition = &self.schema.definitions[name];
            self.tasks.push(Task::Check(definition, value));
        }
        match &rule.any_of {
            None => Ok(()),
            Some(rules) => self.try_next(value, rules.iter()),
        }
    }

    /// Tries the next alternative of an `anyOf`.
    fn try_next(
        &mut self,
        value: RawBsonRef<'a>,
        mut remaining: slice::Iter<'a, Rule>,
    ) -> Result<(), Problem> {
        let Some(rule) = remaining.next() else {
            return problem(self.open_choices > 0, || {
                "the value does not conform to any of the schemas in \"anyOf\"".to_owned()
            });
        };
        self.open_choices += 1;
        self.tasks.push(Task::Choice { value, remaining });
        self.tasks.push(Task::Check(rule, value));
        Ok(())
    }

    /// Continues with the next alternative of the nearest `anyOf` that has one. If there is
    /// none, the data does not conform to the schema.
    fn recover(&mut self, mut problem: Problem) -> Result<(), Error> {
        while self.open_choices > 0 {
            // The other tasks belong to the alternative that failed.
            if let Some(Task::Choice { value, remaining }) = self.tasks.pop() {
                self.open_choices -= 1;
                match self.try_next(value, remaining) {
                    Ok(()) => return Ok(()),
                    Err(next_problem) => problem = next_problem,
                }
            }
        }
        let description = format!("{}: {problem}", self.place());
        Err(Error::SchemaViolation(shorten(description)))
    }

    /// Where the current value is in the data. This has the same form as in errors about
    /// JSON, which is that of a JSON pointer.
    fn place(&self) -> String {
        let steps = self.tasks.iter().filter_map(|task| match task {
            Task::Fields { current, .. } => {
                current.map(|name| format!("/{}", name.replace('~', "~0").replace('/', "~1")))
            }
            Task::Items { count, .. } => count.checked_sub(1).map(|index| format!("/{index}")),
            _ => None,
        });
        match steps.collect::<String>() {
            steps if steps.is_empty() => "at the top level".to_owned(),
            steps => format!("at {steps:?}"),
        }
    }
}

impl Rule {
    /// Reads a subschema. The place is where it is in the whole schema, for error messages.
    ///
    /// This is recursive. It goes only as deep as the schema, which `serde_json` limits to about
    /// 128 levels when it reads a schema document.
    fn new(schema: &Value, place: &str, whole: &Value) -> Result<Self, Error> {
        let types = read_types(schema.get("bsonType"))?;
        if let Some(types) = &types {
            check_keywords(schema, types, place)?;
        }
        let fixed = |keyword: &str, value: &Value| {
            let fixed = Fixed::new(value, keyword, place)?;
            fixed.check_type(types.as_deref(), keyword, place)?;
            Ok(fixed)
        };
        let constant = schema.get("const").map(|v| fixed("const", v)).transpose()?;
        let choices = schema.get("enum").and_then(Value::as_array);
        let choices = choices
            .map(|values| values.iter().map(|v| fixed("enum", v)).collect())
            .transpose()?;

        let reference = schema.get("$ref");
        let reference = reference.map(|r| read_reference(r, place, whole));
        let any_of = schema.get("anyOf").and_then(Value::as_array);
        let any_of = any_of.map(|rules| {
            let rules = rules.iter().enumerate();
            rules
                .map(|(i, rule)| Self::new(rule, &format!("{place}/anyOf/{i}"), whole))
                .collect()
        });

        let mut text = Map::new();
        for keyword in ["minLength", "maxLength", "pattern"] {
            if let Some(value) = schema.get(keyword) {
                text.insert(keyword.to_owned(), value.clone());
            }
        }
        let text = (!text.is_empty()).then(|| compile(&Value::Object(text)));

        let required = schema.get("required").and_then(Value::as_array);
        let required = required.into_iter().flatten().filter_map(Value::as_str);
        let inner = |keyword: &str| {
            let rule = schema.get(keyword).filter(|rule| rule.is_object());
            rule.map(|rule| Self::new(rule, &format!("{place}/{keyword}"), whole).map(Box::new))
                .transpose()
        };
        let other_fields = match inner("additionalProperties")? {
            Some(rule) => OtherFields::Conform(rule),
            None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                OtherFields::Forbidden
            }
            None => OtherFields::Allowed,
        };
        // `$ref` can only use the definitions at the top, but the others must be correct too.
        if place != "#" {
            read_named(schema, "$defs", place, whole)?;
        }
        Ok(Self {
            types,
            constant,
            choices,
            reference: reference.transpose()?,
            any_of: any_of.transpose()?,
            minimum: schema.get("minimum").map(Limit::new).transpose()?,
            maximum: schema.get("maximum").map(Limit::new).transpose()?,
            text: text.transpose()?,
            properties: read_named(schema, "properties", place, whole)?,
            required: required.map(str::to_owned).collect(),
            other_fields,
            items: inner("items")?,
            min_items: schema.get("minItems").and_then(read_count),
            max_items: schema.get("maxItems").and_then(read_count),
        })
    }

    /// Checks a value against the parts of this rule that do not involve other rules.
    fn check_alone(&self, value: RawBsonRef<'_>, is_quiet: bool) -> Result<(), Problem> {
        if let Some(types) = &self.types
            && !types.contains(&value.element_type())
        {
            return problem(is_quiet, || {
                format!(
                    "the type of the value is {}, but must be {}",
                    list_types(&[value.element_type()], "or"),
                    list_types(types, "or")
                )
            });
        }
        if self.constant.as_ref().is_some_and(|c| !c.equals(value)) {
            return problem(is_quiet, || {
                "the value is not the one that \"const\" requires".to_owned()
            });
        }
        let choices = self.choices.as_ref();
        if choices.is_some_and(|choices| !choices.iter().any(|c| c.equals(value))) {
            return problem(is_quiet, || {
                "the value is not one of those that \"enum\" allows".to_owned()
            });
        }
        if let (Some(validator), RawBsonRef::String(text)) = (&self.text, value) {
            let text = Value::String(text.to_owned());
            if let Err(error) = validator.validate(&text) {
                return problem(is_quiet, || error.to_string());
            }
        }
        if let Some(number) = Number::new(value) {
            // NaN is not comparable with anything, so it does not conform to any limit.
            if let Some(limit) = &self.minimum
                && !number.compare(limit).is_some_and(Ordering::is_ge)
            {
                return problem(is_quiet, || {
                    format!("{number} is not at least the minimum, which is {limit}")
                });
            }
            if let Some(limit) = &self.maximum
                && !number.compare(limit).is_some_and(Ordering::is_le)
            {
                return problem(is_quiet, || {
                    format!("{number} is not at most the maximum, which is {limit}")
                });
            }
        }
        Ok(())
    }

    fn has_field_rules(&self) -> bool {
        let allows_others = matches!(self.other_fields, OtherFields::Allowed);
        !(self.properties.is_empty() && self.required.is_empty() && allows_others)
    }

    fn has_item_rules(&self) -> bool {
        self.items.is_some() || self.min_items.is_some() || self.max_items.is_some()
    }

    /// Checks that an object has all the required fields. The count is how many it has. No
    /// field name is repeated, so counting is enough to find out if any are missing.
    fn check_required(
        &self,
        object: &RawDocument,
        count: usize,
        is_quiet: bool,
    ) -> Result<(), Problem> {
        if count == self.required.len() {
            return Ok(());
        }
        problem(is_quiet, || {
            let mut required = self.required.iter();
            let missing = required.find(|name| !matches!(object.get(name), Ok(Some(_))));
            let missing = missing.map_or("", String::as_str);
            format!("the required field {} is missing", quote(missing))
        })
    }

    /// Checks the number of items in an array.
    fn check_count(&self, count: usize, is_quiet: bool) -> Result<(), Problem> {
        if let Some(limit) = self.min_items.filter(|limit| (count as u64) < *limit) {
            return problem(is_quiet, || {
                format!("the array has {count} items, but must have at least {limit}")
            });
        }
        if let Some(limit) = self.max_items.filter(|limit| count as u64 > *limit) {
            return problem(is_quiet, || {
                format!("the array has {count} items, but may have at most {limit}")
            });
        }
        Ok(())
    }
}

/// Reads the subschemas that a keyword gives names to.
fn read_named(
    schema: &Value,
    keyword: &str,
    place: &str,
    whole: &Value,
) -> Result<HashMap<String, Rule>, Error> {
    let named = schema.get(keyword).and_then(Value::as_object);
    named
        .into_iter()
        .flatten()
        .map(|(name, rule)| {
            let rule = Rule::new(rule, &format!("{place}/{keyword}/{name}"), whole)?;
            Ok((name.clone(), rule))
        })
        .collect()
}

/// Reads the name of the definition that a `$ref` refers to, which must exist.
fn read_reference(reference: &Value, place: &str, whole: &Value) -> Result<String, Error> {
    let reference = reference.as_str().unwrap_or_default();
    let name = reference.strip_prefix("#/$defs/");
    let exists = |name: &&str| whole.get("$defs").is_some_and(|d| d.get(name).is_some());
    name.filter(exists).map(str::to_owned).ok_or_else(|| {
        Error::InvalidSchema(format!(
            "{} refers to {}, which is not a definition at the top of the schema",
            quote(place),
            quote(reference)
        ))
    })
}

fn read_types(types: Option<&Value>) -> Result<Option<Vec<ElementType>>, Error> {
    let names = match types {
        None => return Ok(None),
        Some(Value::Array(names)) => names.as_slice(),
        Some(name) => std::slice::from_ref(name),
    };
    let find = |name: &Value| {
        let found = TYPES.iter().find(|(n, _)| name.as_str() == Some(n));
        found
            .map(|(_, bson_type)| *bson_type)
            .ok_or_else(|| Error::InvalidSchema(format!("{name} is not a BSON type")))
    };
    names.iter().map(find).collect::<Result<_, _>>().map(Some)
}

/// Reads a number of items, which may be written in a form such as `2.0`.
fn read_count(count: &Value) -> Option<u64> {
    // Numbers have at most 15 digits, so this is exact for any size that an array can have.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let from_double = |count: f64| count as u64;
    count.as_u64().or_else(|| count.as_f64().map(from_double))
}

/// Checks that every keyword applies to at least one of the types. Otherwise it does nothing,
/// but its author probably believes that it does.
fn check_keywords(schema: &Value, types: &[ElementType], place: &str) -> Result<(), Error> {
    for (keyword, applicable) in KEYWORDS {
        if schema.get(keyword).is_some() && !types.iter().any(|t| applicable.contains(t)) {
            return Err(Error::InvalidSchema(format!(
                "at {}, \"{keyword}\" has no effect, because it applies only to the type {}, but \
                 \"bsonType\" allows only {}. Remove \"{keyword}\" or correct \"bsonType\"",
                quote(place),
                list_types(applicable, "or"),
                list_types(types, "and")
            )));
        }
    }
    Ok(())
}

/// Lists the names of types, such as `int, long or decimal`.
fn list_types(types: &[ElementType], conjunction: &str) -> String {
    let names: Vec<&str> = TYPES
        .iter()
        .filter(|(_, bson_type)| types.contains(bson_type))
        .map(|(name, _)| *name)
        .collect();
    match names.as_slice() {
        [] => "unknown".to_owned(),
        [name] => (*name).to_owned(),
        [names @ .., last] => format!("{} {conjunction} {last}", names.join(", ")),
    }
}

fn malformed(_: bson::error::Error) -> Error {
    Error::MalformedDocument("the BSON data is malformed")
}

/// Reports a problem with the data. If it is quiet, this avoids the work of describing it.
fn problem(is_quiet: bool, describe: impl FnOnce() -> String) -> Result<(), Problem> {
    Err(if is_quiet { String::new() } else { describe() })
}

impl Fixed {
    fn new(value: &Value, keyword: &str, place: &str) -> Result<Self, Error> {
        Ok(match value {
            Value::Null => Self::Null,
            Value::Bool(value) => Self::Boolean(*value),
            Value::Number(_) => Self::Number(Limit::new(value)?),
            Value::String(text) => Self::Text(text.clone()),
            Value::Array(items) => {
                let items = items.iter().map(|item| Self::new(item, keyword, place));
                Self::Array(items.collect::<Result<_, _>>()?)
            }
            Value::Object(fields) => {
                let fields = fields.iter().map(|(name, value)| {
                    if name.starts_with('$') {
                        return Err(Error::InvalidSchema(format!(
                            "at {}, a value in \"{keyword}\" has the field {}. Field names that \
                             start with \"$\" are not supported there, because they are reserved \
                             for values of types that JSON does not have",
                            quote(place),
                            quote(name)
                        )));
                    }
                    Ok((name.clone(), Self::new(value, keyword, place)?))
                });
                Self::Object(fields.collect::<Result<_, _>>()?)
            }
        })
    }

    /// Checks that a value of one of the types could be equal to this.
    fn check_type(
        &self,
        types: Option<&[ElementType]>,
        keyword: &str,
        place: &str,
    ) -> Result<(), Error> {
        let possible = match self {
            Self::Null => &[ElementType::Null],
            Self::Boolean(_) => &[ElementType::Boolean],
            Self::Number(_) => NUMBERS,
            Self::Text(_) => TEXT,
            Self::Array(_) => ARRAY,
            Self::Object(_) => OBJECT,
        };
        match types {
            Some(types) if !types.iter().any(|t| possible.contains(t)) => {
                Err(Error::InvalidSchema(format!(
                    "at {}, \"{keyword}\" has a value that no data can equal, because the value \
                     has the type {}, but \"bsonType\" allows only {}. Remove the value or \
                     correct \"bsonType\"",
                    quote(place),
                    list_types(possible, "or"),
                    list_types(types, "and")
                )))
            }
            _ => Ok(()),
        }
    }

    /// Whether a value in the data is equal to this. The order of fields does not matter, and
    /// neither do the types of numbers.
    fn equals(&self, value: RawBsonRef<'_>) -> bool {
        match (self, value) {
            (Self::Null, RawBsonRef::Null) => true,
            (Self::Boolean(a), RawBsonRef::Boolean(b)) => *a == b,
            (Self::Text(a), RawBsonRef::String(b)) => a == b,
            (Self::Number(limit), value) => {
                let number = Number::new(value);
                number.is_some_and(|n| n.compare(limit) == Some(Ordering::Equal))
            }
            (Self::Array(items), RawBsonRef::Array(array)) => {
                let mut items = items.iter();
                let mut others = array.into_iter();
                loop {
                    match (items.next(), others.next()) {
                        (None, None) => return true,
                        (Some(a), Some(Ok(b))) if a.equals(b) => {}
                        _ => return false,
                    }
                }
            }
            (Self::Object(fields), RawBsonRef::Document(object)) => {
                // No field name is repeated, so counting is enough to find missing ones.
                let mut count = 0;
                let all_equal = object.into_iter().all(|element| {
                    count += 1;
                    element.is_ok_and(|(name, value)| {
                        let field = fields.get(name.as_str());
                        field.is_some_and(|field| field.equals(value))
                    })
                });
                all_equal && count == fields.len()
            }
            _ => false,
        }
    }
}

impl Limit {
    fn new(number: &Value) -> Result<Self, Error> {
        // A number in a document has at most 15 digits, so its text form has the same value
        // as the number in the document, even if it was read as a `double`.
        let exact = Decimal::parse(&number.to_string());
        match (exact, number.as_f64()) {
            (Some(exact), Some(double)) => Ok(Self { exact, double }),
            _ => Err(Error::InvalidSchema(format!(
                "{} is not a number that can be used in a schema",
                quote(&number.to_string())
            ))),
        }
    }
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.exact.fmt(f)
    }
}

impl Number {
    fn new(value: RawBsonRef<'_>) -> Option<Self> {
        match value {
            RawBsonRef::Double(value) => Some(Self::Double(value)),
            RawBsonRef::Int32(value) => Some(Self::Exact(Decimal::from_integer(value.into()))),
            RawBsonRef::Int64(value) => Some(Self::Exact(Decimal::from_integer(value))),
            RawBsonRef::Decimal128(value) => Some(Self::from_decimal(value)),
            _ => None,
        }
    }

    /// Decodes a `decimal`, which has the binary integer form of an IEEE 754 decimal128.
    fn from_decimal(value: Decimal128) -> Self {
        const EXPONENT_BIAS: i32 = 6176;

        let bits = u128::from_le_bytes(value.bytes());
        let is_negative = bits >> 127 == 1;
        let exponent = |shift: u32| {
            let exponent = (bits >> shift) & 0x3fff;
            i32::try_from(exponent).unwrap_or_default() - EXPONENT_BIAS
        };
        match (bits >> 122) & 0x1f {
            0b11111 => Self::Double(f64::NAN),
            0b11110 if is_negative => Self::Double(f64::NEG_INFINITY),
            0b11110 => Self::Double(f64::INFINITY),
            // In this form the digits are always too large, which the standard treats as zero.
            0b11000.. => Self::Exact(Decimal::new(is_negative, 0, exponent(111))),
            _ => {
                let digits = bits & ((1 << 113) - 1);
                let digits = if digits > MAX_DIGITS { 0 } else { digits };
                Self::Exact(Decimal::new(is_negative, digits, exponent(113)))
            }
        }
    }

    /// Compares this with a number in a schema. The result is `None` for NaN.
    fn compare(&self, limit: &Limit) -> Option<Ordering> {
        match self {
            Self::Double(number) => number.partial_cmp(&limit.double),
            Self::Exact(number) => Some(number.cmp(&limit.exact)),
        }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // This form is short even for very large and small numbers.
            Self::Double(number) => write!(f, "{number:?}"),
            Self::Exact(number) => number.fmt(f),
        }
    }
}

impl Decimal {
    fn new(is_negative: bool, mut digits: u128, mut exponent: i32) -> Self {
        if digits == 0 {
            return Self {
                is_negative: false,
                digits: 0,
                exponent: 0,
            };
        }
        while digits.is_multiple_of(10) {
            digits /= 10;
            exponent += 1;
        }
        Self {
            is_negative,
            digits,
            exponent,
        }
    }

    fn from_integer(value: i64) -> Self {
        Self::new(value < 0, value.unsigned_abs().into(), 0)
    }

    /// Reads a number in the form that JSON uses. It may have at most 34 digits, not counting
    /// zeros at the end, and its exponent is limited too.
    fn parse(text: &str) -> Option<Self> {
        let (is_negative, text) = match text.strip_prefix('-') {
            Some(text) => (true, text),
            None => (false, text),
        };
        let (number, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        let mut digits = 0_u128;
        for digit in whole.chars().chain(fraction.chars()) {
            digits = digits.checked_mul(10)?;
            digits = digits.checked_add(digit.to_digit(10)?.into())?;
        }
        let exponent: i32 = exponent.parse().ok()?;
        if !(-MAX_EXPONENT..=MAX_EXPONENT).contains(&exponent) {
            return None;
        }
        let exponent = exponent.checked_sub(i32::try_from(fraction.len()).ok()?)?;
        let number = Self::new(is_negative, digits, exponent);
        (number.digits <= MAX_DIGITS).then_some(number)
    }

    /// Compares two numbers without their signs.
    fn compare_size(&self, other: &Self) -> Ordering {
        // Zero has no first digit.
        if self.digits == 0 || other.digits == 0 {
            return self.digits.cmp(&other.digits);
        }
        // The position of the first digit relative to the decimal point.
        let position = |n: &Self| i64::from(n.digits.ilog10()) + i64::from(n.exponent);
        position(self).cmp(&position(other)).then_with(|| {
            // The first digits are in the same position. Adding zeros to the number that has
            // fewer digits makes them equally long. This cannot overflow, because both have at
            // most 34 digits and a `u128` can hold any number of 38 digits.
            let length = self.digits.ilog10().max(other.digits.ilog10());
            let extend = |n: &Self| n.digits * 10_u128.pow(length - n.digits.ilog10());
            extend(self).cmp(&extend(other))
        })
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_negative, other.is_negative) {
            (false, false) => self.compare_size(other),
            (true, true) => other.compare_size(self),
            // A negative number is never zero.
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
        }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.is_negative { "-" } else { "" };
        let digits = self.digits.to_string();
        // Up to 20 digits before the decimal point are written out, which covers any `long`.
        let point = i64::try_from(digits.len()).unwrap_or_default() + i64::from(self.exponent);
        match usize::try_from(point) {
            Ok(point @ 1..=20) if point >= digits.len() => {
                write!(f, "{sign}{digits:0<point$}")
            }
            Ok(point @ 1..=20) => {
                write!(f, "{sign}{}.{}", &digits[..point], &digits[point..])
            }
            _ if (-5..=0).contains(&point) => {
                let zeros = "0".repeat(usize::try_from(-point).unwrap_or_default());
                write!(f, "{sign}0.{zeros}{digits}")
            }
            _ => write!(f, "{sign}{digits}e{}", self.exponent),
        }
    }
}

#[cfg(test)]
mod tests;
