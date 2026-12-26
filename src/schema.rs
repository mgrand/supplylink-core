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
//! The library includes the schemas that it depends on, and trusts them by hash.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use jsonschema::{Draft, PatternOptions, Validator};
use serde::Deserialize;
use serde_json::Value;

use crate::builtin_schemas::{ROOT_HASH, SCHEMAS};
use crate::{ContentHash, DataFormat, Document, Error, PrincipalId};

/// The name of the record type of schemas for JSON.
const JSON_SCHEMA: &str = "json_schema";
/// The name of the record type of schemas for BSON.
const BSON_SCHEMA: &str = "bson_schema";
const ROOT: &str = "root";

/// The most bytes that the data of a schema document may have.
const MAX_SCHEMA_SIZE: usize = 64 * 1024;
/// The most memory that a compiled pattern in a schema may use.
const MAX_PATTERN_SIZE: usize = 1024 * 1024;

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

/// The hash of the built-in schema for a record type.
pub(crate) fn built_in_schema(record_type: &str) -> Option<ContentHash> {
    let schema = SCHEMAS.iter().find(|s| s.name == record_type)?;
    Some(schema.hash.parse().expect("built-in hashes are valid"))
}

/// The result of checking a document against its schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum SchemaCheck {
    /// The data conforms to the schema.
    Conforms,
    /// The data is BSON, which cannot be checked against a schema yet.
    NotChecked,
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

#[derive(Debug, Clone)]
struct Schema {
    name: RecordType,
    version: u64,
    signer: PrincipalId,
    /// Whether this is a built-in schema.
    trusted: bool,
    /// Whether this is a built-in schema or a later version of one.
    from_trusted: bool,
    /// How to check JSON. There is none for BSON.
    validator: Option<Validator>,
}

/// The schemas that are available for checking documents.
#[derive(Debug, Clone)]
pub struct SchemaSet {
    schemas: HashMap<ContentHash, Schema>,
}

impl Default for SchemaSet {
    fn default() -> Self {
        Self::new()
    }
}

impl SchemaSet {
    /// Creates a set that contains the built-in schemas.
    pub fn new() -> Self {
        let mut set = Self {
            schemas: HashMap::new(),
        };
        for built_in in SCHEMAS {
            set.add_built_in(built_in)
                .unwrap_or_else(|e| panic!("built-in schema {}: {e}", built_in.name));
        }
        set
    }

    fn add_built_in(
        &mut self,
        built_in: &crate::builtin_schemas::BuiltInSchema,
    ) -> Result<(), Error> {
        let document = Document::from_bytes(built_in.document)?;
        let schema = self.read(&document, true)?;
        // A trusted hash is only good for the purpose that it was listed for.
        if document.hash().to_string() != built_in.hash
            || document.schema().to_string() != built_in.schema
            || schema.name.as_str() != built_in.name
        {
            return Err(Error::UntrustedSchema(schema.name));
        }
        self.schemas.insert(document.hash(), schema);
        Ok(())
    }

    /// Adds the schema in a document.
    ///
    /// The caller must already have checked that the document was signed by the principal
    /// that it names, because that is what shows that a new version of a schema comes
    /// from the same principal as the previous version.
    pub(crate) fn add(&mut self, document: &Document) -> Result<(), Error> {
        let hash = document.hash();
        if self.schemas.contains_key(&hash) {
            return Ok(());
        }
        let _ = self.check(document)?;
        let schema = self.read(document, false)?;
        self.schemas.insert(hash, schema);
        Ok(())
    }

    /// Whether the schema with this hash is available.
    pub fn contains(&self, hash: &ContentHash) -> bool {
        self.schemas.contains_key(hash)
    }

    /// Checks a document against the schema that it refers to. This does not verify the
    /// document's signature.
    pub fn check(&self, document: &Document) -> Result<SchemaCheck, Error> {
        let schema = match document.schema() {
            // Reading the document established that it is the built-in one.
            SchemaReference::Root => return Ok(SchemaCheck::Conforms),
            SchemaReference::Hash(hash) => self
                .schemas
                .get(hash)
                .ok_or_else(|| Error::UnknownSchema(hash.clone()))?,
        };
        if schema.name != *document.record_type() {
            return Err(Error::SchemaViolation(format!(
                "the schema describes {}, not {}",
                schema.name,
                document.record_type()
            )));
        }
        if !schema.trusted && built_in_schema(schema.name.as_str()).is_some() {
            return Err(if schema.from_trusted {
                Error::UnsupportedSchemaVersion {
                    record_type: schema.name.clone(),
                    version: schema.version,
                }
            } else {
                Error::UntrustedSchema(schema.name.clone())
            });
        }
        match (&schema.validator, document.data_format()) {
            (Some(validator), DataFormat::Json) => {
                let data = parse_json(document.data())?;
                validator
                    .validate(&data)
                    .map_err(|e| Error::SchemaViolation(e.to_string()))?;
                Ok(SchemaCheck::Conforms)
            }
            (None, DataFormat::Bson) => Ok(SchemaCheck::NotChecked),
            _ => Err(Error::SchemaViolation(
                "the schema is for the other data format".to_owned(),
            )),
        }
    }

