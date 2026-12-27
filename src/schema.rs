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
//! Ordinary documents do not refer to schema documents directly. A schema validator checks
//! each schema document and produces a `validated_schema` document for it, which is signed
//! by `schemas@supply-link`. The `schema` field of a document is the hash of a
//! `validated_schema` document. See [`crate::SchemaValidator`].
//!
//! Two record types cannot use this mechanism, because it depends on them and no document
//! can contain its own hash, even indirectly. Documents whose record type is `json_schema`
//! or `validated_schema` therefore refer directly to schema documents that are built into
//! the library.
//!
//! The library includes the schemas that it depends on, and trusts them by hash.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;
use std::sync::LazyLock;

use jsonschema::{Draft, PatternOptions, ValidationError, Validator};
use serde::Deserialize;
use serde_json::Value;

use crate::builtin_schemas::{BuiltInSchema, ROOT_HASH, SCHEMAS};
use crate::records::{Record, ValidatedSchema};
use crate::{ContentHash, DataFormat, Document, Error, PrincipalId, schema_safety};

/// The name of the record type of schemas for JSON.
const JSON_SCHEMA: &str = "json_schema";
/// The name of the record type of schemas for BSON.
const BSON_SCHEMA: &str = "bson_schema";
const ROOT: &str = "root";
/// The record types that the schema mechanism depends on. Their documents refer directly
/// to built-in schema documents.
const MECHANISM: &[&str] = &[JSON_SCHEMA, ValidatedSchema::TYPE];

/// The most bytes that the data of a schema document may have.
const MAX_SCHEMA_SIZE: usize = 64 * 1024;
/// The limit on the size of a compiled pattern in a schema, in bytes. The pattern engine
/// can use several times as much memory as this.
const MAX_PATTERN_SIZE: usize = 128 * 1024;
/// The size above which a compiled pattern counts as large, in bytes.
const LARGE_PATTERN_SIZE: usize = 16 * 1024;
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
    /// The hash of a `validated_schema` document, or of a built-in schema document if the
    /// document's record type is `json_schema` or `validated_schema`.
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
    let hash = schema.validated.map_or(schema.hash, |(hash, _)| hash);
    Some(hash.parse().expect("built-in hashes are valid"))
}

/// Checks JSON data against the built-in schema for a record type.
pub(crate) fn check_built_in(record_type: &str, data: &[u8]) -> Result<(), Error> {
    static BUILT_IN: LazyLock<SchemaSet> = LazyLock::new(SchemaSet::new);
    let schema = BUILT_IN.schemas.values().find(|s| s.name.0 == record_type);
    let schema = schema.expect("every record has a built-in schema");
    check_json(schema.validator.as_ref().expect("records are JSON"), data)
}

/// The principal that signs `validated_schema` documents.
pub(crate) fn validator_id() -> PrincipalId {
    "schemas@supply-link".parse().expect("the ID is valid")
}

/// The result of checking a document against its schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
#[non_exhaustive]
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

#[derive(Clone)]
struct Schema {
    name: RecordType,
    version: u64,
    signer: PrincipalId,
    /// Whether this is a built-in schema.
    built_in: bool,
    /// How to check JSON. There is none for BSON.
    validator: Option<Validator>,
}

/// The schemas that are available for checking documents.
#[derive(Clone)]
pub struct SchemaSet {
    /// Schemas by the hashes of their schema documents.
    schemas: HashMap<ContentHash, Schema>,
    /// The hashes of schema documents by those of the `validated_schema` documents.
    validated: HashMap<ContentHash, ContentHash>,
}

