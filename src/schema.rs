//! Record types and the schemas that define them.
//!
//! A schema is itself a document, whose record type is `json_schema` or `bson_schema`.
//! Its data is a JSON object with these fields:
//!
//! | Field | Value |
//! |---|---|
//! | `name` | The record type that the schema describes |
//! | `version` | A number that is higher in newer versions of the schema |
//! | `previous` | The hash of the previous version's document, if there is one |
//! | `description` | Optional text for people |
//! | `schema` | The schema, in a subset of JSON Schema draft 2020-12 |
//!
//! The `schema` field of a document is the hash of the document that contains its schema.
//! Anyone can publish a schema. Every node checks a schema before using it, so that a harmful
//! one cannot exhaust its memory or time. All nodes must reach the same result, so the rules
//! belong to the version of the schema for schemas that a schema document refers to. New rules
//! need a new version, and schemas that refer to an old version keep its rules.
//!
//! The schema for schemas cannot refer to itself, because no document can contain its own
//! hash. Its `schema` field is `root`. The library includes it and the other schemas that it
//! depends on, and trusts them by hash.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;
use std::sync::LazyLock;

use jsonschema::{Draft, PatternOptions, ValidationError, Validator};
use serde::Deserialize;
use serde_json::Value;

use crate::bson_schema::BsonSchema;
use crate::builtin_schemas::{BuiltInSchema, ROOT_HASH, SCHEMAS};
use crate::pattern_size::{Unsupported, pattern_size};
use crate::{ContentHash, DataFormat, Document, Error, PrincipalId, schema_safety};

/// The name of the record type of schemas for JSON.
const JSON_SCHEMA: &str = "json_schema";
/// The name of the record type of schemas for BSON.
const BSON_SCHEMA: &str = "bson_schema";
const ROOT: &str = "root";
/// The most bytes that the data of a schema document may have.
const MAX_SCHEMA_SIZE: usize = 64 * 1024;
/// The largest size that a pattern in a schema may have, as calculated by [`pattern_size`].
const MAX_PATTERN_SIZE: u64 = 128 * 1024;
/// The size above which a pattern counts as large.
const LARGE_PATTERN_SIZE: u64 = 16 * 1024;
/// The limit that the pattern engine applies by its own measure, in bytes. This is far more
/// than it needs for any pattern that the other limits allow, so it never decides whether a
/// schema is acceptable.
const ENGINE_LIMIT: usize = 8 * 1024 * 1024;
/// The most large patterns that a schema may have.
const MAX_LARGE_PATTERNS: usize = 10;
/// The most patterns that a schema may have, including large ones.
const MAX_PATTERNS: usize = 100;

/// The most characters in the description of a problem that was found in data.
const MAX_DESCRIPTION_LENGTH: usize = 500;

/// The name of a record type.
///
/// It has at most 64 characters, which are lowercase letters, digits and `_`, and starts
/// with a letter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordType(String);

impl RecordType {
    /// The most characters that a name may have.
    pub const MAX_LENGTH: usize = 64;

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RecordType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RecordType {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let valid = text.len() <= Self::MAX_LENGTH
            && text.starts_with(|c: char| c.is_ascii_lowercase())
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if valid {
            Ok(Self(text.to_owned()))
        } else {
            Err(Error::MalformedRecordType)
        }
    }
}

/// The value of a document's `schema` field.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SchemaReference {
    /// The document is the schema for schemas. Only one such document is valid.
    Root,
    /// The hash of the document that contains the schema.
    Hash(ContentHash),
}

impl fmt::Display for SchemaReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => f.write_str(ROOT),
            Self::Hash(hash) => hash.fmt(f),
        }
    }
}

impl FromStr for SchemaReference {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        match text {
            ROOT => Ok(Self::Root),
            _ => text.parse().map(Self::Hash),
        }
    }
}

/// Whether a stored document is the built-in schema for schemas.
pub(crate) fn is_root_schema(stored_bytes: &[u8]) -> bool {
    ContentHash::of(stored_bytes).to_string() == ROOT_HASH
}

/// The value that the `schema` field should have for a record type that has a built-in
/// schema.
pub(crate) fn built_in_schema(record_type: &str) -> Option<ContentHash> {
    let schema = SCHEMAS.iter().find(|s| s.name == record_type)?;
    Some(schema.hash.parse().expect("built-in hashes are valid"))
}

