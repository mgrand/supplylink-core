//! What the integration tests share.

// Each test file uses only some of these.
#![allow(dead_code)]

use std::sync::Arc;

use supply_link_core::records::{
    AccountRegistration, Invalidation, InvalidationReason, KeyChange, KeyRecord,
    OrganizationRegistration, Record, RecoveryKeyRecord, SuborganizationApproval,
};
use supply_link_core::{
    ContentHash, DataFormat, Document, Error, KnownRegistrations, MemoryKeyStore, Metadata, Notary,
    PrincipalId, PublicSuffixes, Registry, SchemaReference, SchemaValidator, SignatureAlgorithm,
    SigningKey, Timestamp,
};

pub fn new_key() -> SigningKey {
    SigningKey::generate(SignatureAlgorithm::MlDsa65).unwrap()
}

/// A key store that contains some keys.
pub fn store<const N: usize>(keys: [SigningKey; N]) -> Arc<MemoryKeyStore> {
    Arc::new(keys.into_iter().collect())
}

pub fn id(text: &str) -> PrincipalId {
    text.parse().unwrap()
}

/// A time on the day of the test.
pub fn at(hour: u32) -> Timestamp {
    format!("2026-12-25T{hour:02}:00:00Z").parse().unwrap()
}

pub fn record(key: &SigningKey) -> KeyRecord {
    KeyRecord::new(&key.public_key())
}

pub fn recovery_record(key: &SigningKey) -> RecoveryKeyRecord {
    RecoveryKeyRecord::new(&key.public_key())
}

pub fn key_hash(key: &SigningKey) -> ContentHash {
    key.public_key().fingerprint()
}

/// An organization and the keys that its owner holds.
pub struct Owner {
    pub name: &'static str,
    pub admin: SigningKey,
    pub recovery: SigningKey,
}

impl Owner {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            admin: new_key(),
            recovery: new_key(),
        }
    }

    pub fn admin_id(&self) -> PrincipalId {
        id(&format!("admin@{}", self.name))
    }

    pub fn registration(&self, parent_approval: Option<ContentHash>) -> Document {
        self.sign(
            &OrganizationRegistration {
                organization: self.name.parse().unwrap(),
                recovery_key: recovery_record(&self.recovery),
                admin_key: record(&self.admin),
                parent_approval,
            },
            &self.recovery,
        )
    }

    pub fn sign(&self, record: &impl Record, key: &SigningKey) -> Document {
        record.sign(&self.admin_id(), &at(0), key).unwrap()
    }

    pub fn account(&self, account: &str, key: &SigningKey, previous: ContentHash) -> Document {
        let record = AccountRegistration {
            id: id(&format!("{account}@{}", self.name)),
            key: record(key),
            previous,
        };
        self.sign(&record, &self.admin)
    }

    pub fn approval(&self, child: &Owner, previous: ContentHash) -> Document {
        let record = SuborganizationApproval {
            organization: child.name.parse().unwrap(),
            recovery_key: key_hash(&child.recovery),
            previous,
        };
        self.sign(&record, &self.admin)
    }
}

/// A network with a throwaway `notary` organization.
pub struct Network {
    pub notary_owner: Owner,
    pub supply_link: Owner,
    pub supply_link_registration: Document,
    pub notary: Notary,
    pub start: Registry,
    pub chain: Vec<(Document, Document)>,
}

impl Network {
    pub fn new() -> Self {
        let (notary_owner, supply_link) = (Owner::new("notary"), Owner::new("supply-link"));
        let registration = notary_owner.registration(None);
        let notary_key = new_key();
        let first = notary_owner.account("first", &notary_key, registration.hash());
        let supply_link_registration = supply_link.registration(None);
        let authority: KnownRegistrations = [&registration, &supply_link_registration]
            .map(Document::hash)
            .into_iter()
            .collect();
        let suffixes = PublicSuffixes::built_in();
        let start = Registry::new(Arc::new(authority), suffixes, &registration, &first).unwrap();
        Self {
            notary_owner,
            supply_link,
            supply_link_registration,
            notary: Notary::new(id("first@notary"), store([notary_key]), start.clone()),
            start,
            chain: Vec::new(),
        }
    }

