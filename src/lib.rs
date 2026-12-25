//! Core functionality shared by all supply-link nodes.
//!
//! Supply-link supports a decentralized supply chain for small businesses.
//! See the repository README for an overview and the planned features of this
//! library.
//!
//! # Example
//!
//! ```
//! use supply_link_core::{DataFormat, Document, SignatureAlgorithm, SigningKey, Timestamp};
//!
//! # fn main() -> Result<(), supply_link_core::Error> {
//! let key = SigningKey::generate(SignatureAlgorithm::MlDsa65)?;
//! let signer = "admin@janesbakery".parse()?;
//! let data = br#"{"product":"widget"}"#;
//! let document = Document::sign(DataFormat::Json, data, &signer, &Timestamp::now(), &key)?;
//!
//! // Another node receives the stored bytes and checks them.
//! let received = Document::from_bytes(document.as_bytes())?;
//! received.verify(&key.public_key())?;
//! assert_eq!(received.data(), data);
//! assert_eq!(received.hash(), document.hash());
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod algorithm;
pub mod document;
mod error;
pub mod hash;
pub mod principal;
pub mod signing;
pub mod timestamp;

pub use algorithm::{AlgorithmStatus, HashAlgorithm, SignatureAlgorithm};
pub use document::{DataFormat, Document};
pub use error::Error;
pub use hash::ContentHash;
pub use principal::PrincipalId;
pub use signing::{PublicKey, Signature, SigningKey};
pub use timestamp::Timestamp;
