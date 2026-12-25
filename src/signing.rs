//! Creating and verifying signatures.
//!
//! Every key is tied to one algorithm, and every signature names its algorithm. This
//! module signs exactly the bytes it is given. The document format puts the algorithm
//! name in those bytes; see [`crate::document`].

use std::fmt;

use aws_lc_rs::signature::{
    KeyPair, ML_DSA_65_SIGNING, PqdsaKeyPair, PqdsaSigningAlgorithm, UnparsedPublicKey,
};

use crate::error::check_length;
use crate::{AlgorithmStatus, ContentHash, Error, SignatureAlgorithm};

/// A private key that creates signatures.
pub struct SigningKey {
    algorithm: SignatureAlgorithm,
    key_pair: PqdsaKeyPair,
}

impl SigningKey {
    /// Creates a new random key for an active algorithm.
    pub fn generate(algorithm: SignatureAlgorithm) -> Result<Self, Error> {
        check_active(algorithm)?;
        let key_pair =
            PqdsaKeyPair::generate(provider(algorithm)).map_err(|_| Error::CryptographyFailure)?;
        Ok(Self {
            algorithm,
            key_pair,
        })
    }

    /// The algorithm that the key is tied to.
    pub fn algorithm(&self) -> SignatureAlgorithm {
        self.algorithm
    }

    /// The public key that verifies this key's signatures.
    pub fn public_key(&self) -> PublicKey {
        PublicKey {
            algorithm: self.algorithm,
            bytes: self.key_pair.public_key().as_ref().into(),
        }
    }

    /// Signs the exact bytes of some content.
    pub fn sign(&self, content: &[u8]) -> Result<Signature, Error> {
        check_active(self.algorithm)?;
        let mut bytes = vec![0; provider(self.algorithm).signature_len()];
        let length = self
            .key_pair
            .sign(content, &mut bytes)
            .map_err(|_| Error::CryptographyFailure)?;
        bytes.truncate(length);
        Ok(Signature {
            algorithm: self.algorithm,
            bytes: bytes.into(),
        })
    }
}

impl fmt::Debug for SigningKey {
    /// Omits the private key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningKey")
            .field("algorithm", &self.algorithm)
            .finish_non_exhaustive()
    }
}

/// A public key that verifies signatures.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PublicKey {
    algorithm: SignatureAlgorithm,
    bytes: Box<[u8]>,
}

impl PublicKey {
    /// Creates a public key from its raw bytes.
    pub fn from_bytes(algorithm: SignatureAlgorithm, bytes: &[u8]) -> Result<Self, Error> {
        check_length(provider(algorithm).public_key_len(), bytes.len())?;
        Ok(Self {
            algorithm,
            bytes: bytes.into(),
        })
    }

    /// The algorithm that the key is tied to.
    pub fn algorithm(&self) -> SignatureAlgorithm {
        self.algorithm
    }

    /// The raw bytes of the key.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The hash of the raw bytes of the key, which documents use to refer to it.
    pub fn fingerprint(&self) -> ContentHash {
        ContentHash::of(&self.bytes)
    }

    /// Checks that a signature was made for exactly this content by the holder of the
    /// matching private key.
    pub fn verify(&self, content: &[u8], signature: &Signature) -> Result<(), Error> {
        if self.algorithm != signature.algorithm {
            return Err(Error::AlgorithmMismatch {
                key: self.algorithm.name(),
                signature: signature.algorithm.name(),
            });
        }
        verify_raw(self.algorithm, &self.bytes, content, &signature.bytes)
    }
}

/// A signature, together with the algorithm that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Signature {
    algorithm: SignatureAlgorithm,
    bytes: Box<[u8]>,
}

impl Signature {
    /// Creates a signature from its raw bytes. This does not verify it.
    pub fn from_bytes(algorithm: SignatureAlgorithm, bytes: &[u8]) -> Result<Self, Error> {
        check_length(provider(algorithm).signature_len(), bytes.len())?;
        Ok(Self {
            algorithm,
            bytes: bytes.into(),
        })
    }

    /// The algorithm named by the signature.
    pub fn algorithm(&self) -> SignatureAlgorithm {
        self.algorithm
    }

    /// The raw bytes of the signature.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn provider(algorithm: SignatureAlgorithm) -> &'static PqdsaSigningAlgorithm {
    match algorithm {
        SignatureAlgorithm::MlDsa65 => &ML_DSA_65_SIGNING,
        #[cfg(test)]
        SignatureAlgorithm::RetiredForTest => &aws_lc_rs::signature::ML_DSA_44_SIGNING,
    }
}

fn check_active(algorithm: SignatureAlgorithm) -> Result<(), Error> {
    match algorithm.status() {
        AlgorithmStatus::Active => Ok(()),
        AlgorithmStatus::VerifyOnly => Err(Error::AlgorithmNotActive(algorithm.name())),
    }
}

