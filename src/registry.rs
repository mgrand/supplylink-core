//! What is known about organizations, identities and their keys.
//!
//! A [`Registry`] is built by applying records in the order of the history chain, which
//! is formed by the receipts of notaries. Everyone who applies the same chain reaches the
//! same result. When records conflict, the first valid one in the chain takes effect.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use crate::records::{
    AccountRegistration, Confirmation, InvalidationReason, KeyChange, KeyRecord,
    OrganizationRegistration, Receipt, Record, RecoveryKeyChange, SuborganizationApproval,
    SuborganizationWithdrawal,
};
use crate::schema::validator_id;
use crate::{
    ContentHash, Document, Error, KeyStore, OrganizationName, PrincipalId, PublicKey,
    PublicSuffixes, RegistrationAuthority, SchemaCheck, SchemaReference, SchemaSet, Signer,
    Timestamp,
};

const NOTARY: &str = "notary";
const RESERVED_NAMES: &[&str] = &[NOTARY, "supply-link"];

/// Nanoseconds since the start of 1970 in UTC.
type Time = i128;

/// A place in the history chain. Places are ordered by time, and then by sequence number,
/// because several receipts may have the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    time: Time,
    /// The number of the receipt, counting from 1.
    sequence: u64,
}

impl Position {
    /// Before everything in the chain.
    const START: Self = Self::before_all_at(Time::MIN);

    /// Before all the receipts that have this time.
    const fn before_all_at(time: Time) -> Self {
        Self { time, sequence: 0 }
    }
}

/// The status of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyStatus {
    /// The key may be used.
    Active,
    /// The key may no longer be used.
    Invalidated(InvalidationReason),
}

/// A key of an identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredKey {
    key: PublicKey,
    label: Option<String>,
    status: KeyStatus,
    /// Documents that were received before this are valid. A key without a limit is active.
    valid_before: Option<Position>,
}

impl RegisteredKey {
    fn new(record: &KeyRecord) -> Result<Self, Error> {
        Ok(Self {
            key: record.public_key()?,
            label: record.label().map(str::to_owned),
            status: KeyStatus::Active,
            valid_before: None,
        })
    }

    /// The public key.
    pub fn key(&self) -> &PublicKey {
        &self.key
    }

    /// The label, which is public.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// The status.
    pub fn status(&self) -> KeyStatus {
        self.status
    }

    fn invalidate(&mut self, reason: InvalidationReason, before: Position) {
        self.status = KeyStatus::Invalidated(reason);
        self.valid_before = Some(self.valid_before.map_or(before, |b| b.min(before)));
    }
}

#[derive(Debug, Clone)]
struct Organization {
    parent: Option<OrganizationName>,
    /// The parent's approval, if this is a suborganization.
    approval: Option<ContentHash>,
    recovery_key: PublicKey,
    /// Earlier recovery keys, which may not be used again.
    old_recovery_keys: Vec<PublicKey>,
    accounts: HashMap<PrincipalId, Vec<RegisteredKey>>,
    last_record: ContentHash,
    /// All of the organization's records, including the last.
    records: HashSet<ContentHash>,
    /// When the parent withdrew its approval.
    withdrawn: Option<Position>,
}

impl Organization {
    /// Checks that the organization has never used a key for any purpose.
    fn check_new_key(&self, key: &PublicKey) -> Result<(), Error> {
        let used = *key == self.recovery_key
            || self.old_recovery_keys.contains(key)
            || self.accounts.values().flatten().any(|k| k.key == *key);
        if used {
            Err(Error::InvalidRecord("the key has been used before"))
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone)]
struct Approval {
    parent: OrganizationName,
    organization: OrganizationName,
    recovery_key: ContentHash,
    withdrawn: bool,
}

/// A `validated_schema` document whose signature has been verified.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SchemaApproval {
    document: ContentHash,
    /// The hash of the key that signed it.
    key: ContentHash,
}

/// A record that took effect.
#[derive(Debug, Clone)]
struct AppliedRecord {
    signer: PrincipalId,
    /// The hash of the key that signed it.
    key: ContentHash,
}

/// The effect of a valid record.
enum Change {
    Register(OrganizationName, Box<Organization>),
    Approve(Approval),
    Withdraw(ContentHash),
    SetKeys(PrincipalId, Vec<RegisteredKey>),
    SetRecoveryKey(OrganizationName, PublicKey),
}

