//! The records that register organizations, identities and key pairs.
//!
//! These types give meaning to the record types that the library acts on. Their forms
//! are given by built-in schemas; see [`crate::schema`].

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::schema::{built_in_schema, check_built_in};
use crate::{
    ContentHash, DataFormat, Document, Error, Metadata, OrganizationName, PrincipalId, PublicKey,
    RecordType, SchemaReference, Signer, Timestamp,
};

/// A record that the library knows the meaning of.
pub trait Record: Serialize + DeserializeOwned {
    /// The name of the record type.
    const TYPE: &'static str;

    /// Creates a signed document that contains the record. It is an error if the record does
    /// not conform to its schema, and then nothing is signed.
    fn sign(
        &self,
        signer: &PrincipalId,
        timestamp: &Timestamp,
        key: &dyn Signer,
    ) -> Result<Document, Error> {
        let schema = built_in_schema(Self::TYPE).expect("every record has a built-in schema");
        let metadata = Metadata {
            signer: signer.clone(),
            timestamp: timestamp.clone(),
            record_type: Self::TYPE.parse()?,
            schema: SchemaReference::Hash(schema),
            data_format: DataFormat::Json,
        };
        let data = serde_json::to_vec(self).expect("a record can always be written as JSON");
        check_built_in(Self::TYPE, &data)?;
        Document::sign(metadata, &data, key)
    }

    /// Reads the record in a document. This does not check the document's schema or
    /// signature.
    fn read(document: &Document) -> Result<Self, Error> {
        if document.record_type().as_str() != Self::TYPE {
            return Err(Error::InvalidRecord("unexpected record type"));
        }
        serde_json::from_slice(document.data()).map_err(|e| Error::SchemaViolation(e.to_string()))
    }
}

macro_rules! records {
    ($($type:ident => $name:literal,)*) => {
        $(impl Record for $type {
            const TYPE: &'static str = $name;
        })*
    };
}

records! {
    OrganizationRegistration => "organization_registration",
    SuborganizationApproval => "suborganization_approval",
    SuborganizationWithdrawal => "suborganization_withdrawal",
    AccountRegistration => "account_registration",
    KeyChange => "key_change",
    RecoveryKeyChange => "recovery_key_change",
    Receipt => "receipt",
    ValidatedSchema => "validated_schema",
}

/// Registers an organization or suborganization. Signed with the recovery key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationRegistration {
    /// The name to register.
    pub organization: OrganizationName,
    /// The key that signed this record. It overrides all administrator keys.
    pub recovery_key: RecoveryKeyRecord,
    /// The first administrator key.
    pub admin_key: KeyRecord,
    /// The parent's approval, which is required for a suborganization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_approval: Option<ContentHash>,
}

/// Approves the registration of a suborganization, or restores a suborganization after its
/// approval was withdrawn. Signed by the parent's administrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuborganizationApproval {
    /// The name of the suborganization.
    pub organization: OrganizationName,
    /// The hash of the recovery key that the suborganization will use, or of its current one
    /// if it is already registered.
    pub recovery_key: ContentHash,
    /// The parent organization's previous record.
    pub previous: ContentHash,
}

/// Withdraws the approval of a suborganization. Signed by the parent's administrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuborganizationWithdrawal {
    /// The approval to withdraw.
    pub approval: ContentHash,
    /// The parent organization's previous record.
    pub previous: ContentHash,
}

/// Adds an identity to an organization. Signed by its administrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountRegistration {
    /// The new identity.
    pub id: PrincipalId,
    /// The identity's key.
    pub key: KeyRecord,
    /// The organization's previous record.
    pub previous: ContentHash,
}

/// Adds and invalidates keys of one identity. Signed by the organization's administrator or
/// with its recovery key.
///
/// A change that has no effect is rejected. So is one in which an administrator retires the
/// last active administrator key without adding another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyChange {
    /// The identity whose keys change.
    pub id: PrincipalId,
    /// Keys to add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<KeyRecord>,
    /// Keys to invalidate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invalidate: Vec<Invalidation>,
    /// Invalidates all of the identity's keys. `Retired` applies to its active keys.
    /// `Compromised` applies to every earlier key, except those that `invalidate` lists as
    /// compromised. Only allowed when the record is signed with the recovery key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalidate_all: Option<InvalidationReason>,
    /// The organization's previous record, or any earlier one if this record is signed with
    /// the recovery key.
    pub previous: ContentHash,
}