    pub fn register(&mut self, document: &Document, hour: u32) -> Result<(), Error> {
        let receipt = self.notary.register(document, &at(hour))?;
        self.chain.push((document.clone(), receipt));
        Ok(())
    }

    pub fn record_time(&mut self, document: &Document, hour: u32) {
        let receipt = self.notary.record_time(document, &at(hour)).unwrap();
        self.chain.push((document.clone(), receipt));
    }

    pub fn registry(&self) -> &Registry {
        self.notary.registry()
    }

    pub fn last(&self, owner: &Owner) -> ContentHash {
        let name = owner.name.parse().unwrap();
        self.registry().last_record(&name).unwrap().clone()
    }

    pub fn join(&mut self, name: &'static str, hour: u32) -> Owner {
        let owner = Owner::new(name);
        self.register(&owner.registration(None), hour).unwrap();
        owner
    }

    /// Registers `supply-link` and `schemas@supply-link`.
    pub fn start_validation(&mut self) -> Validation {
        let registration = self.supply_link_registration.clone();
        self.register(&registration, 0).unwrap();
        let key = new_key();
        let account = self
            .supply_link
            .account("schemas", &key, registration.hash());
        self.register(&account, 0).unwrap();
        Validation {
            validator: SchemaValidator::new(store([key])),
        }
    }

    pub fn change_keys(
        &mut self,
        owner: &Owner,
        signed_with: &SigningKey,
        hour: u32,
        edit: impl FnOnce(&mut KeyChange),
    ) -> Result<(), Error> {
        let mut change = KeyChange {
            id: owner.admin_id(),
            add: vec![],
            invalidate: vec![],
            invalidate_all: None,
            previous: self.last(owner),
        };
        edit(&mut change);
        self.register(&owner.sign(&change, signed_with), hour)
    }
}

pub fn invalidation(
    key: &SigningKey,
    status: InvalidationReason,
    since: Option<u32>,
) -> Invalidation {
    Invalidation {
        key: key_hash(key),
        status,
        since: since.map(at),
    }
}

/// An ordinary document. Its schema does not matter to these tests.
pub fn note(signer: &str, key: &SigningKey) -> Document {
    let metadata = Metadata {
        signer: id(signer),
        timestamp: at(0),
        record_type: "note".parse().unwrap(),
        schema: SchemaReference::Hash(ContentHash::of(b"")),
        data_format: DataFormat::Json,
    };
    Document::sign(metadata, b"{}", key).unwrap()
}

/// The registered organization `supply-link` and its schema validator.
pub struct Validation {
    pub validator: SchemaValidator,
}

impl Validation {
    /// Validates the schema, gets a receipt for the result, and makes the schema available
    /// to a node that is up to date. Returns the value for the `schema` field of documents
    /// that use it.
    pub fn publish(
        &self,
        schema: &Document,
        network: &mut Network,
        node: &mut Registry,
    ) -> Result<SchemaReference, Error> {
        let validated = self.validator.validate(schema, node, &at(1))?;
        // Receipts cannot go back in time.
        let latest = network.chain.last().unwrap().1.timestamp().clone();
        let receipt = network.notary.record_time(&validated, &latest).unwrap();
        let _ = node.apply(&validated, &receipt)?;
        network.chain.push((validated.clone(), receipt));
        node.add_schema(&validated, schema)?;
        Ok(SchemaReference::Hash(validated.hash()))
    }
}

/// Signs a schema document with the given data.
pub fn schema_document(signer: &str, key: &SigningKey, data: &str) -> Document {
    let root = include_bytes!("../../schemas/signed/json_schema.document");
    document(
        signer,
        key,
        "json_schema",
        &SchemaReference::Hash(ContentHash::of(root)),
        data,
    )
}

/// Signs a JSON document.
pub fn document(
    signer: &str,
    key: &SigningKey,
    record_type: &str,
    schema: &SchemaReference,
    data: &str,
) -> Document {
    let metadata = Metadata {
        signer: id(signer),
        timestamp: at(0),
        record_type: record_type.parse().unwrap(),
        schema: schema.clone(),
        data_format: DataFormat::Json,
    };
    Document::sign(metadata, data.as_bytes(), key).unwrap()
}