/// Which of an organization's keys signed a record.
#[derive(PartialEq, Eq)]
enum SignedWith {
    AdminKey,
    RecoveryKey,
}

/// What happened to a document that landed in the history chain.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
#[non_exhaustive]
pub enum Outcome {
    /// The record took effect.
    Applied,
    /// The record is invalid or conflicts with an earlier one, so it has no effect.
    NoEffect(Error),
    /// Only the time that the document was received was recorded.
    TimeRecorded,
}

/// What is known about organizations, identities and their keys.
#[derive(Clone)]
pub struct Registry {
    authority: Arc<dyn RegistrationAuthority>,
    suffixes: PublicSuffixes,
    schemas: SchemaSet,
    /// The approvals of schemas, by the hashes of the schema documents.
    schema_approvals: HashMap<ContentHash, Vec<SchemaApproval>>,
    organizations: HashMap<OrganizationName, Organization>,
    approvals: HashMap<ContentHash, Approval>,
    /// The records that took effect.
    applied: HashMap<ContentHash, AppliedRecord>,
    /// When each document was first received by a notary.
    received: HashMap<ContentHash, Position>,
    last_receipt: Option<(ContentHash, Position)>,
}

impl Registry {
    /// Creates a registry that contains the `notary` organization and the first notary.
    ///
    /// These two registrations have no receipts, because no notary existed before them.
    /// The authority must trust the first. The second must directly follow it, and be
    /// signed by `admin@notary`.
    pub fn new(
        authority: Arc<dyn RegistrationAuthority>,
        suffixes: PublicSuffixes,
        notary_registration: &Document,
        first_notary: &Document,
    ) -> Result<Self, Error> {
        let mut registry = Self {
            authority,
            suffixes,
            schemas: SchemaSet::new(),
            schema_approvals: HashMap::new(),
            organizations: HashMap::new(),
            approvals: HashMap::new(),
            applied: HashMap::new(),
            received: HashMap::new(),
            last_receipt: None,
        };
        for document in [notary_registration, first_notary] {
            let now = Position::before_all_at(document.timestamp().unix_nanoseconds());
            let change = registry.evaluate(document, now)?;
            let expected = match &change {
                Change::Register(name, _) => name.as_str() == NOTARY,
                Change::SetKeys(id, _) => {
                    id.is_notary() && document.record_type().as_str() == AccountRegistration::TYPE
                }
                _ => false,
            };
            if !expected {
                return Err(Error::InvalidRecord("not the registration of a notary"));
            }
            registry.commit(document, change, now);
        }
        Ok(registry)
    }

    /// Applies the next receipt in the history chain and the document that it is for.
    ///
    /// It is an error, and nothing changes, if the receipt is not a valid next receipt.
    /// Otherwise the receipt becomes part of the chain, even if the record that it is for
    /// has no effect.
    pub fn apply(&mut self, document: &Document, receipt: &Document) -> Result<Outcome, Error> {
        let details = self.check_receipt(document, receipt)?;
        let now = self.next_position(&details.received);
        self.received.entry(document.hash()).or_insert(now);
        self.last_receipt = Some((receipt.hash(), now));
        if details.confirms == Confirmation::Time {
            return Ok(Outcome::TimeRecorded);
        }
        Ok(match self.evaluate(document, now) {
            Ok(change) => {
                self.commit(document, change, now);
                Outcome::Applied
            }
            Err(error) => Outcome::NoEffect(error),
        })
    }

    /// Checks whether a record would take effect if it were next in the history chain.
    pub fn check_record(&self, record: &Document, received: &Timestamp) -> Result<(), Error> {
        self.evaluate(record, self.next_position(received))
            .map(drop)
    }

    /// The place that the next receipt will have in the history chain.
    fn next_position(&self, received: &Timestamp) -> Position {
        let last = self.last_receipt.as_ref().map_or(0, |(_, p)| p.sequence);
        Position {
            time: received.unix_nanoseconds(),
            sequence: last + 1,
        }
    }

    /// The current recovery key of an organization. A parent must name it to restore a
    /// suborganization after withdrawing its approval.
    pub fn recovery_key(&self, organization: &OrganizationName) -> Option<&PublicKey> {
        Some(&self.organizations.get(organization)?.recovery_key)
    }