/// Checks JSON data against the built-in schema for a record type.
pub(crate) fn check_built_in(record_type: &str, data: &[u8]) -> Result<(), Error> {
    static BUILT_IN: LazyLock<SchemaSet> = LazyLock::new(SchemaSet::new);
    let schema = BUILT_IN.schemas.values().find(|s| s.name.0 == record_type);
    let schema = schema.expect("every record has a built-in schema");
    schema.checker.check(DataFormat::Json, data)
}

/// The data of a schema document.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SchemaData {
    name: String,
    version: u64,
    previous: Option<String>,
    #[serde(rename = "description")]
    _description: Option<String>,
    schema: Value,
}

#[derive(Clone)]
struct Schema {
    name: RecordType,
    version: u64,
    signer: PrincipalId,
    /// Whether this is a built-in schema.
    built_in: bool,
    checker: Checker,
}

/// How to check data against a schema.
#[derive(Clone)]
enum Checker {
    Json(Validator),
    Bson(Box<BsonSchema>),
}

/// The schemas that are available for checking documents.
#[derive(Clone)]
pub(crate) struct SchemaSet {
    /// Schemas by the hashes of their documents.
    schemas: HashMap<ContentHash, Schema>,
}

impl SchemaSet {
    /// Creates a set that contains the built-in schemas.
    pub(crate) fn new() -> Self {
        let mut set = Self {
            schemas: HashMap::new(),
        };
        for built_in in SCHEMAS {
            set.add_built_in(built_in)
                .unwrap_or_else(|e| panic!("built-in schema {}: {e}", built_in.name));
        }
        set
    }

    fn add_built_in(&mut self, built_in: &BuiltInSchema) -> Result<(), Error> {
        let document = Document::from_bytes(built_in.document)?;
        let hash = document.hash();
        let schema = read(&document, &read_data(&document)?, true)?;
        // A trusted hash is only good for the purpose that it was listed for.
        if hash.to_string() != built_in.hash
            || document.schema().to_string() != built_in.schema
            || schema.name.as_str() != built_in.name
        {
            return Err(Error::UntrustedSchema(schema.name));
        }
        self.schemas.insert(hash, schema);
        Ok(())
    }

    /// Checks a schema document and makes it available for checking other documents. The
    /// caller must already have checked its signature.
    pub(crate) fn add(&mut self, document: &Document) -> Result<(), Error> {
        let hash = document.hash();
        if !self.schemas.contains_key(&hash) {
            let schema = self.read_new(document)?;
            self.schemas.insert(hash, schema);
        }
        Ok(())
    }

    /// Reads a schema document that is not built in, if it is valid and safe to use.
    fn read_new(&self, document: &Document) -> Result<Schema, Error> {
        let invalid = |reason: &str| Error::InvalidSchema(reason.to_owned());
        if document.data().len() > MAX_SCHEMA_SIZE {
            return Err(Error::InvalidSchema(format!(
                "the schema document has {} bytes of data, but at most {MAX_SCHEMA_SIZE} are \
                 allowed",
                document.data().len()
            )));
        }
        let data = read_data(document)?;
        // This has clearer messages than the schema for schemas, so it comes first.
        schema_safety::check(&data.schema)?;
        self.check(document)?;
        check_patterns(&data.schema)?;
        let schema = read(document, &data, false)?;

        match data.previous {
            Some(previous) => {
                let hash = previous.parse()?;
                let previous = self
                    .schemas
                    .get(&hash)
                    .ok_or(Error::UnknownSchema(SchemaReference::Hash(hash)))?;
                if previous.name != schema.name {
                    return Err(invalid("the previous version has a different name"));
                }
                if previous.version >= schema.version {
                    return Err(invalid("the version is not higher than the previous one"));
                }
                if previous.signer != schema.signer {
                    return Err(invalid("the previous version has a different signer"));
                }
            }
            None if built_in_schema(schema.name.as_str()).is_some() => {
                return Err(Error::UntrustedSchema(schema.name));
            }
            None => {}
        }
        Ok(schema)
    }