fn verify_raw(
    algorithm: SignatureAlgorithm,
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), Error> {
    UnparsedPublicKey::new(provider(algorithm).verification_algorithm(), public_key)
        .verify(message, signature)
        .map_err(|_| Error::InvalidSignature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use SignatureAlgorithm::{MlDsa65, RetiredForTest};

    const CONTENT: &[u8] = br#"{"product":"widget"}"#;

    /// Creates a key without checking that its algorithm is active, to stand for a key
    /// that was created before its algorithm was retired.
    fn old_key(algorithm: SignatureAlgorithm) -> SigningKey {
        SigningKey {
            algorithm,
            key_pair: PqdsaKeyPair::generate(provider(algorithm)).unwrap(),
        }
    }

    fn old_signature(key: &SigningKey, signed: &[u8]) -> Signature {
        let mut bytes = vec![0; provider(key.algorithm).signature_len()];
        key.key_pair.sign(signed, &mut bytes).unwrap();
        Signature::from_bytes(key.algorithm, &bytes).unwrap()
    }

    #[test]
    fn valid_signature_is_accepted_after_being_stored() {
        let key = SigningKey::generate(MlDsa65).unwrap();
        let signature = key.sign(CONTENT).unwrap();
        let public_key = key.public_key();
        assert_eq!(public_key.as_bytes().len(), 1952);
        assert_eq!(signature.as_bytes().len(), 3309);

        let public_key = PublicKey::from_bytes(MlDsa65, public_key.as_bytes()).unwrap();
        let signature = Signature::from_bytes(MlDsa65, signature.as_bytes()).unwrap();
        assert_eq!(public_key.verify(CONTENT, &signature), Ok(()));
    }

    #[test]
    fn tampering_is_detected() {
        let key = SigningKey::generate(MlDsa65).unwrap();
        let signature = key.sign(CONTENT).unwrap();
        let invalid = Err(Error::InvalidSignature);

        let changed_content = br#"{"product":"gadget"}"#;
        assert_eq!(
            key.public_key().verify(changed_content, &signature),
            invalid
        );

        let mut bytes = signature.as_bytes().to_vec();
        bytes[0] ^= 1;
        let changed_signature = Signature::from_bytes(MlDsa65, &bytes).unwrap();
        assert_eq!(
            key.public_key().verify(CONTENT, &changed_signature),
            invalid
        );

        let other_key = SigningKey::generate(MlDsa65).unwrap().public_key();
        assert_eq!(other_key.verify(CONTENT, &signature), invalid);
    }

    #[test]
    fn signature_for_another_algorithm_is_rejected() {
        let key = SigningKey::generate(MlDsa65).unwrap();
        let retired = old_key(RetiredForTest);
        let signature = old_signature(&retired, CONTENT);
        assert_eq!(
            key.public_key().verify(CONTENT, &signature),
            Err(Error::AlgorithmMismatch {
                key: "ml-dsa-65",
                signature: "retired-for-test"
            })
        );
    }

    #[test]
    fn retired_algorithm_can_verify_but_not_sign() {
        let not_active = Error::AlgorithmNotActive("retired-for-test");
        assert_eq!(
            SigningKey::generate(RetiredForTest).unwrap_err(),
            not_active
        );

        let key = old_key(RetiredForTest);
        assert_eq!(key.sign(CONTENT), Err(not_active));

        let signature = old_signature(&key, CONTENT);
        assert_eq!(key.public_key().verify(CONTENT, &signature), Ok(()));
    }

    #[test]
    fn wrong_lengths_are_rejected() {
        for actual in [0, 1951, 1953] {
            assert_eq!(
                PublicKey::from_bytes(MlDsa65, &vec![0; actual]),
                Err(Error::InvalidLength {
                    expected: 1952,
                    actual
                })
            );
        }
        for actual in [0, 3308, 3310] {
            assert_eq!(
                Signature::from_bytes(MlDsa65, &vec![0; actual]),
                Err(Error::InvalidLength {
                    expected: 3309,
                    actual
                })
            );
        }
    }

    #[test]
    fn matches_published_ml_dsa_65_values() {
        let data = include_str!("../tests/data/ml-dsa-65-wycheproof.txt");
        let field = |name: &str| -> Vec<u8> {
            let hex = data
                .lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
                .unwrap();
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        let (key, message) = (field("public_key"), field("message"));
        assert_eq!(
            verify_raw(MlDsa65, &key, &message, &field("valid_signature")),
            Ok(())
        );
        assert_eq!(
            verify_raw(MlDsa65, &key, &message, &field("invalid_signature")),
            Err(Error::InvalidSignature)
        );
    }

    #[test]
    fn debug_output_omits_the_private_key() {
        let key = SigningKey::generate(MlDsa65).unwrap();
        assert_eq!(format!("{key:?}"), "SigningKey { algorithm: MlDsa65, .. }");
    }
}
