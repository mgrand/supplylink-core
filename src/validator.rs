//! The schema validator role, which decides whether schemas are safe to use.

use crate::records::{Record, ValidatedSchema};
use crate::schema::validator_id;
use crate::{Document, Error, Registry, SigningKey, Timestamp};

/// A schema validator.
///
/// Documents do not refer to schema documents directly. A schema validator checks a schema
/// document and, if it is valid, produces a `validated_schema` document that is signed by
/// `schemas@supply-link`. Other documents refer to that.
pub struct SchemaValidator {
    key: SigningKey,
}

impl SchemaValidator {
    /// Creates a validator with the key of `schemas@supply-link`.
    pub fn new(key: SigningKey) -> Self {
        Self { key }
    }

    /// Checks a schema document and produces a `validated_schema` document for it.
    ///
    /// The schema must be signed by a registered principal, conform to the schema for
    /// schemas, and be safe to use. If it is a new version of a schema, the previous
    /// version must be known to the registry and have the same name and signer.
    pub fn validate(
        &self,
        schema: &Document,
        registry: &Registry,
        now: &Timestamp,
    ) -> Result<Document, Error> {
        registry.check_signer(schema)?;
        let (name, version) = registry.schemas().validate(schema)?;
        let record = ValidatedSchema {
            schema_document: schema.hash(),
            name,
            version,
        };
        record.sign(&validator_id(), now, &self.key)
    }
}
