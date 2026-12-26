//! Where trust in registrations starts.

use std::collections::HashSet;

use crate::{ContentHash, Document};

/// The hash of the registration document of the `notary` organization.
///
/// There is none until the real organization has been created. This is a temporary
/// mechanism; see the to-do list in `docs/architecture-decisions.md`.
const NOTARY_REGISTRATION: Option<&str> = None;

/// Decides whether to trust the registrations that trust in all others depends on.
///
/// These are the registrations of the organizations with reserved names, `notary` and
/// `supply-link`.
pub trait RegistrationAuthority: Send + Sync {
    /// Whether a registration of an organization with a reserved name is genuine.
    fn trusts(&self, registration: &Document) -> bool;
}

/// Trusts registration documents that have known hashes.
#[derive(Debug, Clone, Default)]
pub struct KnownRegistrations {
    hashes: HashSet<ContentHash>,
}

impl KnownRegistrations {
    /// Trusts only the registrations that are built into the library.
    ///
    /// There are none yet, so for now this trusts nothing.
    pub fn built_in() -> Self {
        NOTARY_REGISTRATION
            .map(|hash| hash.parse().expect("built-in hashes are valid"))
            .into_iter()
            .collect()
    }
}

impl FromIterator<ContentHash> for KnownRegistrations {
    fn from_iter<I: IntoIterator<Item = ContentHash>>(hashes: I) -> Self {
        Self {
            hashes: hashes.into_iter().collect(),
        }
    }
}

impl RegistrationAuthority for KnownRegistrations {
    fn trusts(&self, registration: &Document) -> bool {
        self.hashes.contains(&registration.hash())
    }
}