    /// Checks that a document was signed by the principal that it names.
    ///
    /// If the key has since been invalidated, there must be a receipt in the history
    /// chain that shows that the document existed while the key could be relied on.
    ///
    /// For a registration record, an error does not mean that it has no effect. A record
    /// that took effect stays in effect even if its key is later found to have been
    /// compromised. See [`records_to_review`](Self::records_to_review).
    pub fn check_signer(&self, document: &Document) -> Result<(), Error> {
        let hash = document.hash();
        if let Some(record) = self.applied.get(&hash) {
            return if self.is_suspect(&hash, record) {
                Err(Error::KeyInvalidated(InvalidationReason::Compromised))
            } else {
                Ok(())
            };
        }
        let key = self.find_key(document.signer(), document.key())?;
        document.verify(&key.key)?;
        self.check_key_was_usable(document.signer(), key, &hash)
    }

    /// The records of an organization that are in effect although they were signed with a key
    /// that had been compromised by then, oldest first. A thief may have made them, for
    /// example to register an account, so the organization should review each one.
    pub fn records_to_review(&self, organization: &OrganizationName) -> Vec<ContentHash> {
        let mut records: Vec<_> = self
            .applied
            .iter()
            .filter(|(_, record)| record.signer.organization() == organization)
            .filter(|(hash, record)| self.is_suspect(hash, record))
            .map(|(hash, _)| hash)
            .collect();
        records.sort_unstable_by_key(|hash| self.received.get(hash));
        records.into_iter().cloned().collect()
    }

    /// Whether a record was signed with a key that had been compromised by then. Recovery
    /// keys cannot be declared compromised, so this is false for records that they signed.
    fn is_suspect(&self, hash: &ContentHash, record: &AppliedRecord) -> bool {
        // The first two registrations have no receipts, and come before everything else.
        let received = self.received.get(hash).unwrap_or(&Position::START);
        self.find_key(&record.signer, &record.key).is_ok_and(|key| {
            key.status == KeyStatus::Invalidated(InvalidationReason::Compromised)
                && key.valid_before.is_none_or(|limit| *received >= limit)
        })
    }

    /// Checks that a document that names a key existed while the key could be relied on.
    /// This does not check the document's signature.
    fn check_key_was_usable(
        &self,
        signer: &PrincipalId,
        key: &RegisteredKey,
        document: &ContentHash,
    ) -> Result<(), Error> {
        let received = self.received.get(document);
        let existed_before = |limit: Position| received.is_some_and(|r| *r < limit);
        if let Some(limit) = self.withdrawn(signer.organization())
            && !existed_before(limit)
        {
            return Err(Error::ApprovalWithdrawn);
        }
        match (key.status, key.valid_before) {
            (KeyStatus::Invalidated(reason), limit) if !limit.is_some_and(existed_before) => {
                Err(Error::KeyInvalidated(reason))
            }
            _ => Ok(()),
        }
    }

    /// Checks a document's signer, that its schema is still approved, and its data against
    /// its schema.
    pub fn check_document(&self, document: &Document) -> Result<SchemaCheck, Error> {
        self.check_signer(document)?;
        if let SchemaReference::Hash(reference) = document.schema()
            && let Some(schema) = self.schemas.needs_approval(reference)
        {
            self.check_approval(schema, reference)?;
        }
        self.schemas.check(document)
    }

    /// Makes a schema available for checking other documents.
    ///
    /// The first document is the `validated_schema` document, which vouches for the second,
    /// the schema document. A receipt for the first must be in the history chain, so that
    /// every node can tell whether it was signed while its key could be relied on.
    ///
    /// If the first document is no longer valid, because its key was compromised, this
    /// succeeds only if another valid `validated_schema` document for the same schema was
    /// added earlier.
    pub fn add_schema(&mut self, validated: &Document, schema: &Document) -> Result<(), Error> {
        let key = self.find_key(validated.signer(), validated.key())?;
        validated.verify(&key.key)?;
        let approval = SchemaApproval {
            document: validated.hash(),
            key: validated.key().clone(),
        };
        if !self.received.contains_key(&approval.document) {
            return Err(Error::NoReceipt);
        }
        let schema_hash = schema.hash();
        self.check_key_was_usable(validated.signer(), key, &approval.document)
            .or_else(|error| {
                self.check_approval(&schema_hash, &approval.document)
                    .map_err(|_| error)
            })?;
        self.schemas.add(validated, schema)?;
        let approvals = self.schema_approvals.entry(schema_hash).or_default();
        if !approvals.contains(&approval) {
            approvals.push(approval);
        }
        Ok(())
    }

