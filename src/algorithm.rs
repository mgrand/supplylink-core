//! The officially supported algorithms.
//!
//! An algorithm name is stored with every signature and every hash. A name that is
//! not listed here is rejected. Names must match exactly, including letter case.

use std::fmt;
use std::str::FromStr;

use crate::Error;

/// What a supported signature algorithm may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AlgorithmStatus {
    /// May be used to create and to verify signatures.
    Active,
    /// Is being retired, so may only be used to verify existing signatures.
    VerifyOnly,
}

/// A supported signature algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SignatureAlgorithm {
    /// ML-DSA-65, defined by FIPS 204.
    MlDsa65,
    /// A second algorithm with a different status and different sizes, so that tests
    /// can cover retired algorithms and mismatched algorithms.
    #[cfg(test)]
    RetiredForTest,
}

impl SignatureAlgorithm {
    const ALL: &[Self] = &[
        Self::MlDsa65,
        #[cfg(test)]
        Self::RetiredForTest,
    ];

    /// The official name, which is stored with signatures.
    pub const fn name(self) -> &'static str {
        match self {
            Self::MlDsa65 => "ml-dsa-65",
            #[cfg(test)]
            Self::RetiredForTest => "retired-for-test",
        }
    }

    /// What the algorithm may currently be used for.
    pub const fn status(self) -> AlgorithmStatus {
        match self {
            Self::MlDsa65 => AlgorithmStatus::Active,
            #[cfg(test)]
            Self::RetiredForTest => AlgorithmStatus::VerifyOnly,
        }
    }
}

impl fmt::Display for SignatureAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for SignatureAlgorithm {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        find(Self::ALL, |a| a.name(), name)
    }
}

/// A supported algorithm for document hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum HashAlgorithm {
    /// SHA-384, defined by FIPS 180-4.
    Sha384,
}

impl HashAlgorithm {
    const ALL: &[Self] = &[Self::Sha384];

    /// The official name, which is stored with hashes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sha384 => "sha-384",
        }
    }
}

impl fmt::Display for HashAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for HashAlgorithm {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        find(Self::ALL, |a| a.name(), name)
    }
}

fn find<A: Copy>(all: &[A], name_of: fn(A) -> &'static str, name: &str) -> Result<A, Error> {
    all.iter()
        .copied()
        .find(|a| name_of(*a) == name)
        .ok_or_else(|| Error::UnsupportedAlgorithm(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_names_are_recognized() {
        assert_eq!("ml-dsa-65".parse(), Ok(SignatureAlgorithm::MlDsa65));
        assert_eq!("sha-384".parse(), Ok(HashAlgorithm::Sha384));
        assert_eq!(SignatureAlgorithm::MlDsa65.to_string(), "ml-dsa-65");
        assert_eq!(HashAlgorithm::Sha384.to_string(), "sha-384");
    }

    #[test]
    fn other_names_are_rejected() {
        for name in ["", "ML-DSA-65", " ml-dsa-65", "ed25519", "none", "sha-384"] {
            assert_eq!(
                name.parse::<SignatureAlgorithm>(),
                Err(Error::UnsupportedAlgorithm(name.to_owned()))
            );
        }
        for name in ["", "SHA-384", "sha384", "sha-256", "ml-dsa-65"] {
            assert_eq!(
                name.parse::<HashAlgorithm>(),
                Err(Error::UnsupportedAlgorithm(name.to_owned()))
            );
        }
    }

    #[test]
    fn ml_dsa_65_is_active() {
        assert_eq!(
            SignatureAlgorithm::MlDsa65.status(),
            AlgorithmStatus::Active
        );
    }
}
