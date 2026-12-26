//! What is known about organizations, identities and their keys.
//!
//! A [`Registry`] is built by applying records in the order of the history chain, which
//! is formed by the receipts of notaries. Everyone who applies the same chain reaches the
//! same result. When records conflict, the first valid one in the chain takes effect.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::records::{
    AccountRegistration, Confirmation, InvalidationReason, KeyChange, KeyRecord,
    OrganizationRegistration, Receipt, Record, RecoveryKeyChange, SuborganizationApproval,
    SuborganizationWithdrawal,
};
use crate::schema::validator_id;
use crate::{
    ContentHash, Document, Error, KeyStore, OrganizationName, PrincipalId, PublicKey,
    PublicSuffixes, RegistrationAuthority, SchemaCheck, SchemaSet, Signer, Timestamp,
};

const NOTARY: &str = "notary";
const RESERVED_NAMES: &[&str] = &[NOTARY, "supply-link"];

/// Nanoseconds since the start of 1970 in UTC.
type Time = i128;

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
    /// Documents that are shown to have existed before this time are valid. A key without
    /// a limit is active.
    valid_before: Option<Time>,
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

    fn invalidate(&mut self, reason: InvalidationReason, before: Time) {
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
    accounts: HashMap<PrincipalId, Vec<RegisteredKey>>,
    last_record: ContentHash,
    /// All of the organization's records, including the last.
    records: HashSet<ContentHash>,
    /// When the parent withdrew its approval.
    withdrawn: Option<Time>,
}

