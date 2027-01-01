//! The error type used throughout the library.

use std::fmt;

use crate::records::InvalidationReason;
use crate::{OrganizationId, PrincipalId, RecordType, SchemaReference};

/// Reasons that an operation in this library can fail.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An algorithm name is not one of the officially supported algorithms.
    UnsupportedAlgorithm(String),
    /// The algorithm may be used to verify signatures but not to create them.
    AlgorithmNotActive(&'static str),
    /// A signature names a different algorithm from the key used to check it.
    AlgorithmMismatch {
        /// The algorithm that the public key is tied to.
        key: &'static str,
        /// The algorithm named by the signature.
        signature: &'static str,
    },
    /// Text is not a hash in the form `algorithm:digest`.
    MalformedHash,
    /// Bytes are not a well-formed supply-link document, for the reason given.
    MalformedDocument(&'static str),
    /// A document contains a BSON value of a type that is not supported.
    UnsupportedBsonType {
        /// The name of the field, or the position of the array item, that has the value.
        /// Only the start of a long name is included.
        field: String,
        /// The name of the type.
        bson_type: &'static str,
    },
    /// The document format version is not supported.
    UnsupportedDocumentVersion(String),
    /// Text is not an ISO 8601 timestamp in the required form.
    MalformedTimestamp,
    /// Text is not a principal ID.
    MalformedPrincipalId,
    /// The key is not the one that the document says it was signed with.
    WrongKey,
    /// Text is not a record type name.
    MalformedRecordType,
    /// Text is not the ID of an organization.
    MalformedOrganizationId,
    /// A document claims to be the schema for schemas but is not the one built in.
    UntrustedRootSchema,
    /// The document that contains a schema is not available.
    UnknownSchema(SchemaReference),
    /// A schema has the name of a built-in one but is not trusted for that purpose.
    UntrustedSchema(RecordType),
    /// A record uses a newer version of a schema than this software supports.
    UnsupportedSchemaVersion {
        /// The record type that the schema describes.
        record_type: RecordType,
        /// The version of the schema.
        version: u64,
    },
    /// A schema cannot be used, for the reason given.
    InvalidSchema(String),
    /// Data does not conform to its schema, for the reason given.
    SchemaViolation(String),
    /// A record cannot take effect, for the reason given.
    InvalidRecord(&'static str),
    /// A record does not follow the latest one, because another one came first.
    HistoryConflict,
    /// The ID of the organization or account is already registered.
    NameTaken,
    /// The ID of the organization is reserved or is a public DNS suffix.
    NameNotAllowed,
    /// The signer is not allowed to do this.
    NotAuthorized,
    /// The ID can never belong to a notary.
    NotANotaryId(PrincipalId),
    /// This version of the library does not support this suborganization.
    UnsupportedSuborganization(OrganizationId),
    /// The parent organization has not approved the registration.
    NotApproved,
    /// The parent organization has withdrawn its approval.
    ApprovalWithdrawn,
    /// The signer or its key is not registered.
    UnknownSigner,
    /// The key was invalidated, and the document is not shown to have existed before then.
    KeyInvalidated(InvalidationReason),
    /// A key, signature or digest has the wrong length for its algorithm.
    InvalidLength {
        /// The number of bytes that the algorithm requires.
        expected: usize,
        /// The number of bytes that were supplied.
        actual: usize,
    },
    /// The signature was not made for this content by the holder of this key.
    InvalidSignature,
    /// The key store has no active key for the principal.
    NoSigningKey(PrincipalId),
    /// A key store or signer failed, for the reason given.
    KeyStoreFailure(String),
    /// The bytes are not a private key for the algorithm.
    MalformedPrivateKey,
    /// The cryptography library could not create or save a key, or create a signature.
    CryptographyFailure,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedAlgorithm(name) => write!(f, "unsupported algorithm {name:?}"),
            Self::AlgorithmNotActive(name) => {
                write!(f, "algorithm {name} may only be used to verify signatures")
            }
            Self::AlgorithmMismatch { key, signature } => write!(
                f,
                "the key is for algorithm {key} but the signature names {signature}"
            ),
            Self::MalformedHash => write!(f, "malformed hash"),
            Self::MalformedDocument(reason) => write!(f, "malformed document: {reason}"),
            Self::UnsupportedBsonType { field, bson_type } => write!(
                f,
                "the field {field:?} has the BSON type {bson_type}, which is not supported"
            ),
            Self::UnsupportedDocumentVersion(version) => {
                write!(f, "unsupported document format version {version:?}")
            }
            Self::MalformedTimestamp => write!(
                f,
                "malformed timestamp. It must look like 2026-12-25T09:30:00.123-05:00, with a time \
                 zone and at most 9 digits after the decimal point"
            ),
            Self::MalformedPrincipalId => write!(f, "malformed principal ID"),
            Self::WrongKey => write!(f, "the document names a different key"),
            Self::MalformedRecordType => write!(f, "malformed record type name"),
            Self::MalformedOrganizationId => write!(f, "malformed organization ID"),
            Self::UntrustedRootSchema => write!(f, "the document is not the schema for schemas"),
            Self::UnknownSchema(hash) => write!(f, "the schema {hash} is not available"),
            Self::UntrustedSchema(record_type) => {
                write!(f, "the schema is not trusted for record type {record_type}")
            }
            Self::UnsupportedSchemaVersion {
                record_type,
                version,
            } => write!(
                f,
                "version {version} of the {record_type} schema is not supported"
            ),
            Self::InvalidSchema(reason) => write!(f, "invalid schema: {reason}"),
            Self::SchemaViolation(reason) => write!(f, "data does not fit its schema: {reason}"),
            Self::InvalidRecord(reason) => write!(f, "invalid record: {reason}"),
            Self::HistoryConflict => write!(f, "another record came first"),
            Self::NameTaken => write!(f, "the ID is already registered"),
            Self::NameNotAllowed => write!(f, "the ID cannot be registered"),
            Self::NotAuthorized => write!(f, "the signer is not allowed to do this"),
            Self::NotANotaryId(id) => write!(
                f,
                "{id} cannot be a notary. A notary's ID ends in \"@notary\" or \".notary\", and is \
                 not reserved"
            ),
            Self::UnsupportedSuborganization(id) => write!(
                f,
                "{id} is a suborganization, which is not supported yet. The only exceptions are \
                 suborganizations of \"notary\", and IDs directly under a domain whose owner gives \
                 out names, such as \"janesbakery.uk.com\""
            ),
            Self::NotApproved => write!(f, "the parent organization has not approved this"),
            Self::ApprovalWithdrawn => write!(f, "the parent organization withdrew its approval"),
            Self::UnknownSigner => write!(f, "the signer or its key is not registered"),
            Self::KeyInvalidated(InvalidationReason::Retired) => write!(f, "the key was retired"),
            Self::KeyInvalidated(InvalidationReason::Compromised) => {
                write!(f, "the key was compromised")
            }
            Self::InvalidLength { expected, actual } => {
                write!(f, "expected {expected} bytes but found {actual}")
            }
            Self::InvalidSignature => write!(f, "invalid signature"),
            Self::NoSigningKey(id) => write!(f, "the key store has no active key for {id}"),
            Self::KeyStoreFailure(reason) => write!(f, "the key store failed: {reason}"),
            Self::MalformedPrivateKey => write!(f, "malformed private key"),
            Self::CryptographyFailure => write!(f, "the cryptography library reported a failure"),
        }
    }
}

impl std::error::Error for Error {}

/// Returns an error unless `actual` is the length that an algorithm requires.
pub(crate) fn check_length(expected: usize, actual: usize) -> Result<(), Error> {
    if expected == actual {
        Ok(())
    } else {
        Err(Error::InvalidLength { expected, actual })
    }
}