    /// Checks a document against the schema that it refers to. This does not verify the
    /// document's signature.
    pub(crate) fn check(&self, document: &Document) -> Result<(), Error> {
        let record_type = document.record_type();
        let schema = match document.schema() {
            // Reading the document established that it is the built-in one.
            SchemaReference::Root => return Ok(()),
            SchemaReference::Hash(hash) => self.schemas.get(hash),
        };
        let schema = schema.ok_or_else(|| Error::UnknownSchema(document.schema().clone()))?;
        if schema.name != *record_type {
            return Err(Error::SchemaViolation(format!(
                "the schema describes {}, not {record_type}",
                schema.name
            )));
        }
        // Only a later version of a built-in schema can have been added with its name.
        if !schema.built_in && built_in_schema(schema.name.as_str()).is_some() {
            return Err(Error::UnsupportedSchemaVersion {
                record_type: schema.name.clone(),
                version: schema.version,
            });
        }
        schema
            .checker
            .check(document.data_format(), document.data())
    }
}

impl Checker {
    fn check(&self, format: DataFormat, data: &[u8]) -> Result<(), Error> {
        match (self, format) {
            (Self::Json(validator), DataFormat::Json) => check_json(validator, data),
            (Self::Bson(schema), DataFormat::Bson) => schema.check(data),
            _ => Err(Error::SchemaViolation(
                "the schema is for the other data format".to_owned(),
            )),
        }
    }
}

fn read_data(document: &Document) -> Result<SchemaData, Error> {
    if ![JSON_SCHEMA, BSON_SCHEMA].contains(&document.record_type().as_str()) {
        return Err(Error::InvalidSchema(
            "the document is not a schema".to_owned(),
        ));
    }
    serde_json::from_slice(document.data()).map_err(|e| Error::InvalidSchema(e.to_string()))
}

/// Prepares a schema for use. The data is that of the document.
fn read(document: &Document, data: &SchemaData, built_in: bool) -> Result<Schema, Error> {
    let checker = if document.record_type().as_str() == JSON_SCHEMA {
        Checker::Json(compile(&data.schema)?)
    } else {
        Checker::Bson(Box::new(BsonSchema::new(&data.schema)?))
    };
    Ok(Schema {
        name: data.name.parse()?,
        version: data.version,
        signer: document.signer().clone(),
        built_in,
        checker,
    })
}

fn check_json(validator: &Validator, data: &[u8]) -> Result<(), Error> {
    validator
        .validate(&parse_json(data)?)
        .map_err(|e| Error::SchemaViolation(describe(&e)))
}

fn parse_json(data: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice(data).map_err(|e| Error::SchemaViolation(e.to_string()))
}

/// Prepares a schema for JSON.
pub(crate) fn compile(schema: &Value) -> Result<Validator, Error> {
    // This pattern engine takes linear time, so a pattern cannot be made to run forever.
    jsonschema::options()
        .with_draft(Draft::Draft202012)
        .with_pattern_options(PatternOptions::regex().size_limit(ENGINE_LIMIT))
        .build(schema)
        .map_err(|e| Error::InvalidSchema(describe(&e)))
}

/// Describes a problem and where in the data it is.
fn describe(error: &ValidationError) -> String {
    let place = match error.instance_path().as_str() {
        "" => "at the top level".to_owned(),
        path => format!("at {path:?}"),
    };
    shorten(format!("{place}: {error}"))
}

/// Limits the length of a description, because it may quote the data.
pub(crate) fn shorten(mut description: String) -> String {
    if let Some((end, _)) = description.char_indices().nth(MAX_DESCRIPTION_LENGTH) {
        description.truncate(end);
        description.push_str("...");
    }
    description
}

/// Checks the number, form and size of all the patterns in a schema for JSON or BSON.
fn check_patterns(schema: &Value) -> Result<(), Error> {
    PatternChecker {
        path: vec!["#".to_owned()],
        count: 0,
        large_count: 0,
    }
    .visit(schema)
}

struct PatternChecker {
    /// Leads from the top of the schema to the subschema that is being visited.
    path: Vec<String>,
    count: usize,
    large_count: usize,
}

impl PatternChecker {
    fn visit(&mut self, schema: &Value) -> Result<(), Error> {
        if let Some(pattern) = schema.get("pattern") {
            self.check(pattern)?;
        }
        for keyword in ["properties", "$defs"] {
            let named = schema.get(keyword).and_then(Value::as_object);
            for (name, subschema) in named.into_iter().flatten() {
                self.visit_at(format!("{keyword}/{name}"), subschema)?;
            }
        }
        for keyword in ["additionalProperties", "items"] {
            if let Some(subschema) = schema.get(keyword) {
                self.visit_at(keyword.to_owned(), subschema)?;
            }
        }
        let alternatives = schema.get("anyOf").and_then(Value::as_array);
        for (i, subschema) in alternatives.into_iter().flatten().enumerate() {
            self.visit_at(format!("anyOf/{i}"), subschema)?;
        }
        Ok(())
    }