    fn read(&self, document: &Document, trusted: bool) -> Result<Schema, Error> {
        let invalid = |reason: &str| Error::InvalidSchema(reason.to_owned());
        let is_json = match document.record_type().as_str() {
            JSON_SCHEMA => true,
            BSON_SCHEMA => false,
            _ => return Err(invalid("the document is not a schema")),
        };
        if document.data().len() > MAX_SCHEMA_SIZE {
            return Err(invalid("the schema is too large"));
        }
        let data: SchemaData = serde_json::from_slice(document.data())
            .map_err(|e| Error::InvalidSchema(e.to_string()))?;
        if !trusted {
            check_no_references(&data.schema)?;
        }

        let name: RecordType = data.name.parse()?;
        let mut from_trusted = trusted;
        if let Some(previous) = data.previous {
            let hash = previous.parse()?;
            let previous = self.schemas.get(&hash).ok_or(Error::UnknownSchema(hash))?;
            if previous.name != name {
                return Err(invalid("the previous version has a different name"));
            }
            if previous.version >= data.version {
                return Err(invalid("the version is not higher than the previous one"));
            }
            if previous.signer != *document.signer() {
                return Err(invalid("the previous version has a different signer"));
            }
            from_trusted |= previous.from_trusted;
        }
        Ok(Schema {
            name,
            version: data.version,
            signer: document.signer().clone(),
            trusted,
            from_trusted,
            validator: is_json.then(|| compile(&data.schema)).transpose()?,
        })
    }
}

fn parse_json(data: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice(data).map_err(|e| Error::SchemaViolation(e.to_string()))
}

fn compile(schema: &Value) -> Result<Validator, Error> {
    // This pattern engine takes linear time, so a pattern cannot be made to run forever.
    jsonschema::options()
        .with_draft(Draft::Draft202012)
        .with_pattern_options(PatternOptions::regex().size_limit(MAX_PATTERN_SIZE))
        .build(schema)
        .map_err(|e| Error::InvalidSchema(e.to_string()))
}

