//! The error type used throughout the library.

use std::fmt;

/// Reasons that an operation in this library can fail.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An algorithm name is not one of the officially supported algorithms.
    UnsupportedAlgorithm(String),
    /// The algorithm may be used to verify signatures but not to create them.
    AlgorithmNotActive(&'static str),
    /// A signature names a different algorithm from the key used to check it.
    AlgorithmMismatch {
        /// The algorithm that the public key is tied to.
        key: &'static str,
        /// The algorithm named by the signature.
        signature: &'static str,
    },
    /// Text is not a hash in the form `algorithm:digest`.
    MalformedHash,
    /// Bytes are not a well-formed supply-link document, for the reason given.
    MalformedDocument(&'static str),
    /// The document format version is not supported.
    UnsupportedDocumentVersion(String),
    /// Text is not an ISO 8601 timestamp in the required form.
    MalformedTimestamp,
    /// Text is not a principal ID.
    MalformedPrincipalId,
    /// The key is not the one that the document says it was signed with.
    WrongKey,
    /// A key, signature or digest has the wrong length for its algorithm.
    InvalidLength {
        /// The number of bytes that the algorithm requires.
        expected: usize,
        /// The number of bytes that were supplied.
        actual: usize,
    },
    /// The signature was not made for this content by the holder of this key.
    InvalidSignature,
    /// The cryptography library could not create a key or a signature.
    CryptographyFailure,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedAlgorithm(name) => write!(f, "unsupported algorithm {name:?}"),
            Self::AlgorithmNotActive(name) => {
                write!(f, "algorithm {name} may only be used to verify signatures")
            }
            Self::AlgorithmMismatch { key, signature } => write!(
                f,
                "the key is for algorithm {key} but the signature names {signature}"
            ),
            Self::MalformedHash => write!(f, "malformed hash"),
            Self::MalformedDocument(reason) => write!(f, "malformed document: {reason}"),
            Self::UnsupportedDocumentVersion(version) => {
                write!(f, "unsupported document format version {version:?}")
            }
            Self::MalformedTimestamp => write!(
                f,
                "malformed timestamp: a date, a time with seconds and a timezone are required"
            ),
            Self::MalformedPrincipalId => write!(f, "malformed principal ID"),
            Self::WrongKey => write!(f, "the document names a different key"),
            Self::InvalidLength { expected, actual } => {
                write!(f, "expected {expected} bytes but found {actual}")
            }
            Self::InvalidSignature => write!(f, "invalid signature"),
            Self::CryptographyFailure => write!(f, "the cryptography library reported a failure"),
        }
    }
}

impl std::error::Error for Error {}

/// Returns an error unless `actual` is the length that an algorithm requires.
pub(crate) fn check_length(expected: usize, actual: usize) -> Result<(), Error> {
    if expected == actual {
        Ok(())
    } else {
        Err(Error::InvalidLength { expected, actual })
    }
}
