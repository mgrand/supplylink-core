//! Core functionality shared by all supply-link nodes.
//!
//! Supply-link supports a decentralized supply chain for small businesses.
//! See the repository README for an overview and the planned features of this
//! library.
//!
//! # Example
//!
//! ```
//! use supply_link_core::{
//!     ContentHash, DataFormat, Document, Metadata, SchemaReference, SignatureAlgorithm,
//!     SigningKey, Timestamp,
//! };
//!
//! # fn main() -> Result<(), supply_link_core::Error> {
//! # let schema_hash = ContentHash::of(b"stands for a validated schema");
//! let key = SigningKey::generate(SignatureAlgorithm::MlDsa65)?;
//! let metadata = Metadata {
//!     signer: "admin@janesbakery".parse()?,
//!     timestamp: Timestamp::now(),
//!     record_type: "product".parse()?,
//!     schema: SchemaReference::Hash(schema_hash),
//!     data_format: DataFormat::Json,
//! };
//! let data = br#"{"product":"widget"}"#;
//! let document = Document::sign(metadata, data, &key)?;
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
pub mod authority;
mod builtin_schemas;
pub mod document;
mod error;
pub mod hash;
pub mod keystore;
pub mod names;
pub mod notary;
pub mod principal;
pub mod records;
pub mod registry;
pub mod schema;
mod schema_safety;
pub mod signing;
mod strict_bson;
mod strict_json;
pub mod timestamp;
pub mod validator;

pub use algorithm::{AlgorithmStatus, HashAlgorithm, SignatureAlgorithm};
pub use authority::{KnownRegistrations, RegistrationAuthority};
pub use document::{DataFormat, Document, Metadata};
pub use error::Error;
pub use hash::ContentHash;
pub use keystore::{KeyStore, MemoryKeyStore};
pub use names::PublicSuffixes;
pub use notary::Notary;
pub use principal::{OrganizationName, PrincipalId};
pub use registry::{KeyStatus, Outcome, RegisteredKey, Registry};
pub use schema::{RecordType, SchemaCheck, SchemaReference, SchemaSet};
pub use signing::{PrivateKeyBytes, PublicKey, Signature, Signer, SigningKey};
pub use timestamp::Timestamp;
pub use validator::SchemaValidator;