    /// Checks that a schema has at least one valid approval. If it has none, the error is
    /// the one for the approval that a document refers to.
    fn check_approval(&self, schema: &ContentHash, reference: &ContentHash) -> Result<(), Error> {
        let mut result = Err(Error::SchemaNotValidated);
        for approval in self.schema_approvals.get(schema).into_iter().flatten() {
            let signer = validator_id();
            let key = self.find_key(&signer, &approval.key)?;
            let check = self.check_key_was_usable(&signer, key, &approval.document);
            if check.is_ok() {
                return check;
            }
            if approval.document == *reference {
                result = check;
            }
        }
        result
    }

    /// The schemas that are available for checking documents.
    pub fn schemas(&self) -> &SchemaSet {
        &self.schemas
    }

    /// All the keys that an identity has had.
    pub fn keys(&self, id: &PrincipalId) -> Option<&[RegisteredKey]> {
        let organization = self.organizations.get(id.organization())?;
        organization.accounts.get(id).map(Vec::as_slice)
    }

    /// Finds a key in a key store that can sign on behalf of a principal now.
    ///
    /// The key must be registered to the principal and active. If the key store has several
    /// such keys, this returns the one that was registered first. Recovery keys are never
    /// returned.
    pub fn find_signer(
        &self,
        keys: &dyn KeyStore,
        id: &PrincipalId,
    ) -> Result<Arc<dyn Signer>, Error> {
        if self.withdrawn(id.organization()).is_some() {
            return Err(Error::ApprovalWithdrawn);
        }
        let registered = self.keys(id).ok_or(Error::UnknownSigner)?;
        for key in registered.iter().filter(|k| k.status == KeyStatus::Active) {
            if let Some(signer) = keys.find(&key.key.fingerprint())? {
                if signer.public_key() != key.key {
                    return Err(Error::KeyStoreFailure("it returned another key".to_owned()));
                }
                return Ok(signer);
            }
        }
        Err(Error::NoSigningKey(id.clone()))
    }

    /// The record that an organization's next record must refer to.
    pub fn last_record(&self, organization: &OrganizationName) -> Option<&ContentHash> {
        self.organizations.get(organization).map(|o| &o.last_record)
    }

    /// The receipt that the next receipt must refer to.
    pub fn last_receipt(&self) -> Option<&ContentHash> {
        self.last_receipt.as_ref().map(|(hash, _)| hash)
    }

    fn organization(&self, name: &OrganizationName) -> Result<&Organization, Error> {
        self.organizations.get(name).ok_or(Error::UnknownSigner)
    }

    fn find_key(&self, id: &PrincipalId, key: &ContentHash) -> Result<&RegisteredKey, Error> {
        self.keys(id)
            .into_iter()
            .flatten()
            .find(|k| k.key.has_fingerprint(key))
            .ok_or(Error::UnknownSigner)
    }

    /// When approval was withdrawn from an organization or any of its ancestors.
    fn withdrawn(&self, name: &OrganizationName) -> Option<Position> {
        let organization = self.organizations.get(name)?;
        let ancestor = organization.parent.as_ref().and_then(|p| self.withdrawn(p));
        organization.withdrawn.into_iter().chain(ancestor).min()
    }

    /// Checks that a signature was made just now with a key that is active.
    fn check_active_signer(&self, document: &Document) -> Result<(), Error> {
        let key = self.find_key(document.signer(), document.key())?;
        document.verify(&key.key)?;
        if self.withdrawn(document.signer().organization()).is_some() {
            return Err(Error::ApprovalWithdrawn);
        }
        match key.status {
            KeyStatus::Active => Ok(()),
            KeyStatus::Invalidated(reason) => Err(Error::KeyInvalidated(reason)),
        }
    }

    fn check_receipt(&self, document: &Document, receipt: &Document) -> Result<Receipt, Error> {
        let _ = self.schemas.check(receipt)?;
        let details = Receipt::read(receipt)?;
        if !receipt.signer().is_notary() {
            return Err(Error::NotAuthorized);
        }
        self.check_active_signer(receipt)?;
        if details.document != document.hash() {
            return Err(Error::InvalidRecord("the receipt is for another document"));
        }
        if details.previous_receipt.as_ref() != self.last_receipt() {
            return Err(Error::HistoryConflict);
        }
        self.check_time(&details.received)?;
        Ok(details)
    }

