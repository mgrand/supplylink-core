//! Hashes that identify documents and public keys.

use std::fmt;
use std::str::FromStr;

use aws_lc_rs::digest;

use crate::error::check_length;
use crate::{Error, HashAlgorithm};

/// The hash of a stored document or a public key, together with the algorithm that produced it.
///
/// The text form is the algorithm name, a colon and the digest in lowercase
/// hexadecimal, such as `sha-384:cb00753f…`. Each hash has exactly one text form, so
/// uppercase digits are rejected.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash {
    algorithm: HashAlgorithm,
    digest: Box<[u8]>,
}

impl ContentHash {
    /// Computes the hash of some exact bytes.
    pub fn of(bytes: &[u8]) -> Self {
        Self::compute(HashAlgorithm::Sha384, bytes)
    }

    /// Creates a hash from a digest that was computed earlier.
    pub fn from_digest(algorithm: HashAlgorithm, digest: &[u8]) -> Result<Self, Error> {
        check_length(provider(algorithm).output_len(), digest.len())?;
        Ok(Self {
            algorithm,
            digest: digest.into(),
        })
    }

    /// Whether this is the hash of the given bytes, using this hash's own algorithm.
    pub fn matches(&self, bytes: &[u8]) -> bool {
        *self == Self::compute(self.algorithm, bytes)
    }

    /// The algorithm that produced the hash.
    pub fn algorithm(&self) -> HashAlgorithm {
        self.algorithm
    }

    /// The digest, without the algorithm name.
    pub fn digest(&self) -> &[u8] {
        &self.digest
    }

    fn compute(algorithm: HashAlgorithm, bytes: &[u8]) -> Self {
        Self {
            algorithm,
            digest: digest::digest(provider(algorithm), bytes).as_ref().into(),
        }
    }
}

fn provider(algorithm: HashAlgorithm) -> &'static digest::Algorithm {
    match algorithm {
        HashAlgorithm::Sha384 => &digest::SHA384,
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.algorithm)?;
        self.digest.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({self})")
    }
}

impl FromStr for ContentHash {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let (name, hex) = text.split_once(':').ok_or(Error::MalformedHash)?;
        let algorithm = name.parse()?;
        let (pairs, []) = hex.as_bytes().as_chunks::<2>() else {
            return Err(Error::MalformedHash);
        };
        let digest = pairs
            .iter()
            .map(|[high, low]| Some(hex_value(*high)? << 4 | hex_value(*low)?))
            .collect::<Option<Vec<u8>>>()
            .ok_or(Error::MalformedHash)?;
        Self::from_digest(algorithm, &digest)
    }
}

fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Published SHA-384 values for "abc" and for empty input.
    const ABC: &str = "sha-384:cb00753f45a35e8bb5a03d699ac65007272c32ab0eded163\
                       1a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7";
    const EMPTY: &str = "sha-384:38b060a751ac96384cd9327eb1b1e36a21fdb71114be0743\
                         4c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b";

    #[test]
    fn matches_published_values() {
        assert_eq!(ContentHash::of(b"abc").to_string(), ABC);
        assert_eq!(ContentHash::of(b"").to_string(), EMPTY);
    }

    #[test]
    fn text_form_can_be_read_back() {
        let hash: ContentHash = ABC.parse().unwrap();
        assert_eq!(hash, ContentHash::of(b"abc"));
        assert_eq!(hash.algorithm(), HashAlgorithm::Sha384);
        assert_eq!(hash.digest().len(), 48);
    }

    #[test]
    fn detects_changed_bytes() {
        let hash = ContentHash::of(br#"{"a":1}"#);
        assert!(hash.matches(br#"{"a":1}"#));
        assert!(!hash.matches(br#"{"a": 1}"#));
    }

    #[test]
    fn bad_text_is_rejected() {
        let digest = ABC.strip_prefix("sha-384:").unwrap();
        let malformed = [
            String::new(),
            digest.to_owned(),
            format!("sha-384:{}", digest.to_uppercase()),
            format!("sha-384:{}", &digest[1..]),
            format!("sha-384: {}", &digest[1..]),
            format!("sha-384:é{}", &digest[2..]),
        ];
        for text in malformed {
            assert_eq!(
                text.parse::<ContentHash>(),
                Err(Error::MalformedHash),
                "{text}"
            );
        }
        assert_eq!(
            format!("sha-256:{digest}").parse::<ContentHash>(),
            Err(Error::UnsupportedAlgorithm("sha-256".to_owned()))
        );
        assert_eq!(
            ABC[..ABC.len() - 2].parse::<ContentHash>(),
            Err(Error::InvalidLength {
                expected: 48,
                actual: 47
            })
        );
    }
}
