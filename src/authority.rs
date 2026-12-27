//! Where trust in registrations starts.

use std::collections::HashSet;

use crate::{ContentHash, Document};

/// The hash of the registration document of the `notary` organization.
///
/// There is none until the real organization has been created. This is a temporary
/// mechanism; see the to-do list in `docs/architecture-decisions.md`.
const NOTARY_REGISTRATION: Option<&str> = None;

/// The hash of the registration document of the `supply-link` organization, whose identity
/// `schemas@supply-link` signs the built-in schemas and new versions of them.
///
/// There is none until the real organization has been created.
const SUPPLY_LINK_REGISTRATION: Option<&str> = None;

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
        [NOTARY_REGISTRATION, SUPPLY_LINK_REGISTRATION]
            .into_iter()
            .flatten()
            .map(|hash| hash.parse().expect("built-in hashes are valid"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_schemas::SCHEMAS;

    /// The hash of the real public key of `schemas@supply-link`.
    ///
    /// There is none until the key has been created. Until then, the built-in schemas are
    /// signed with a throwaway key.
    const SCHEMAS_KEY: Option<&str> = None;

    /// See "Before the First Release" in `docs/architecture-decisions.md`.
    #[test]
    #[ignore = "only for releases; fails until the real organizations have been created"]
    fn release_has_built_in_registrations() {
        let missing: Vec<&str> = [
            ("notary", NOTARY_REGISTRATION),
            ("supply-link", SUPPLY_LINK_REGISTRATION),
        ]
        .into_iter()
        .filter(|(_, hash)| hash.is_none())
        .map(|(name, _)| name)
        .collect();
        assert!(
            missing.is_empty(),
            "no built-in registration of {missing:?}"
        );
        assert_eq!(KnownRegistrations::built_in().hashes.len(), 2);
    }

    /// Another test checks the signatures themselves.
    #[test]
    #[ignore = "only for releases; fails until the built-in schemas have the real signature"]
    fn release_has_schemas_signed_with_the_real_key() {
        let real_key = SCHEMAS_KEY.expect("the hash of the real key is not filled in");
        for schema in SCHEMAS {
            let document = Document::from_bytes(schema.document).unwrap();
            assert_eq!(
                document.key().to_string(),
                real_key,
                "{} is not signed with the real key",
                schema.name
            );
        }
    }
}