    /// Checks that time does not go backward in the history chain.
    pub(crate) fn check_time(&self, received: &Timestamp) -> Result<(), Error> {
        match self.last_receipt {
            Some((_, last)) if received.unix_nanoseconds() < last.time => {
                Err(Error::InvalidRecord("earlier than the previous receipt"))
            }
            _ => Ok(()),
        }
    }

    /// Works out the effect that a record would have if it were next in the history chain.
    fn evaluate(&self, document: &Document, now: Position) -> Result<Change, Error> {
        let _ = self.schemas.check(document)?;
        // Anyone can send a record again. An old recovery record must not take effect twice.
        if self.applied.contains_key(&document.hash()) {
            return Err(Error::InvalidRecord("the record has already taken effect"));
        }
        match document.record_type().as_str() {
            OrganizationRegistration::TYPE => self.register_organization(document),
            SuborganizationApproval::TYPE => {
                let record = SuborganizationApproval::read(document)?;
                let parent = document.signer().organization();
                self.check_routine_record(document, parent, &record.previous)?;
                if self.suffixes.parent(&record.organization)?.as_ref() != Some(parent) {
                    return Err(Error::NotAuthorized);
                }
                // If the suborganization exists, this restores it after a withdrawal.
                if let Some(existing) = self.organizations.get(&record.organization) {
                    if existing.withdrawn.is_none() {
                        return Err(Error::InvalidRecord(
                            "the suborganization is already approved",
                        ));
                    }
                    if !existing.recovery_key.has_fingerprint(&record.recovery_key) {
                        return Err(Error::InvalidRecord(
                            "the approval must name the suborganization's current recovery key",
                        ));
                    }
                }
                Ok(Change::Approve(Approval {
                    parent: parent.clone(),
                    organization: record.organization,
                    recovery_key: record.recovery_key,
                    withdrawn: false,
                }))
            }
            SuborganizationWithdrawal::TYPE => {
                let record = SuborganizationWithdrawal::read(document)?;
                let parent = document.signer().organization();
                self.check_admin_record(document, parent, &record.previous)?;
                match self.approvals.get(&record.approval) {
                    Some(a) if a.parent == *parent && !a.withdrawn => {
                        Ok(Change::Withdraw(record.approval))
                    }
                    _ => Err(Error::InvalidRecord("there is no such approval")),
                }
            }
            AccountRegistration::TYPE => {
                let record = AccountRegistration::read(document)?;
                let name = record.id.organization();
                self.check_routine_record(document, name, &record.previous)?;
                let organization = self.organization(name)?;
                if organization.accounts.contains_key(&record.id) {
                    return Err(Error::NameTaken);
                }
                let key = RegisteredKey::new(&record.key)?;
                organization.check_new_key(&key.key)?;
                Ok(Change::SetKeys(record.id, vec![key]))
            }
            KeyChange::TYPE => self.change_keys(document, now),
            RecoveryKeyChange::TYPE => {
                let record = RecoveryKeyChange::read(document)?;
                let name = document.signer().organization();
                let signed_with = self.check_admin_record(document, name, &record.previous)?;
                if signed_with != SignedWith::RecoveryKey {
                    return Err(Error::NotAuthorized);
                }
                let key = record.recovery_key.public_key()?;
                self.organization(name)?.check_new_key(&key)?;
                Ok(Change::SetRecoveryKey(name.clone(), key))
            }
            _ => Err(Error::InvalidRecord("not a registration record")),
        }
    }

    /// Checks that a record was signed by an organization's administrator, or with its
    /// recovery key, and that it follows the organization's last record.
    ///
    /// A record that is signed with the recovery key may follow any of the organization's
    /// records. Otherwise, a thief who has an administrator key could keep making changes
    /// so that the recovery record always comes too late.
    fn check_admin_record(
        &self,
        document: &Document,
        name: &OrganizationName,
        previous: &ContentHash,
    ) -> Result<SignedWith, Error> {
        if *document.signer() != name.admin() {
            return Err(Error::NotAuthorized);
        }
        let organization = self.organization(name)?;
        let signed_with = if organization.recovery_key.has_fingerprint(document.key()) {
            document.verify(&organization.recovery_key)?;
            if self.withdrawn(name).is_some() {
                return Err(Error::ApprovalWithdrawn);
            }
            SignedWith::RecoveryKey
        } else {
            self.check_active_signer(document)?;
            SignedWith::AdminKey
        };
        let follows = match signed_with {
            SignedWith::AdminKey => *previous == organization.last_record,
            SignedWith::RecoveryKey => organization.records.contains(previous),
        };
        if follows {
            Ok(signed_with)
        } else {
            Err(Error::HistoryConflict)
        }
    }

