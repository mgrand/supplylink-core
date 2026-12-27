//! The schema validator role, which decides whether schemas are safe to use.

use std::fmt;
use std::sync::Arc;

use crate::records::{Record, ValidatedSchema};
use crate::schema::validator_id;
use crate::{Document, Error, KeyStore, Registry, Timestamp};

/// A schema validator.
///
/// Documents do not refer to schema documents directly. A schema validator checks a schema
/// document and, if it is valid, produces a `validated_schema` document that is signed by
/// `schemas@supply-link`. Other documents refer to that.
pub struct SchemaValidator {
    keys: Arc<dyn KeyStore>,
}

impl SchemaValidator {
    /// Creates a validator. The key store must have an active key of `schemas@supply-link`.
    pub fn new(keys: Arc<dyn KeyStore>) -> Self {
        Self { keys }
    }

    /// Checks a schema document and produces a `validated_schema` document for it. Other
    /// nodes accept the result only when it has a receipt from a notary.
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
        let id = validator_id();
        let signer = registry.find_signer(&*self.keys, &id)?;
        record.sign(&id, now, &*signer)
    }
}

impl fmt::Debug for SchemaValidator {
    /// Omits the key store.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SchemaValidator").finish_non_exhaustive()
    }
}
