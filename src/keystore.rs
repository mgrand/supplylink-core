//! Finding the keys that sign documents.
//!
//! The software that uses the library implements [`KeyStore`] to give the library access to
//! its keys. A key store gives out [`Signer`]s, not private keys, because secure hardware
//! can sign with a private key but does not reveal it.
//!
//! The library finds keys by the hashes of their public keys. To sign on behalf of a
//! principal, it uses a key that is registered, active and in the key store; see
//! [`Registry::find_signer`](crate::Registry::find_signer).

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use crate::{ContentHash, Error, SignatureAlgorithm, Signer, SigningKey};

/// Gives the library access to keys that it can sign with.
///
/// An implementation is responsible for protecting the private keys. It should report its
/// own failures as [`Error::KeyStoreFailure`].
pub trait KeyStore: Send + Sync {
    /// Finds a key by the hash of its public key. Returns `None` if this store does not
    /// have the key.
    fn find(&self, key: &ContentHash) -> Result<Option<Arc<dyn Signer>>, Error>;

    /// Creates a new random key and stores it before returning.
    fn generate(&self, algorithm: SignatureAlgorithm) -> Result<Arc<dyn Signer>, Error>;
}

/// A key store that keeps keys only in memory, so they are lost when the program ends.
///
/// This is intended for tests and development.
#[derive(Default)]
pub struct MemoryKeyStore {
    keys: RwLock<HashMap<ContentHash, Arc<SigningKey>>>,
}

impl MemoryKeyStore {
    /// Creates an empty key store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a key.
    pub fn insert(&self, key: SigningKey) {
        self.add(Arc::new(key));
    }

    fn add(&self, key: Arc<SigningKey>) {
        let mut keys = self.keys.write().unwrap_or_else(PoisonError::into_inner);
        keys.insert(key.public_key().fingerprint(), key);
    }
}

impl KeyStore for MemoryKeyStore {
    fn find(&self, key: &ContentHash) -> Result<Option<Arc<dyn Signer>>, Error> {
        let keys = self.keys.read().unwrap_or_else(PoisonError::into_inner);
        Ok(keys.get(key).map(|k| Arc::clone(k) as Arc<dyn Signer>))
    }

    fn generate(&self, algorithm: SignatureAlgorithm) -> Result<Arc<dyn Signer>, Error> {
        let key = Arc::new(SigningKey::generate(algorithm)?);
        self.add(Arc::clone(&key));
        Ok(key)
    }
}

impl FromIterator<SigningKey> for MemoryKeyStore {
    fn from_iter<T: IntoIterator<Item = SigningKey>>(keys: T) -> Self {
        let store = Self::new();
        for key in keys {
            store.insert(key);
        }
        store
    }
}

impl fmt::Debug for MemoryKeyStore {
    /// Omits the keys.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryKeyStore").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SignatureAlgorithm::MlDsa65;

    #[test]
    fn generated_and_inserted_keys_can_be_found() {
        let store = MemoryKeyStore::new();
        let generated = store.generate(MlDsa65).unwrap().public_key();
        let inserted = SigningKey::generate(MlDsa65).unwrap();
        let inserted_public = inserted.public_key();
        store.insert(inserted);
        for public_key in [generated, inserted_public] {
            let signer = store.find(&public_key.fingerprint()).unwrap().unwrap();
            assert_eq!(signer.public_key(), public_key);
            let signature = signer.sign(b"content").unwrap();
            assert_eq!(public_key.verify(b"content", &signature), Ok(()));
        }
        assert!(store.find(&ContentHash::of(b"other")).unwrap().is_none());
    }
}