/// Invalidates one key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invalidation {
    /// The hash of the key.
    pub key: ContentHash,
    /// Why the key is invalidated.
    pub status: InvalidationReason,
    /// When a compromise may have begun. If this is not known, documents signed with the
    /// key are never considered to predate the compromise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Timestamp>,
}

/// Why a key is no longer active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum InvalidationReason {
    /// The key is no longer used, for example because a phone was replaced.
    Retired,
    /// The key was stolen or copied.
    Compromised,
}

/// Replaces the recovery key. Signed with the current recovery key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryKeyChange {
    /// The new recovery key.
    pub recovery_key: RecoveryKeyRecord,
    /// The organization's previous record.
    pub previous: ContentHash,
}

/// A notary's statement that it received a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// The hash of the document.
    pub document: ContentHash,
    /// When the notary received the document.
    pub received: Timestamp,
    /// What the receipt is for.
    pub confirms: Confirmation,
    /// The previous receipt in the history chain. Only the first receipt has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_receipt: Option<ContentHash>,
}

/// What a receipt is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Confirmation {
    /// The document is a registration record that should take effect.
    Registration,
    /// Only the time that the document was received.
    Time,
}

/// A schema validator's statement that a schema is valid and safe to use. Signed by
/// `schemas@supply-link`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidatedSchema {
    /// The hash of the schema document.
    pub schema_document: ContentHash,
    /// The name of the schema, which is the record type that it describes.
    pub name: RecordType,
    /// The version of the schema.
    pub version: u64,
}

/// A public key as it is written in records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyRecord {
    algorithm: String,
    public_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

impl KeyRecord {
    /// Describes a public key.
    pub fn new(key: &PublicKey) -> Self {
        Self {
            algorithm: key.algorithm().to_string(),
            public_key: encode(key),
            label: None,
        }
    }

    /// Adds a label that helps people to recognize the key. Labels are public and cannot
    /// be deleted, so whoever provides one must be aware that the world can see it. A
    /// label has from 1 to 64 characters.
    pub fn with_public_label(mut self, label: &str) -> Self {
        self.label = Some(label.to_owned());
        self
    }

    /// The label, if there is one.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// The public key.
    pub fn public_key(&self) -> Result<PublicKey, Error> {
        decode(&self.algorithm, &self.public_key)
    }
}

/// A public recovery key in a record. Unlike other keys, it cannot have a label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryKeyRecord {
    algorithm: String,
    public_key: String,
}

impl RecoveryKeyRecord {
    /// Describes a public key.
    pub fn new(key: &PublicKey) -> Self {
        Self {
            algorithm: key.algorithm().to_string(),
            public_key: encode(key),
        }
    }

    /// The public key.
    pub fn public_key(&self) -> Result<PublicKey, Error> {
        decode(&self.algorithm, &self.public_key)
    }
}

fn encode(key: &PublicKey) -> String {
    URL_SAFE_NO_PAD.encode(key.as_bytes())
}

fn decode(algorithm: &str, public_key: &str) -> Result<PublicKey, Error> {
    let bytes = URL_SAFE_NO_PAD
        .decode(public_key)
        .map_err(|_| Error::InvalidRecord("malformed public key"))?;
    PublicKey::from_bytes(algorithm.parse()?, &bytes)
}

/// Reads and writes types as JSON strings that have the same form as their text.
macro_rules! as_text {
    ($($type:ty),*) => {
        $(impl Serialize for $type {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                String::deserialize(deserializer)?
                    .parse()
                    .map_err(serde::de::Error::custom)
            }
        })*
    };
}

as_text!(
    ContentHash,
    OrganizationName,
    PrincipalId,
    RecordType,
    Timestamp
);