    /// Like `check_admin_record`, but does not accept the recovery key, which is only for
    /// taking back control of an organization.
    fn check_routine_record(
        &self,
        document: &Document,
        name: &OrganizationName,
        previous: &ContentHash,
    ) -> Result<(), Error> {
        match self.check_admin_record(document, name, previous)? {
            SignedWith::AdminKey => Ok(()),
            SignedWith::RecoveryKey => Err(Error::NotAuthorized),
        }
    }

    fn register_organization(&self, document: &Document) -> Result<Change, Error> {
        let record = OrganizationRegistration::read(document)?;
        let name = record.organization;
        let recovery_key = record.recovery_key.public_key()?;
        if *document.signer() != name.admin() {
            return Err(Error::NotAuthorized);
        }
        document.verify(&recovery_key)?;

        let parent = self.suffixes.parent(&name)?;
        if RESERVED_NAMES.contains(&name.as_str()) && !self.authority.trusts(document) {
            return Err(Error::NameNotAllowed);
        }
        if self.organizations.contains_key(&name) {
            return Err(Error::NameTaken);
        }
        match (&parent, &record.parent_approval) {
            (None, None) => {}
            (None, Some(_)) => {
                return Err(Error::InvalidRecord("only suborganizations have approval"));
            }
            (Some(_), None) => return Err(Error::NotApproved),
            (Some(parent), Some(approval)) => {
                let approval = self.approvals.get(approval).ok_or(Error::NotApproved)?;
                let matches = approval.organization == name
                    && recovery_key.has_fingerprint(&approval.recovery_key);
                if !matches {
                    return Err(Error::NotApproved);
                }
                if approval.withdrawn || self.withdrawn(parent).is_some() {
                    return Err(Error::ApprovalWithdrawn);
                }
            }
        }

        let mut organization = Organization {
            parent,
            approval: record.parent_approval,
            recovery_key,
            old_recovery_keys: Vec::new(),
            accounts: HashMap::new(),
            last_record: document.hash(),
            records: HashSet::new(),
            withdrawn: None,
        };
        let admin_key = RegisteredKey::new(&record.admin_key)?;
        organization.check_new_key(&admin_key.key)?;
        organization.accounts.insert(name.admin(), vec![admin_key]);
        Ok(Change::Register(name, Box::new(organization)))
    }

