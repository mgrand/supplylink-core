//! The notary role, which issues receipts for documents.

use std::fmt;
use std::sync::Arc;

use crate::records::{Confirmation, Receipt, Record};
use crate::{Document, Error, KeyStore, Outcome, PrincipalId, Registry, Timestamp};

/// A notary that keeps the history chain by itself.
///
/// This supports a single notary. How several notaries share a history chain has not
/// been decided.
pub struct Notary {
    id: PrincipalId,
    keys: Arc<dyn KeyStore>,
    registry: Registry,
}

impl Notary {
    /// Creates a notary that continues the history chain of a registry, in which the
    /// notary must be registered. The key store must have the notary's active key.
    ///
    /// It is an error if the ID can never belong to a notary, because it is not in the
    /// `notary` organization or one of its suborganizations, or because it is reserved, as
    /// `admin@notary` is. The registration and the key are checked when a receipt is issued.
    pub fn new(
        id: PrincipalId,
        keys: Arc<dyn KeyStore>,
        registry: Registry,
    ) -> Result<Self, Error> {
        if !id.is_notary() {
            return Err(Error::NotANotaryId(id));
        }
        Ok(Self { id, keys, registry })
    }

    /// What the notary knows from the history chain.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Accepts a registration record and issues a receipt for it.
    ///
    /// The notary refuses a record that would have no effect, and then issues no receipt.
    pub fn register(&mut self, record: &Document, now: &Timestamp) -> Result<Document, Error> {
        self.registry.check_record(record, now)?;
        self.issue(record, now, Confirmation::Registration)
    }

    /// Issues a receipt that shows only when a document was received. The notary does not
    /// check the document.
    pub fn record_time(&mut self, document: &Document, now: &Timestamp) -> Result<Document, Error> {
        self.issue(document, now, Confirmation::Time)
    }

    fn issue(
        &mut self,
        document: &Document,
        now: &Timestamp,
        confirms: Confirmation,
    ) -> Result<Document, Error> {
        self.registry.check_time(now)?;
        let signer = self.registry.find_signer(&*self.keys, &self.id)?;
        let receipt = Receipt {
            document: document.hash(),
            received: now.clone(),
            confirms,
            previous_receipt: self.registry.last_receipt().cloned(),
        }
        .sign(&self.id, now, &*signer)?;
        match self.registry.apply(document, &receipt)? {
            Outcome::NoEffect(error) => Err(error),
            Outcome::Applied | Outcome::TimeRecorded => Ok(receipt),
        }
    }
}

impl fmt::Debug for Notary {
    /// Omits the key store.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notary")
            .field("id", &self.id.to_string())
            .field("registry", &self.registry)
            .finish_non_exhaustive()
    }
}