    fn visit_at(&mut self, step: String, schema: &Value) -> Result<(), Error> {
        self.path.push(step);
        self.visit(schema)?;
        self.path.pop();
        Ok(())
    }

    fn check(&mut self, pattern: &Value) -> Result<(), Error> {
        const SHARE: &str = "Put a pattern that is used in several places in \"$defs\", and \
                             refer to it with \"$ref\"";
        const SHRINK: &str = "use smaller repetition counts, such as {1,20} in place of \
                              {1,200}, limit the length with \"maxLength\" instead, or use \
                              ranges such as [a-z] in place of classes such as \\w and \\p{L}";
        let invalid = |problem: String| {
            Err(Error::InvalidSchema(format!(
                "the pattern {} at {} {problem}",
                schema_safety::quote(pattern.as_str().unwrap_or_default()),
                schema_safety::quote(&self.path.join("/")),
            )))
        };

        self.count += 1;
        if self.count > MAX_PATTERNS {
            return Err(Error::InvalidSchema(format!(
                "it has more than {MAX_PATTERNS} uses of \"pattern\". {SHARE}"
            )));
        }
        let compiles = || compile(&serde_json::json!({ "pattern": pattern })).is_ok();
        let size = match pattern_size(pattern.as_str().unwrap_or_default()) {
            Ok(size) if size > MAX_PATTERN_SIZE || compiles() => size,
            Err(Unsupported::Property) => {
                return invalid(
                    "uses a group of Unicode characters that is not supported. The supported \
                     groups are the general categories L (letters), M (marks), N (numbers), P \
                     (punctuation), S (symbols) and Z (separators), and their subcategories \
                     such as Lu, as in \\p{Lu}. For the letters of one alphabet, use a range \
                     such as [α-ω]"
                        .to_owned(),
                );
            }
            Ok(_) | Err(Unsupported::Syntax) => {
                return invalid(
                    "is not a valid regular expression, or uses something that is not \
                     supported. Look-ahead, look-behind, back-references and flags are not \
                     supported"
                        .to_owned(),
                );
            }
        };
        if size > MAX_PATTERN_SIZE {
            return invalid(format!(
                "has a size of more than {} KB. The size is an estimate of the memory that it \
                 needs. To make it smaller, {SHRINK}",
                MAX_PATTERN_SIZE / 1024
            ));
        }
        if size <= LARGE_PATTERN_SIZE {
            return Ok(());
        }
        self.large_count += 1;
        if self.large_count > MAX_LARGE_PATTERNS {
            return invalid(format!(
                "is large, which means that its size is more than {} KB. The size is an \
                 estimate of the memory that it needs. At most {MAX_LARGE_PATTERNS} patterns in a schema may be large. {SHARE}. \
                 To make it smaller, {SHRINK}",
                LARGE_PATTERN_SIZE / 1024
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    use crate::{Metadata, PublicKey, SignatureAlgorithm, SigningKey};

    static KEY: LazyLock<SigningKey> =
        LazyLock::new(|| SigningKey::generate(SignatureAlgorithm::MlDsa65).unwrap());

    fn document(
        signer: &str,
        record_type: &str,
        schema: &ContentHash,
        format: DataFormat,
        data: &[u8],
    ) -> Document {
        let metadata = Metadata {
            signer: signer.parse().unwrap(),
            timestamp: "2026-12-25T14:30:00Z".parse().unwrap(),
            record_type: record_type.parse().unwrap(),
            schema: SchemaReference::Hash(schema.clone()),
            data_format: format,
        };
        Document::sign(metadata, data, &*KEY).unwrap()
    }

    fn schema_document(signer: &str, data: &Value) -> Document {
        let root = built_in_schema(JSON_SCHEMA).unwrap();
        document(
            signer,
            JSON_SCHEMA,
            &root,
            DataFormat::Json,
            data.to_string().as_bytes(),
        )
    }

    fn json(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn product_schema() -> Value {
        json(
            r#"{"name":"product","version":1,"schema":{"type":"object","required":["sku"],
                 "properties":{"sku":{"type":"string","pattern":"^[A-Z]+$"},"$ref":{"type":"string"}}}}"#,
        )
    }

    #[test]
    fn record_type_names_are_limited() {
        for name in ["a", "json_schema", &"a".repeat(64)] {
            assert_eq!(name.parse::<RecordType>().unwrap().as_str(), name);
        }
        for name in ["", "A", "1a", "_a", "a-b", "a b", "é", &"a".repeat(65)] {
            assert_eq!(name.parse::<RecordType>(), Err(Error::MalformedRecordType));
        }
    }

    fn built_in(name: &str) -> &'static BuiltInSchema {
        SCHEMAS.iter().find(|s| s.name == name).unwrap()
    }

    #[test]
    fn built_in_schemas_conform_to_their_own_schemas() {
        let set = SchemaSet::new();
        let root = &set.schemas[&ROOT_HASH.parse().unwrap()];
        for built_in in SCHEMAS {
            let document = Document::from_bytes(built_in.document).unwrap();
            assert_eq!(document.signer().to_string(), "schemas@supply-link");
            // Check even the root against itself, which `check` takes for granted.
            let data = parse_json(document.data()).unwrap();
            assert_eq!(
                root.checker.check(DataFormat::Json, document.data()),
                Ok(())
            );
            assert_eq!(set.check(&document), Ok(()));
            assert_eq!(schema_safety::check(&data["schema"]), Ok(()));
        }
    }

    #[test]
    fn built_in_schemas_have_valid_signatures() {
        let key = include_str!("../schemas/signed/public_key.txt").trim_end();
        let key = URL_SAFE_NO_PAD.decode(key).unwrap();
        let key = PublicKey::from_bytes(SignatureAlgorithm::MlDsa65, &key).unwrap();
        for built_in in SCHEMAS {
            let document = Document::from_bytes(built_in.document).unwrap();
            assert_eq!(document.verify(&key), Ok(()), "{}", built_in.name);
        }
    }

    #[test]
    fn built_in_schemas_match_their_sources() {
        for built_in in SCHEMAS {
            let path = format!(
                "{}/schemas/source/{}.json",
                env!("CARGO_MANIFEST_DIR"),
                built_in.name
            );
            let source = std::fs::read_to_string(path).unwrap();
            let document = Document::from_bytes(built_in.document).unwrap();
            assert_eq!(
                document.data(),
                source.trim_end().as_bytes(),
                "run: cargo run --example build_schemas"
            );
        }
    }

    #[test]
    fn trusted_hash_cannot_be_reused_for_another_purpose() {
        let mut set = SchemaSet::new();
        let receipt = built_in("receipt");
        for misused in [
            BuiltInSchema {
                name: "key_change",
                ..*receipt
            },
            BuiltInSchema {
                schema: ROOT,
                ..*receipt
            },
        ] {
            let result = set.add_built_in(&misused);
            assert!(matches!(result, Err(Error::UntrustedSchema(_))));
        }
    }

    #[test]
    fn anyone_can_add_a_record_type() {
        let mut set = SchemaSet::new();
        let schema = schema_document("admin@a", &product_schema());
        let hash = schema.hash();
        let product = |hash: &ContentHash, data: &str| {
            document(
                "admin@b",
                "product",
                hash,
                DataFormat::Json,
                data.as_bytes(),
            )
        };
        let good = r#"{"sku":"ABC"}"#;
        assert_eq!(
            set.check(&product(&hash, good)),
            Err(Error::UnknownSchema(SchemaReference::Hash(hash.clone())))
        );

        // Adding it again has no effect.
        for _ in 0..2 {
            assert_eq!(set.add(&schema), Ok(()));
        }
        assert_eq!(set.check(&product(&hash, good)), Ok(()));
        for data in ["{}", r#"{"sku":"abc"}"#, r#"{"sku":[]}"#] {
            let result = set.check(&product(&hash, data));
            assert!(matches!(result, Err(Error::SchemaViolation(_))));
        }
        let other_type = document("admin@b", "order", &hash, DataFormat::Json, good.as_bytes());
        assert!(matches!(
            set.check(&other_type),
            Err(Error::SchemaViolation(_))
        ));
        let bson = document(
            "admin@b",
            "product",
            &hash,
            DataFormat::Bson,
            b"\x05\0\0\0\0",
        );
        assert!(matches!(set.check(&bson), Err(Error::SchemaViolation(_))));
    }

    #[test]
    fn unsafe_or_unknown_schema_features_are_rejected() {
        let set = SchemaSet::new();
        let validate = |schema: Value| {
            let mut data = product_schema();
            data["schema"] = schema;
            set.read_new(&schema_document("admin@a", &data)).map(drop)
        };
        for schema in [
            r##"{"$ref":"#/$defs/a","$defs":{"a":{"$ref":"#/$defs/a"}}}"##,
            r#"{"$ref":"https://example.com/schema"}"#,
            r#"{"$id":"https://example.com/schema"}"#,
            r#"{"format":"email"}"#,
            r#"{"pattern":"("}"#,
            r#"{"pattern":"(((a{1000}){1000}){1000}"}"#,
            r#"{"type":"date"}"#,
            "true",
        ] {
            assert!(validate(json(schema)).is_err(), "{schema}");
        }
        let long = serde_json::json!({"description": "x".repeat(MAX_SCHEMA_SIZE)});
        assert!(matches!(validate(long), Err(Error::InvalidSchema(_))));
        // The message says what is wrong and where.
        let message = validate(json(r#"{"items":{"format":"email"}}"#)).unwrap_err();
        let message = message.to_string();
        assert!(message.contains("format"), "{message}");
        assert!(message.contains("/schema/items"), "{message}");
        let tree = r##"{"$ref":"#/$defs/a","$defs":{"a":{"items":{"$ref":"#/$defs/a"}}}}"##;
        assert!(validate(json(tree)).is_ok());
    }

    #[test]
    fn patterns_are_checked_in_schemas_for_json_and_bson() {
        let set = SchemaSet::new();
        let validate = |record_type: &str, schema: Value| {
            let mut data = product_schema();
            data["schema"] = schema;
            let schema = document(
                "admin@a",
                record_type,
                &built_in_schema(record_type).unwrap(),
                DataFormat::Json,
                data.to_string().as_bytes(),
            );
            set.read_new(&schema).map(drop).map_err(|e| e.to_string())
        };
        let many = |count: usize, pattern: &str| -> Value {
            let field = serde_json::json!({ "pattern": pattern });
            let fields = (0..count).map(|i| (i.to_string(), field.clone()));
            serde_json::json!({ "properties": fields.collect::<serde_json::Map<_, _>>() })
        };
        for record_type in [JSON_SCHEMA, BSON_SCHEMA] {
            for (schema, expected) in [
                (
                    r#"{"properties":{"code":{"pattern":"("}}}"#,
                    r##"the pattern "(" at "#/properties/code" is not a valid"##,
                ),
                (r#"{"items":{"pattern":"^(?=a)"}}"#, "Look-ahead"),
                (
                    r#"{"anyOf":[{"pattern":"^(a{90}){90}$"}]}"#,
                    r##"at "#/anyOf/0" has a size of more than 128 KB"##,
                ),
                (
                    r#"{"$defs":{"unused":{"additionalProperties":{"pattern":"("}}}}"#,
                    r##"at "#/$defs/unused/additionalProperties" is not a valid"##,
                ),
            ] {
                let message = validate(record_type, json(schema)).unwrap_err();
                assert!(message.contains(expected), "{message}");
            }
            // A field that is called `pattern` is not a pattern.
            let field = json(r#"{"properties":{"pattern":{"title":"("}}}"#);
            assert!(validate(record_type, field).is_ok());
            assert!(validate(record_type, many(MAX_PATTERNS, "^a$")).is_ok());
            let message = validate(record_type, many(MAX_PATTERNS + 1, "^a$")).unwrap_err();
            assert!(message.contains("more than 100 uses"), "{message}");
            // Names in any language need a large pattern.
            let names = r"^\p{L}+( \p{L}+)*$";
            assert!(validate(record_type, many(MAX_LARGE_PATTERNS, names)).is_ok());
            let message = validate(record_type, many(MAX_LARGE_PATTERNS + 1, names)).unwrap_err();
            assert!(message.contains("At most 10 patterns"), "{message}");
        }
    }

    #[test]
    fn mistakes_are_found_in_schemas_for_json_and_bson() {
        let set = SchemaSet::new();
        for record_type in [JSON_SCHEMA, BSON_SCHEMA] {
            let validate = |schema: &str| {
                let mut data = product_schema();
                data["schema"] = json(schema);
                let schema = document(
                    "admin@a",
                    record_type,
                    &built_in_schema(record_type).unwrap(),
                    DataFormat::Json,
                    data.to_string().as_bytes(),
                );
                set.read_new(&schema).map(drop).map_err(|e| e.to_string())
            };
            for (schema, expected) in [
                (
                    r#"{"properties":{"code":{"minLength":5,"maxLength":2}}}"#,
                    r##"at "#/properties/code", "minLength" is 5 but "maxLength" is 2, so no text"##,
                ),
                (r#"{"minItems":1,"maxItems":0}"#, "so no array can conform"),
                (
                    r#"{"pattern":"^\\p{Greek}+$"}"#,
                    r##"the pattern "^\\p{Greek}+$" at "#" uses a group of Unicode"##,
                ),
                (
                    r#"{"minimum":0.5,"maximum":-1}"#,
                    "so no number can conform",
                ),
                (
                    r#"{"minimum":999999999999999,"maximum":999999999999998}"#,
                    "so no number can conform",
                ),
                (
                    r##"{"$ref":"#/$defs/a-b","$defs":{"a":{}}}"##,
                    r##""#" has or uses a definition with the name "a-b". The name"##,
                ),
                (
                    r#"{"$defs":{"homeAddress":{}}}"#,
                    r#"with the name "homeAddress""#,
                ),
                (r#"{"$defs":{"_a":{}}}"#, "must start with a letter"),
                (r#"{"$defs":{"2a":{}}}"#, "must start with a letter"),
                (r#"{"$defs":{"":{}}}"#, "must start with a letter"),
                (
                    r#"{"items":{"$defs":{"a b":{}}}}"#,
                    r##""#/items" has or uses"##,
                ),
                (
                    r#"{"$ref":"https://example.com/a"}"#,
                    r##"must have the form "#/$defs/name""##,
                ),
                // Definitions that nothing uses.
                (
                    r#"{"$defs":{"a":{"minItems":2,"maxItems":1}}}"#,
                    r##"at "#/$defs/a", "minItems" is 2"##,
                ),
                (
                    r##"{"$defs":{"a":{"$ref":"#/$defs/missing"}}}"##,
                    "which does not exist",
                ),
                (
                    r##"{"$defs":{"a":{"$ref":"#/$defs/b"},"b":{"$ref":"#/$defs/a"}}}"##,
                    "refers back to itself",
                ),
                (
                    r##"{"$defs":{"a":{"anyOf":[{"items":{"$ref":"#/$defs/a"}},
                        {"items":{"$ref":"#/$defs/a"}}]}}}"##,
                    "would multiply",
                ),
                (
                    r##"{"items":{"$defs":{"a":{"$ref":"#/$defs/missing"}}}}"##,
                    r##""#/items/$defs/a" refers to"##,
                ),
            ] {
                let message = validate(schema).unwrap_err();
                assert!(message.contains(expected), "{message}");
            }
            for schema in [
                r#"{"minLength":2,"maxLength":2,"minItems":0,"maxItems":0}"#,
                r#"{"minimum":-1.5,"maximum":-1.5}"#,
                r#"{"minimum":5}"#,
                // Fields with these names are not limits.
                r#"{"properties":{"minimum":{"minimum":5},"maximum":{"maximum":2}}}"#,
                r##"{"$defs":{"tree":{"items":{"$ref":"#/$defs/tree"}}}}"##,
                r##"{"$ref":"#/$defs/address_v2","$defs":{"address_v2":{}}}"##,
            ] {
                assert!(validate(schema).is_ok(), "{schema}");
            }
            for (length, is_allowed) in [(64, true), (65, false)] {
                let name = "a".repeat(length);
                let schema = format!(r##"{{"$ref":"#/$defs/{name}","$defs":{{"{name}":{{}}}}}}"##);
                assert_eq!(validate(&schema).is_ok(), is_allowed);
            }
        }
    }

    #[test]
    fn new_versions_must_follow_the_previous_one() {
        let mut set = SchemaSet::new();
        let first = schema_document("schemas@a", &product_schema());
        set.add(&first).unwrap();
        let next = |signer: &str, name: &str, version: u64| {
            let mut data = product_schema();
            data["name"] = name.into();
            data["version"] = version.into();
            data["previous"] = first.hash().to_string().into();
            schema_document(signer, &data)
        };
        for bad in [
            next("admin@a", "product", 2),
            next("schemas@b", "product", 2),
            next("schemas@a", "order", 2),
            next("schemas@a", "product", 1),
        ] {
            assert!(matches!(set.add(&bad), Err(Error::InvalidSchema(_))));
        }
        let second = next("schemas@a", "product", 2);
        // The previous version must be available.
        let previous = SchemaReference::Hash(first.hash());
        assert_eq!(
            SchemaSet::new().add(&second),
            Err(Error::UnknownSchema(previous))
        );
        set.add(&second).unwrap();
        for hash in [&first.hash(), &second.hash()] {
            let data = br#"{"sku":"A"}"#;
            let product = document("admin@b", "product", hash, DataFormat::Json, data);
            assert_eq!(set.check(&product), Ok(()));
        }
    }

    #[test]
    fn newer_version_of_a_built_in_schema_is_reported_as_unsupported() {
        let mut set = SchemaSet::new();
        let mut data = json(r#"{"name":"receipt","version":2,"schema":{}}"#);
        let untrusted = Err(Error::UntrustedSchema("receipt".parse().unwrap()));
        assert_eq!(set.add(&schema_document("admin@a", &data)), untrusted);

        data["previous"] = built_in("receipt").hash.into();
        assert!(set.add(&schema_document("admin@a", &data)).is_err());
        let newer = schema_document("schemas@supply-link", &data);
        set.add(&newer).unwrap();
        let hash = newer.hash();
        assert_eq!(
            set.check(&document("a@b", "receipt", &hash, DataFormat::Json, b"{}")),
            Err(Error::UnsupportedSchemaVersion {
                record_type: "receipt".parse().unwrap(),
                version: 2
            })
        );
    }

    #[test]
    fn new_version_can_change_the_data_format() {
        let mut set = SchemaSet::new();
        let add = |set: &mut SchemaSet, format, data: &str| {
            let root = built_in_schema(format).unwrap();
            let schema = document("admin@a", format, &root, DataFormat::Json, data.as_bytes());
            set.add(&schema).unwrap();
            schema.hash()
        };
        let first = add(
            &mut set,
            JSON_SCHEMA,
            r#"{"name":"product","version":1,"schema":{"type":"object"}}"#,
        );
        let second = format!(
            r#"{{"name":"product","version":2,"previous":"{first}","schema":{{"bsonType":"object"}}}}"#
        );
        let second = add(&mut set, BSON_SCHEMA, &second);

        let check = |schema, format| {
            let data: &[u8] = match format {
                DataFormat::Json => b"{}",
                DataFormat::Bson => b"\x05\0\0\0\0",
            };
            set.check(&document("admin@b", "product", schema, format, data))
        };
        assert_eq!(check(&first, DataFormat::Json), Ok(()));
        assert_eq!(check(&second, DataFormat::Bson), Ok(()));
        for (schema, format) in [(&first, DataFormat::Bson), (&second, DataFormat::Json)] {
            assert!(matches!(
                check(schema, format),
                Err(Error::SchemaViolation(_))
            ));
        }
    }

    #[test]
    fn bson_documents_are_checked() {
        let mut set = SchemaSet::new();
        let schema = |rule: &str| {
            let data = format!(r#"{{"name":"product","version":1,"schema":{rule}}}"#);
            let root = built_in_schema(BSON_SCHEMA).unwrap();
            let data = data.as_bytes();
            document("admin@a", BSON_SCHEMA, &root, DataFormat::Json, data)
        };
        let good =
            schema(r#"{"required":["price"],"properties":{"price":{"bsonType":"decimal"}}}"#);
        set.add(&good).unwrap();
        let price: bson::Decimal128 = "9.99".parse().unwrap();
        let check = |data: bson::Document| {
            let data = data.to_vec().unwrap();
            let format = DataFormat::Bson;
            set.check(&document("admin@b", "product", &good.hash(), format, &data))
        };
        assert_eq!(check(bson::doc! { "price": price }), Ok(()));
        for data in [bson::doc! {}, bson::doc! { "price": 9.99 }] {
            assert!(matches!(check(data), Err(Error::SchemaViolation(_))));
        }

        let mistaken = schema(r#"{"properties":{"made":{"bsonType":"date","minimum":5}}}"#);
        assert!(matches!(
            SchemaSet::new().add(&mistaken),
            Err(Error::InvalidSchema(reason)) if reason.contains("has no effect")
        ));
    }
}