    fn change_keys(&self, document: &Document, now: Position) -> Result<Change, Error> {
        let record = KeyChange::read(document)?;
        let name = record.id.organization();
        let signed_with = self.check_admin_record(document, name, &record.previous)?;
        let organization = self.organization(name)?;
        let old_keys = organization
            .accounts
            .get(&record.id)
            .ok_or(Error::InvalidRecord("there is no such identity"))?;
        let mut keys = old_keys.clone();

        for invalidation in &record.invalidate {
            let key = keys
                .iter_mut()
                .find(|k| k.key.has_fingerprint(&invalidation.key))
                .ok_or(Error::InvalidRecord("there is no such key"))?;
            let before = match (invalidation.status, &invalidation.since) {
                (InvalidationReason::Retired, None) => now,
                (InvalidationReason::Retired, Some(_)) => {
                    return Err(Error::InvalidRecord("only a compromise has a start"));
                }
                (InvalidationReason::Compromised, Some(since)) => {
                    Position::before_all_at(since.unix_nanoseconds()).min(now)
                }
                (InvalidationReason::Compromised, None) => Position::START,
            };
            // A retired key may later be found to have been compromised, and a compromise may
            // be found to have started earlier. The reverse would let a thief protect
            // documents that were signed with a stolen key.
            let allowed = match (key.status, invalidation.status) {
                (KeyStatus::Active, _)
                | (
                    KeyStatus::Invalidated(InvalidationReason::Retired),
                    InvalidationReason::Compromised,
                ) => true,
                (
                    KeyStatus::Invalidated(InvalidationReason::Compromised),
                    InvalidationReason::Compromised,
                ) => key.valid_before.is_some_and(|old| before < old),
                (KeyStatus::Invalidated(_), InvalidationReason::Retired) => false,
            };
            if !allowed {
                return Err(Error::InvalidRecord("the key is already invalidated"));
            }
            key.invalidate(invalidation.status, before);
        }
        if let Some(reason) = record.invalidate_all {
            if signed_with != SignedWith::RecoveryKey {
                return Err(Error::NotAuthorized);
            }
            match reason {
                InvalidationReason::Retired => {
                    for key in keys.iter_mut().filter(|k| k.status == KeyStatus::Active) {
                        key.invalidate(reason, now);
                    }
                }
                // This includes keys that were invalidated earlier, because a thief may have
                // done that. Keys for which this record gives a start are not affected.
                InvalidationReason::Compromised => {
                    let has_own_start = |key: &RegisteredKey| {
                        record.invalidate.iter().any(|i| {
                            i.status == InvalidationReason::Compromised
                                && key.key.has_fingerprint(&i.key)
                        })
                    };
                    for key in keys.iter_mut().filter(|k| !has_own_start(k)) {
                        key.invalidate(reason, Position::START);
                    }
                }
            }
        }
        for added in &record.add {
            let key = RegisteredKey::new(added)?;
            organization.check_new_key(&key.key)?;
            if keys.iter().any(|k| k.key == key.key) {
                return Err(Error::InvalidRecord("the key is already in use"));
            }
            keys.push(key);
        }
        if keys == *old_keys {
            return Err(Error::InvalidRecord("nothing changes"));
        }
        let active = keys
            .iter()
            .filter(|k| k.status == KeyStatus::Active)
            .count();
        // Keys that were active and that this record declares compromised.
        let stops_a_thief = old_keys.iter().zip(&keys).any(|(old, new)| {
            old.status == KeyStatus::Active
                && new.status == KeyStatus::Invalidated(InvalidationReason::Compromised)
        });
        if active == 0
            && record.id.is_admin()
            && signed_with != SignedWith::RecoveryKey
            && !stops_a_thief
        {
            return Err(Error::InvalidRecord(
                "this would retire the last administrator key. Add a new key in the same \
                 change, or sign it with the recovery key",
            ));
        }
        let may_have_several = record.id.is_admin() || record.id == validator_id();
        if active > 1 && !may_have_several {
            return Err(Error::InvalidRecord(
                "this identity may have only one active key",
            ));
        }
        Ok(Change::SetKeys(record.id, keys))
    }

    /// Makes a change that was worked out by `evaluate`.
    fn commit(&mut self, document: &Document, change: Change, now: Position) {
        let hash = document.hash();
        match change {
            Change::Register(name, organization) => {
                self.organizations.insert(name, *organization);
            }
            Change::Approve(approval) => {
                if let Some(organization) = self.organizations.get_mut(&approval.organization) {
                    organization.approval = Some(hash.clone());
                    organization.withdrawn = None;
                }
                self.approvals.insert(hash.clone(), approval);
            }
            Change::Withdraw(approval) => {
                let entry = self.approvals.get_mut(&approval).expect("was checked");
                entry.withdrawn = true;
                // Another registration may have taken the name using another approval.
                if let Some(organization) = self.organizations.get_mut(&entry.organization)
                    && organization.approval.as_ref() == Some(&approval)
                {
                    organization.withdrawn = Some(now);
                }
            }
            Change::SetKeys(id, keys) => {
                let organization = self.organizations.get_mut(id.organization());
                organization.expect("was checked").accounts.insert(id, keys);
            }
            Change::SetRecoveryKey(name, key) => {
                let organization = self.organizations.get_mut(&name);
                let organization = organization.expect("was checked");
                let old = std::mem::replace(&mut organization.recovery_key, key);
                organization.old_recovery_keys.push(old);
            }
        }
        let organization = self.organizations.get_mut(document.signer().organization());
        let organization = organization.expect("was checked");
        organization.last_record = hash.clone();
        organization.records.insert(hash.clone());
        let record = AppliedRecord {
            signer: document.signer().clone(),
            key: document.key().clone(),
        };
        self.applied.insert(hash, record);
    }
}

impl fmt::Debug for Registry {
    /// Gives only a summary, because a registry can be very large.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("organizations", &self.organizations.len())
            .field("last_receipt", &self.last_receipt())
            .finish_non_exhaustive()
    }
}