impl Organization {
    fn check_new_key(&self, key: &PublicKey) -> Result<(), Error> {
        let used =
            *key == self.recovery_key || self.accounts.values().flatten().any(|k| k.key == *key);
        if used {
            Err(Error::InvalidRecord("the key is already in use"))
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

/// The effect of a valid record.
enum Change {
    Register(OrganizationName, Organization),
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
    organizations: HashMap<OrganizationName, Organization>,
    approvals: HashMap<ContentHash, Approval>,
    /// The records that took effect.
    applied: HashSet<ContentHash>,
    /// When each document was first received by a notary.
    received: HashMap<ContentHash, Time>,
    last_receipt: Option<(ContentHash, Time)>,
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
            organizations: HashMap::new(),
            approvals: HashMap::new(),
            applied: HashSet::new(),
            received: HashMap::new(),
            last_receipt: None,
        };
        for document in [notary_registration, first_notary] {
            let time = document.timestamp().unix_nanoseconds();
            let change = registry.evaluate(document, time)?;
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
            registry.commit(document, change, time);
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
        let time = details.received.unix_nanoseconds();
        self.received.entry(document.hash()).or_insert(time);
        self.last_receipt = Some((receipt.hash(), time));
        if details.confirms == Confirmation::Time {
            return Ok(Outcome::TimeRecorded);
        }
        Ok(match self.evaluate(document, time) {
            Ok(change) => {
                self.commit(document, change, time);
                Outcome::Applied
            }
            Err(error) => Outcome::NoEffect(error),
        })
    }

    /// Checks whether a record would take effect if it were next in the history chain.
    pub fn check_record(&self, record: &Document, received: &Timestamp) -> Result<(), Error> {
        self.evaluate(record, received.unix_nanoseconds()).map(drop)
    }

    /// Checks that a document was signed by the principal that it names.
    ///
    /// If the key has since been invalidated, there must be a receipt in the history
    /// chain that shows that the document existed while the key could be relied on.
    pub fn check_signer(&self, document: &Document) -> Result<(), Error> {
        let hash = document.hash();
        if self.applied.contains(&hash) {
            return Ok(());
        }
        let key = self.find_key(document.signer(), document.key())?;
        document.verify(&key.key)?;

        let existed_before = |limit: Time| self.received.get(&hash).is_some_and(|r| *r < limit);
        if let Some(limit) = self.withdrawn(document.signer().organization())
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

    /// Checks a document's signer and checks its data against its schema.
    pub fn check_document(&self, document: &Document) -> Result<SchemaCheck, Error> {
        self.check_signer(document)?;
        self.schemas.check(document)
    }

    /// Makes a schema available for checking other documents.
    ///
    /// The first document is the `validated_schema` document, which vouches for the second,
    /// the schema document.
    pub fn add_schema(&mut self, validated: &Document, schema: &Document) -> Result<(), Error> {
        self.check_signer(validated)?;
        self.schemas.add(validated, schema)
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
    fn withdrawn(&self, name: &OrganizationName) -> Option<Time> {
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
            Some((_, last)) if received.unix_nanoseconds() < last => {
                Err(Error::InvalidRecord("earlier than the previous receipt"))
            }
            _ => Ok(()),
        }
    }

    /// Works out the effect that a record would have if it were next in the history chain.
    fn evaluate(&self, document: &Document, time: Time) -> Result<Change, Error> {
        let _ = self.schemas.check(document)?;
        // Anyone can send a record again. An old recovery record must not take effect twice.
        if self.applied.contains(&document.hash()) {
            return Err(Error::InvalidRecord("the record has already taken effect"));
        }
        match document.record_type().as_str() {
            OrganizationRegistration::TYPE => self.register_organization(document),
            SuborganizationApproval::TYPE => {
                let record = SuborganizationApproval::read(document)?;
                let parent = document.signer().organization();
                self.check_admin_record(document, parent, &record.previous)?;
                if self.suffixes.parent(&record.organization)?.as_ref() != Some(parent) {
                    return Err(Error::NotAuthorized);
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
                self.check_admin_record(document, name, &record.previous)?;
                let organization = self.organization(name)?;
                if organization.accounts.contains_key(&record.id) {
                    return Err(Error::NameTaken);
                }
                let key = RegisteredKey::new(&record.key)?;
                organization.check_new_key(&key.key)?;
                Ok(Change::SetKeys(record.id, vec![key]))
            }
            KeyChange::TYPE => self.change_keys(document, time),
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
            accounts: HashMap::new(),
            last_record: document.hash(),
            records: HashSet::new(),
            withdrawn: None,
        };
        let admin_key = RegisteredKey::new(&record.admin_key)?;
        organization.check_new_key(&admin_key.key)?;
        organization.accounts.insert(name.admin(), vec![admin_key]);
        Ok(Change::Register(name, organization))
    }

    fn change_keys(&self, document: &Document, time: Time) -> Result<Change, Error> {
        let record = KeyChange::read(document)?;
        let name = record.id.organization();
        let signed_with = self.check_admin_record(document, name, &record.previous)?;
        let organization = self.organization(name)?;
        let mut keys = organization
            .accounts
            .get(&record.id)
            .ok_or(Error::InvalidRecord("there is no such identity"))?
            .clone();

        if record.add.is_empty() && record.invalidate.is_empty() && record.invalidate_all.is_none()
        {
            return Err(Error::InvalidRecord("nothing changes"));
        }
        for invalidation in &record.invalidate {
            let key = keys
                .iter_mut()
                .find(|k| k.key.has_fingerprint(&invalidation.key))
                .ok_or(Error::InvalidRecord("there is no such key"))?;
            // A retired key may later be found to have been compromised, but not the reverse.
            let allowed = match key.status {
                KeyStatus::Active => true,
                KeyStatus::Invalidated(old) => {
                    old == InvalidationReason::Retired
                        && invalidation.status == InvalidationReason::Compromised
                }
            };
            if !allowed {
                return Err(Error::InvalidRecord("the key is already invalidated"));
            }
            let before = match (invalidation.status, &invalidation.since) {
                (InvalidationReason::Retired, None) => time,
                (InvalidationReason::Retired, Some(_)) => {
                    return Err(Error::InvalidRecord("only a compromise has a start"));
                }
                (InvalidationReason::Compromised, Some(since)) => {
                    since.unix_nanoseconds().min(time)
                }
                (InvalidationReason::Compromised, None) => Time::MIN,
            };
            key.invalidate(invalidation.status, before);
        }
        if let Some(reason) = record.invalidate_all {
            if signed_with != SignedWith::RecoveryKey {
                return Err(Error::NotAuthorized);
            }
            let before = match reason {
                InvalidationReason::Retired => time,
                InvalidationReason::Compromised => Time::MIN,
            };
            for key in keys.iter_mut().filter(|k| k.status == KeyStatus::Active) {
                key.invalidate(reason, before);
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
        let active = keys
            .iter()
            .filter(|k| k.status == KeyStatus::Active)
            .count();
        let may_have_several = record.id.is_admin() || record.id == validator_id();
        if active > 1 && !may_have_several {
            return Err(Error::InvalidRecord(
                "this identity may have only one active key",
            ));
        }
        Ok(Change::SetKeys(record.id, keys))
    }

    /// Makes a change that was worked out by `evaluate`.
    fn commit(&mut self, document: &Document, change: Change, time: Time) {
        let hash = document.hash();
        match change {
            Change::Register(name, organization) => {
                self.organizations.insert(name, organization);
            }
            Change::Approve(approval) => {
                self.approvals.insert(hash.clone(), approval);
            }
            Change::Withdraw(approval) => {
                let entry = self.approvals.get_mut(&approval).expect("was checked");
                entry.withdrawn = true;
                // Another registration may have taken the name using another approval.
                if let Some(organization) = self.organizations.get_mut(&entry.organization)
                    && organization.approval.as_ref() == Some(&approval)
                {
                    organization.withdrawn = Some(time);
                }
            }
            Change::SetKeys(id, keys) => {
                let organization = self.organizations.get_mut(id.organization());
                organization.expect("was checked").accounts.insert(id, keys);
            }
            Change::SetRecoveryKey(name, key) => {
                let organization = self.organizations.get_mut(&name);
                organization.expect("was checked").recovery_key = key;
            }
        }
        let organization = self.organizations.get_mut(document.signer().organization());
        let organization = organization.expect("was checked");
        organization.last_record = hash.clone();
        organization.records.insert(hash.clone());
        self.applied.insert(hash);
    }
}