/// Rejects `$ref`, which only built-in schemas may use. In a schema from a stranger, it
/// could make checking a document take exponential time or never finish.
fn check_no_references(schema: &Value) -> Result<(), Error> {
    let Some(schema) = schema.as_object() else {
        return Ok(());
    };
    if schema.contains_key("$ref") {
        return Err(Error::InvalidSchema("references are not allowed".into()));
    }
    let subschemas = ["items", "additionalProperties"]
        .into_iter()
        .filter_map(|k| schema.get(k));
    let in_objects = ["properties", "$defs"]
        .into_iter()
        .filter_map(|k| schema.get(k)?.as_object())
        .flat_map(|o| o.values());
    let in_arrays = schema
        .get("anyOf")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    subschemas
        .chain(in_objects)
        .chain(in_arrays)
        .try_for_each(check_no_references)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Metadata, SignatureAlgorithm, SigningKey};
    use std::sync::LazyLock;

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
        Document::sign(metadata, data, &KEY).unwrap()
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

    #[test]
    fn built_in_schemas_conform_to_their_own_schemas() {
        let set = SchemaSet::new();
        let root = &set.schemas[&ROOT_HASH.parse().unwrap()];
        for built_in in SCHEMAS {
            let document = Document::from_bytes(built_in.document).unwrap();
            assert_eq!(document.signer().to_string(), "schemas@supply-link");
            // Check even the root against itself, which `check` takes for granted.
            let data = parse_json(document.data()).unwrap();
            root.validator.as_ref().unwrap().validate(&data).unwrap();
            assert_eq!(set.check(&document), Ok(SchemaCheck::Conforms));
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
        use crate::builtin_schemas::BuiltInSchema;
        let mut set = SchemaSet::new();
        let receipt = SCHEMAS.iter().find(|s| s.name == "receipt").unwrap();
        for (name, schema) in [("key_change", receipt.schema), ("receipt", ROOT)] {
            let misused = BuiltInSchema {
                name,
                schema,
                ..*receipt
            };
            assert!(matches!(
                set.add_built_in(&misused),
                Err(Error::UntrustedSchema(_))
            ));
        }
    }

    #[test]
    fn anyone_can_add_a_record_type() {
        let mut set = SchemaSet::new();
        let schema = schema_document("admin@a", &product_schema());
        let hash = schema.hash();
        let product = |data: &str| {
            document(
                "admin@b",
                "product",
                &hash,
                DataFormat::Json,
                data.as_bytes(),
            )
        };

        assert_eq!(
            set.check(&product("{}")),
            Err(Error::UnknownSchema(hash.clone()))
        );
        set.add(&schema).unwrap();
        assert_eq!(
            set.check(&product(r#"{"sku":"ABC"}"#)),
            Ok(SchemaCheck::Conforms)
        );
        for data in ["{}", r#"{"sku":"abc"}"#, "[]"] {
            assert!(matches!(
                set.check(&product(data)),
                Err(Error::SchemaViolation(_))
            ));
        }
        let other_type = document(
            "admin@b",
            "order",
            &hash,
            DataFormat::Json,
            br#"{"sku":"ABC"}"#,
        );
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
        let mut set = SchemaSet::new();
        for schema in [
            r##"{"$ref":"#/$defs/a","$defs":{"a":{"$ref":"#/$defs/a"}}}"##,
            r##"{"items":{"anyOf":[{"properties":{"x":{"$ref":"#/$defs/a"}}}]},"$defs":{"a":{}}}"##,
            r#"{"$ref":"https://example.com/schema"}"#,
            r#"{"$id":"https://example.com/schema"}"#,
            r#"{"format":"email"}"#,
            r#"{"pattern":"("}"#,
            r#"{"pattern":"(((a{1000}){1000}){1000}"}"#,
            r#"{"type":"date"}"#,
            "true",
        ] {
            let mut data = product_schema();
            data["schema"] = json(schema);
            assert!(
                set.add(&schema_document("admin@a", &data)).is_err(),
                "{schema}"
            );
        }
        let mut data = product_schema();
        data["description"] = "x".repeat(MAX_SCHEMA_SIZE).into();
        assert!(set.add(&schema_document("admin@a", &data)).is_err());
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
        set.add(&second).unwrap();
        for schema in [&first, &second] {
            let old = document(
                "admin@b",
                "product",
                &schema.hash(),
                DataFormat::Json,
                br#"{"sku":"A"}"#,
            );
            assert_eq!(set.check(&old), Ok(SchemaCheck::Conforms));
        }
    }

    #[test]
    fn built_in_record_types_need_a_trusted_schema() {
        let mut set = SchemaSet::new();
        let receipt =
            |schema: &Document| document("a@b", "receipt", &schema.hash(), DataFormat::Json, b"{}");
        let mut data = json(r#"{"name":"receipt","version":2,"schema":{}}"#);
        let imposter = schema_document("admin@a", &data);
        set.add(&imposter).unwrap();
        assert_eq!(
            set.check(&receipt(&imposter)),
            Err(Error::UntrustedSchema("receipt".parse().unwrap()))
        );

        data["previous"] = built_in_schema("receipt").unwrap().to_string().into();
        assert!(set.add(&schema_document("admin@a", &data)).is_err());
        let newer = schema_document("schemas@supply-link", &data);
        set.add(&newer).unwrap();
        assert_eq!(
            set.check(&receipt(&newer)),
            Err(Error::UnsupportedSchemaVersion {
                record_type: "receipt".parse().unwrap(),
                version: 2
            })
        );

        // A schema cannot be used as the schema for schemas.
        let lax = schema_document(
            "admin@a",
            &json(r#"{"name":"json_schema","version":1,"schema":{}}"#),
        );
        set.add(&lax).unwrap();
        let data = product_schema().to_string();
        let schema = document(
            "admin@a",
            JSON_SCHEMA,
            &lax.hash(),
            DataFormat::Json,
            data.as_bytes(),
        );
        assert_eq!(
            set.add(&schema),
            Err(Error::UntrustedSchema(JSON_SCHEMA.parse().unwrap()))
        );
    }

    #[test]
    fn bson_is_reported_as_not_checked() {
        let mut set = SchemaSet::new();
        let schema = document(
            "admin@a",
            BSON_SCHEMA,
            &built_in_schema(BSON_SCHEMA).unwrap(),
            DataFormat::Json,
            br#"{"name":"product","version":1,"schema":{"bsonType":"object"}}"#,
        );
        set.add(&schema).unwrap();
        let product = document(
            "admin@b",
            "product",
            &schema.hash(),
            DataFormat::Bson,
            b"\x05\0\0\0\0",
        );
        assert_eq!(set.check(&product), Ok(SchemaCheck::NotChecked));
    }
}