impl fmt::Debug for SchemaSet {
    /// Gives only the name and version of each schema.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut schemas: Vec<_> = self
            .schemas
            .values()
            .map(|s| (&s.name.0, s.version))
            .collect();
        schemas.sort_unstable();
        f.write_str("SchemaSet ")?;
        f.debug_list().entries(schemas).finish()
    }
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
            validated: HashMap::new(),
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
        let schema = read(&document, true)?;
        // A trusted hash is only good for the purpose that it was listed for.
        if hash.to_string() != built_in.hash
            || document.schema().to_string() != built_in.schema
            || schema.name.as_str() != built_in.name
        {
            return Err(Error::UntrustedSchema(schema.name));
        }
        if let Some((validated_hash, bytes)) = built_in.validated {
            let validated = Document::from_bytes(bytes)?;
            if validated.hash().to_string() != validated_hash
                || self.read_validated(&validated)?.schema_document != hash
            {
                return Err(Error::UntrustedSchema(schema.name));
            }
            self.validated.insert(validated.hash(), hash.clone());
        }
        self.schemas.insert(hash, schema);
        Ok(())
    }

    /// Makes a validated schema available for checking documents.
    ///
    /// The caller must already have checked the signature of the `validated_schema`
    /// document. It vouches for the schema document, so that needs no further checks.
    pub(crate) fn add(&mut self, validated: &Document, schema: &Document) -> Result<(), Error> {
        let details = self.read_validated(validated)?;
        let hash = schema.hash();
        if details.schema_document != hash {
            return Err(Error::InvalidSchema(
                "the validated schema is a different document".to_owned(),
            ));
        }
        let new = match self.schemas.get(&hash) {
            Some(_) => None,
            None => Some(read(schema, false)?),
        };
        // Check this even if the schema is already available, so that all nodes agree.
        let schema = new.as_ref().unwrap_or_else(|| &self.schemas[&hash]);
        if schema.name != details.name || schema.version != details.version {
            return Err(Error::InvalidSchema(
                "the name or version is not the one that was validated".to_owned(),
            ));
        }
        if let Some(schema) = new {
            self.schemas.insert(hash.clone(), schema);
        }
        self.validated.insert(validated.hash(), hash);
        Ok(())
    }

    fn read_validated(&self, document: &Document) -> Result<ValidatedSchema, Error> {
        let details = ValidatedSchema::read(document)?;
        let _ = self.check(document)?;
        if *document.signer() != validator_id() {
            return Err(Error::NotAuthorized);
        }
        Ok(details)
    }

    /// Decides whether a schema document is valid and safe to use. The caller must already
    /// have checked its signature. Returns the schema's name and version.
    pub(crate) fn validate(&self, document: &Document) -> Result<(RecordType, u64), Error> {
        let invalid = |reason: &str| Error::InvalidSchema(reason.to_owned());
        if document.data().len() > MAX_SCHEMA_SIZE {
            return Err(Error::InvalidSchema(format!(
                "the schema document has {} bytes of data, but at most {MAX_SCHEMA_SIZE} are \
                 allowed",
                document.data().len()
            )));
        }
        let data = read_data(document)?;
        let _ = self.check(document)?;
        schema_safety::check(&data.schema)?;
        check_patterns(&data.schema)?;
        let schema = read(document, false)?;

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
        Ok((schema.name, schema.version))
    }

    /// The hash of the schema document that a `validated_schema` document vouches for, if
    /// the schema is not built in.
    pub(crate) fn needs_approval(&self, validated: &ContentHash) -> Option<&ContentHash> {
        let hash = self.validated.get(validated)?;
        (!self.schemas[hash].built_in).then_some(hash)
    }

    /// Whether the schema for this value of a document's `schema` field is available.
    pub fn contains(&self, reference: &ContentHash) -> bool {
        self.validated.contains_key(reference) || self.schemas.contains_key(reference)
    }

    /// Checks a document against the schema that it refers to. This does not verify the
    /// document's signature.
    pub fn check(&self, document: &Document) -> Result<SchemaCheck, Error> {
        let record_type = document.record_type();
        let is_mechanism = MECHANISM.contains(&record_type.as_str());
        let schema = match document.schema() {
            // Reading the document established that it is the built-in one.
            SchemaReference::Root => return Ok(SchemaCheck::Conforms),
            SchemaReference::Hash(hash) if is_mechanism => self.schemas.get(hash),
            SchemaReference::Hash(hash) => {
                if self.schemas.contains_key(hash) {
                    return Err(Error::SchemaNotValidated);
                }
                self.validated.get(hash).and_then(|h| self.schemas.get(h))
            }
        };
        let schema = schema.ok_or_else(|| Error::UnknownSchema(document.schema().clone()))?;
        if schema.name != *record_type {
            return Err(Error::SchemaViolation(format!(
                "the schema describes {}, not {record_type}",
                schema.name
            )));
        }
        // Only a later version of a built-in schema can have been validated with its name.
        if !schema.built_in && built_in_schema(schema.name.as_str()).is_some() {
            return Err(Error::UnsupportedSchemaVersion {
                record_type: schema.name.clone(),
                version: schema.version,
            });
        }
        match (&schema.validator, document.data_format()) {
            (Some(validator), DataFormat::Json) => {
                check_json(validator, document.data())?;
                Ok(SchemaCheck::Conforms)
            }
            (None, DataFormat::Bson) => Ok(SchemaCheck::NotChecked),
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

fn read(document: &Document, built_in: bool) -> Result<Schema, Error> {
    let data = read_data(document)?;
    let is_json = document.record_type().as_str() == JSON_SCHEMA;
    Ok(Schema {
        name: data.name.parse()?,
        version: data.version,
        signer: document.signer().clone(),
        built_in,
        validator: is_json.then(|| compile(&data.schema)).transpose()?,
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

fn compile(schema: &Value) -> Result<Validator, Error> {
    compile_with(schema, MAX_PATTERN_SIZE).map_err(|e| Error::InvalidSchema(describe(&e)))
}

fn compile_with(
    schema: &Value,
    max_pattern_size: usize,
) -> Result<Validator, ValidationError<'static>> {
    // This pattern engine takes linear time, so a pattern cannot be made to run forever.
    jsonschema::options()
        .with_draft(Draft::Draft202012)
        .with_pattern_options(PatternOptions::regex().size_limit(max_pattern_size))
        .build(schema)
}

/// Describes a problem and where in the data it is. The description may quote the data, so
/// its length is limited.
fn describe(error: &ValidationError) -> String {
    let place = match error.instance_path().as_str() {
        "" => "at the top level".to_owned(),
        path => format!("at {path:?}"),
    };
    let mut description = format!("{place}: {error}");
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
        let schema = serde_json::json!({ "pattern": pattern });
        let fits = |size| compile_with(&schema, size).is_ok();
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
        if fits(LARGE_PATTERN_SIZE) {
            return Ok(());
        }
        if !fits(MAX_PATTERN_SIZE) {
            return if fits(16 * MAX_PATTERN_SIZE) {
                invalid(format!(
                    "needs more than {} KB once it is prepared for use. To make it smaller, \
                     {SHRINK}",
                    MAX_PATTERN_SIZE / 1024
                ))
            } else {
                invalid(
                    "is not a valid regular expression, or is far too large. Look-ahead, \
                     look-behind and back-references are not supported"
                        .to_owned(),
                )
            };
        }
        self.large_count += 1;
        if self.large_count > MAX_LARGE_PATTERNS {
            return invalid(format!(
                "is large, which means that it needs more than {} KB once it is prepared for \
                 use. At most {MAX_LARGE_PATTERNS} patterns in a schema may be large. {SHARE}. \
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
    use crate::{Metadata, SignatureAlgorithm, SigningKey};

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

    /// Validates a schema document as a schema validator would, and adds it.
    fn validate_and_add(set: &mut SchemaSet, schema: &Document) -> Result<ContentHash, Error> {
        let (name, version) = set.validate(schema)?;
        let record = ValidatedSchema {
            schema_document: schema.hash(),
            name,
            version,
        };
        let validated = record.sign(&validator_id(), schema.timestamp(), &*KEY)?;
        set.add(&validated, schema)?;
        Ok(validated.hash())
    }

    #[test]
    fn built_in_schemas_conform_to_their_own_schemas() {
        let set = SchemaSet::new();
        let root = &set.schemas[&ROOT_HASH.parse().unwrap()];
        for built_in in SCHEMAS {
            let document = Document::from_bytes(built_in.document).unwrap();
            assert_eq!(*document.signer(), validator_id());
            // Check even the root against itself, which `check` takes for granted.
            let data = parse_json(document.data()).unwrap();
            root.validator.as_ref().unwrap().validate(&data).unwrap();
            assert_eq!(set.check(&document), Ok(SchemaCheck::Conforms));
            assert_eq!(schema_safety::check(&data["schema"]), Ok(()));
            assert_eq!(
                built_in.validated.is_none(),
                MECHANISM.contains(&built_in.name)
            );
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
        let validated = built_in("key_change").validated;
        for misused in [
            BuiltInSchema {
                name: "key_change",
                ..*receipt
            },
            BuiltInSchema {
                schema: ROOT,
                ..*receipt
            },
            BuiltInSchema {
                validated,
                ..*receipt
            },
        ] {
            let result = set.add_built_in(&misused);
            assert!(matches!(result, Err(Error::UntrustedSchema(_))));
        }
    }

    #[test]
    fn debug_output_lists_names_and_versions() {
        let output = format!("{:?}", SchemaSet::new());
        assert!(output.starts_with(r#"SchemaSet [("account_registration", 1), "#));
        assert_eq!(output.matches(", 1)").count(), SCHEMAS.len());
        assert!(output.len() < 400, "{output}");
    }

    #[test]
    fn anyone_can_add_a_record_type() {
        let mut set = SchemaSet::new();
        let schema = schema_document("admin@a", &product_schema());
        let hash = validate_and_add(&mut SchemaSet::new(), &schema).unwrap();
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
            Err(Error::UnknownSchema(SchemaReference::Hash(hash)))
        );

        let hash = validate_and_add(&mut set, &schema).unwrap();
        assert_eq!(set.check(&product(&hash, good)), Ok(SchemaCheck::Conforms));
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

        // Referring to the schema document itself is not allowed.
        assert_eq!(
            set.check(&product(&schema.hash(), good)),
            Err(Error::SchemaNotValidated)
        );
    }

    #[test]
    fn unsafe_or_unknown_schema_features_are_rejected() {
        let set = SchemaSet::new();
        let validate = |schema: Value| {
            let mut data = product_schema();
            data["schema"] = schema;
            set.validate(&schema_document("admin@a", &data))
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
            set.validate(&schema).map_err(|e| e.to_string())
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
                    r##"at "#/anyOf/0" needs more than 128 KB"##,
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
                set.validate(&schema).map_err(|e| e.to_string())
            };
            for (schema, expected) in [
                (
                    r#"{"properties":{"code":{"minLength":5,"maxLength":2}}}"#,
                    r##"at "#/properties/code", "minLength" is 5 but "maxLength" is 2, so no text"##,
                ),
                (r#"{"minItems":1,"maxItems":0}"#, "so no array can conform"),
                (
                    r#"{"minimum":0.5,"maximum":-1}"#,
                    "so no number can conform",
                ),
                (
                    r#"{"minimum":9007199254740993,"maximum":9007199254740992}"#,
                    "so no number can conform",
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
            ] {
                assert!(validate(schema).is_ok(), "{schema}");
            }
        }
    }

    #[test]
    fn new_versions_must_follow_the_previous_one() {
        let mut set = SchemaSet::new();
        let first = schema_document("schemas@a", &product_schema());
        let first_hash = validate_and_add(&mut set, &first).unwrap();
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
            assert!(matches!(set.validate(&bad), Err(Error::InvalidSchema(_))));
        }
        let second = next("schemas@a", "product", 2);
        let second_hash = validate_and_add(&mut set, &second).unwrap();
        for hash in [&first_hash, &second_hash] {
            let data = br#"{"sku":"A"}"#;
            let product = document("admin@b", "product", hash, DataFormat::Json, data);
            assert_eq!(set.check(&product), Ok(SchemaCheck::Conforms));
        }
    }

    #[test]
    fn newer_version_of_a_built_in_schema_is_reported_as_unsupported() {
        let mut set = SchemaSet::new();
        let mut data = json(r#"{"name":"receipt","version":2,"schema":{}}"#);
        let untrusted = Err(Error::UntrustedSchema("receipt".parse().unwrap()));
        assert_eq!(set.validate(&schema_document("admin@a", &data)), untrusted);

        data["previous"] = built_in("receipt").hash.into();
        assert!(set.validate(&schema_document("admin@a", &data)).is_err());
        let newer = schema_document("schemas@supply-link", &data);
        let hash = validate_and_add(&mut set, &newer).unwrap();
        assert_eq!(
            set.check(&document("a@b", "receipt", &hash, DataFormat::Json, b"{}")),
            Err(Error::UnsupportedSchemaVersion {
                record_type: "receipt".parse().unwrap(),
                version: 2
            })
        );
    }

    #[test]
    fn validated_schema_must_match_the_schema_document() {
        let mut set = SchemaSet::new();
        let schema = schema_document("admin@a", &product_schema());
        let record = ValidatedSchema {
            schema_document: schema.hash(),
            name: "product".parse().unwrap(),
            version: 1,
        };
        let sign = |record: &ValidatedSchema, signer: &str| {
            record
                .sign(&signer.parse().unwrap(), schema.timestamp(), &*KEY)
                .unwrap()
        };
        let by_stranger = sign(&record, "admin@a");
        assert_eq!(set.add(&by_stranger, &schema), Err(Error::NotAuthorized));
        for wrong in [
            ValidatedSchema {
                version: 2,
                ..record.clone()
            },
            ValidatedSchema {
                name: "order".parse().unwrap(),
                ..record.clone()
            },
            ValidatedSchema {
                schema_document: ContentHash::of(b""),
                ..record.clone()
            },
        ] {
            let result = set.add(&sign(&wrong, "schemas@supply-link"), &schema);
            assert!(matches!(result, Err(Error::InvalidSchema(_))));
        }
        let good = sign(&record, "schemas@supply-link");
        assert_eq!(set.add(&good, &schema), Ok(()));

        // The name and version are checked even if the schema is already available.
        let receipt = Document::from_bytes(built_in("receipt").document).unwrap();
        for (schema, name, version) in [
            (&schema, "product", 2),
            (&schema, "order", 1),
            (&receipt, "receipt", 2),
            (&receipt, "order", 1),
        ] {
            let wrong = ValidatedSchema {
                schema_document: schema.hash(),
                name: name.parse().unwrap(),
                version,
            };
            let wrong = sign(&wrong, "schemas@supply-link");
            let result = set.add(&wrong, schema);
            assert!(matches!(result, Err(Error::InvalidSchema(_))));
            assert!(!set.contains(&wrong.hash()));
        }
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
        // Unlike `json_schema`, `bson_schema` has a validated schema like any other type.
        let direct = document(
            "admin@a",
            BSON_SCHEMA,
            &built_in(BSON_SCHEMA).hash.parse().unwrap(),
            DataFormat::Json,
            schema.data(),
        );
        assert_eq!(set.validate(&direct), Err(Error::SchemaNotValidated));

        let hash = validate_and_add(&mut set, &schema).unwrap();
        let product = document(
            "admin@b",
            "product",
            &hash,
            DataFormat::Bson,
            b"\x05\0\0\0\0",
        );
        assert_eq!(set.check(&product), Ok(SchemaCheck::NotChecked));
    }
}
