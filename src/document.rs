//! Signed documents.
//!
//! A stored document has this form:
//!
//! ```text
//! <envelope>.<data>.<signature algorithm>:<signature>
//! ```
//!
//! The envelope is a JSON object with these fields, all of which are required strings:
//!
//! | Field | Value |
//! |---|---|
//! | `type` | `supply-link` |
//! | `version` | `1.0` |
//! | `timestamp` | When the signer says it was signed; see [`Timestamp`] |
//! | `signer` | The ID of the principal that says it signed the document |
//! | `key` | The hash of the public key that verifies the signature |
//! | `record_type` | The name of the record type; see [`RecordType`] |
//! | `schema` | The hash of the document that contains the schema for the data; see [`crate::schema`] |
//! | `data_format` | `JSON` or `BSON` |
//!
//! The document that is the schema for schemas has the `schema` value `root` instead of a
//! hash. Its hash is built into the library, and any other document with that value is
//! rejected.
//!
//! The data is JSON or BSON. The signature is in unpadded base64url, and covers every
//! byte that comes before it, including the algorithm name and the colon.
//!
//! The data may contain `.` characters. The envelope ends where its JSON object ends,
//! and the data ends at the last `.` in the document.

use std::fmt;
use std::ops::Range;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::schema::{RecordType, SchemaReference, is_root_schema};
use crate::signing::check_active;
use crate::strict_bson::check_document;
use crate::strict_json::check_object;
use crate::{ContentHash, Error, PrincipalId, PublicKey, Signature, Signer, Timestamp};

const DOCUMENT_TYPE: &str = "supply-link";
const VERSION: &str = "1.0";
const SEPARATOR: u8 = b'.';

/// The format of the data in a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DataFormat {
    /// JSON text. It must be an object, and no object in it may repeat a field name.
    ///
    /// A number may have at most 15 digits, not counting zeros at the start or the exponent.
    /// Zeros at the end count. Apart from zero, it must be between about 2.3e-308 and
    /// 1.7e308, ignoring its sign. The exponent may have at most 3 digits, and the whole number
    /// at most 40 characters. Other numbers, such as long serial numbers, must be
    /// written as text.
    Json,
    /// A binary BSON document. No object in it may repeat a field name.
    ///
    /// The types Undefined, DBPointer, Symbol, JavaScript, JavaScript with scope, MinKey and
    /// MaxKey are not supported.
    Bson,
}

impl DataFormat {
    const fn name(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Bson => "BSON",
        }
    }

    fn from_name(name: &str) -> Result<Self, Error> {
        match name {
            "JSON" => Ok(Self::Json),
            "BSON" => Ok(Self::Bson),
            _ => Err(Error::MalformedDocument("unknown data format")),
        }
    }

    /// Checks that the data is a well-formed object without repeated field names.
    fn check(self, data: &[u8]) -> Result<(), Error> {
        match self {
            Self::Json => check_object(data).map_err(Error::MalformedDocument),
            Self::Bson => check_document(data),
        }
    }
}

/// The most bytes that an envelope may have. Anyone can send an envelope, because it is read
/// before the signature is checked. An ordinary one has a few hundred bytes.
const MAX_ENVELOPE_LENGTH: usize = 16 * 1024;

/// The fields that are checked before the rest of the envelope is read.
#[derive(Deserialize)]
struct EnvelopeHeader {
    #[serde(rename = "type")]
    document_type: String,
    version: Value,
}

/// The metadata at the start of a version 1.0 document. Fields that are not listed here are
/// ignored when a document is read, but are still covered by its signature and hash.
#[derive(Serialize, Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    document_type: String,
    version: String,
    timestamp: String,
    signer: String,
    key: String,
    record_type: String,
    schema: String,
    data_format: String,
}

/// The parts of the envelope that the creator of a document chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    /// The principal that signs the document.
    pub signer: PrincipalId,
    /// When the signer says the document was signed.
    pub timestamp: Timestamp,
    /// The name of the document's record type.
    pub record_type: RecordType,
    /// The schema for the document's data.
    pub schema: SchemaReference,
    /// The format of the document's data.
    pub data_format: DataFormat,
}

/// A signed document that keeps the exact bytes that are stored.
#[derive(Clone, PartialEq, Eq)]
pub struct Document {
    bytes: Box<[u8]>,
    /// The hash of the bytes, which is needed often.
    hash: ContentHash,
    metadata: Metadata,
    key: ContentHash,
    data: Range<usize>,
    signed_length: usize,
    signature: Signature,
}

impl Document {
    /// Creates a document by signing some data on behalf of a principal. This does not
    /// check the data against its schema.
    ///
    /// It is an error if the signer produces a signature that is not valid, which could
    /// happen if it is a faulty device.
    pub fn sign(metadata: Metadata, data: &[u8], signer: &dyn Signer) -> Result<Self, Error> {
        metadata.data_format.check(data)?;
        let public_key = signer.public_key();
        check_active(public_key.algorithm())?;
        let fingerprint = public_key.fingerprint();
        let envelope = serde_json::to_vec(&Envelope {
            document_type: DOCUMENT_TYPE.to_owned(),
            version: VERSION.to_owned(),
            timestamp: metadata.timestamp.to_string(),
            signer: metadata.signer.to_string(),
            key: fingerprint.to_string(),
            record_type: metadata.record_type.to_string(),
            schema: metadata.schema.to_string(),
            data_format: metadata.data_format.name().to_owned(),
        })
        .expect("an envelope can always be written as JSON");

        let mut bytes = envelope;
        bytes.push(SEPARATOR);
        let data_start = bytes.len();
        bytes.extend_from_slice(data);
        let data_end = bytes.len();
        bytes.push(SEPARATOR);
        bytes.extend_from_slice(public_key.algorithm().name().as_bytes());
        bytes.push(b':');

        let signed_length = bytes.len();
        let signature = signer.sign(&bytes)?;
        public_key.verify(&bytes, &signature)?;
        bytes.extend_from_slice(URL_SAFE_NO_PAD.encode(signature.as_bytes()).as_bytes());
        Ok(Self {
            hash: ContentHash::of(&bytes),
            bytes: bytes.into(),
            metadata,
            key: fingerprint,
            data: data_start..data_end,
            signed_length,
            signature,
        })
    }

    /// Reads a stored document. This checks its form but does **not** verify its
    /// signature, so nothing in it can be trusted until [`Document::verify`] succeeds.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let (header, _) = read_json_prefix::<EnvelopeHeader>(bytes)?;
        if header.document_type != DOCUMENT_TYPE {
            return Err(Error::MalformedDocument("not a supply-link document"));
        }
        if header.version != VERSION {
            let version = match header.version {
                Value::String(version) => version,
                other => other.to_string(),
            };
            return Err(Error::UnsupportedDocumentVersion(version));
        }
        let (envelope, envelope_end) = read_json_prefix::<Envelope>(bytes)?;
        // Known fields cannot be repeated, but this also covers the others and their numbers.
        if check_object(&bytes[..envelope_end]).is_err() {
            return Err(Error::MalformedDocument(
                "the envelope repeats a field name, or has a name or number that is not allowed",
            ));
        }
        let metadata = Metadata {
            signer: envelope.signer.parse()?,
            timestamp: envelope.timestamp.parse()?,
            record_type: envelope.record_type.parse()?,
            schema: envelope.schema.parse()?,
            data_format: DataFormat::from_name(&envelope.data_format)?,
        };
        let key = envelope.key.parse()?;
        if metadata.schema == SchemaReference::Root && !is_root_schema(bytes) {
            return Err(Error::UntrustedRootSchema);
        }

        if bytes.get(envelope_end) != Some(&SEPARATOR) {
            return Err(Error::MalformedDocument("no '.' after the envelope"));
        }
        let data_start = envelope_end + 1;
        let data_length = bytes[data_start..]
            .iter()
            .rposition(|b| *b == SEPARATOR)
            .ok_or(Error::MalformedDocument("no '.' after the data"))?;
        let data = data_start..data_start + data_length;

        // A stray '.' in a damaged signature makes part of it look like data. Reading the
        // signature first gives the right error.
        let trailer_start = data.end + 1;
        let malformed_signature = Error::MalformedDocument("malformed signature");
        let (name, encoded) = std::str::from_utf8(&bytes[trailer_start..])
            .ok()
            .and_then(|trailer| trailer.split_once(':'))
            .ok_or(malformed_signature.clone())?;
        let algorithm = name.parse()?;
        let signature = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| malformed_signature)?;
        let signature = Signature::from_bytes(algorithm, &signature)?;
        metadata.data_format.check(&bytes[data.clone()])?;
        Ok(Self {
            hash: ContentHash::of(bytes),
            bytes: bytes.into(),
            metadata,
            key,
            data,
            signed_length: trailer_start + name.len() + 1,
            signature,
        })
    }

    /// Checks that the document was signed by the holder of the private key that
    /// matches `key`, and has not changed since.
    ///
    /// This does not check that `key` belongs to the principal named by
    /// [`Document::signer`].
    pub fn verify(&self, key: &PublicKey) -> Result<(), Error> {
        if !key.has_fingerprint(&self.key) {
            return Err(Error::WrongKey);
        }
        key.verify(&self.bytes[..self.signed_length], &self.signature)
    }

    /// The hash that identifies the document. It covers the signature too.
    pub fn hash(&self) -> ContentHash {
        self.hash.clone()
    }

    /// The exact bytes to store.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// When the signer says the document was signed.
    pub fn timestamp(&self) -> &Timestamp {
        &self.metadata.timestamp
    }

    /// The principal that the document says signed it.
    pub fn signer(&self) -> &PrincipalId {
        &self.metadata.signer
    }

    /// The hash of the public key that the document says it was signed with.
    pub fn key(&self) -> &ContentHash {
        &self.key
    }

    /// The format of the data.
    pub fn data_format(&self) -> DataFormat {
        self.metadata.data_format
    }

    /// The name of the record type.
    pub fn record_type(&self) -> &RecordType {
        &self.metadata.record_type
    }

    /// The schema that the document says describes its data.
    pub fn schema(&self) -> &SchemaReference {
        &self.metadata.schema
    }

    /// The exact bytes of the data.
    pub fn data(&self) -> &[u8] {
        &self.bytes[self.data.clone()]
    }

    /// The signature.
    pub fn signature(&self) -> &Signature {
        &self.signature
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("hash", &self.hash())
            .field("timestamp", &self.metadata.timestamp.as_str())
            .field("signer", &self.metadata.signer.to_string())
            .field("record_type", &self.metadata.record_type.as_str())
            .field("data_format", &self.metadata.data_format)
            .field("data_length", &self.data.len())
            .finish_non_exhaustive()
    }
}

/// Reads the JSON object at the start of a document and returns it with the position where
/// it ends.
fn read_json_prefix<T: DeserializeOwned>(bytes: &[u8]) -> Result<(T, usize), Error> {
    let malformed = Error::MalformedDocument("malformed envelope");
    if bytes.first() != Some(&b'{') {
        return Err(malformed);
    }
    let start = &bytes[..bytes.len().min(MAX_ENVELOPE_LENGTH)];
    let mut values = serde_json::Deserializer::from_slice(start).into_iter();
    match values.next() {
        Some(Ok(value)) => Ok((value, values.byte_offset())),
        Some(Err(error)) if error.is_eof() && start.len() < bytes.len() => {
            Err(Error::MalformedDocument("the envelope has more than 16 KB"))
        }
        _ => Err(malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SignatureAlgorithm::MlDsa65;
    use crate::SigningKey;

    const DATA: &[u8] = br#"{"price": 1.50, "note":"a.b}."}"#;
    /// The BSON form of `{"a": 46}`. The value 46 is a `.` byte.
    const BSON: &[u8] = b"\x0c\0\0\0\x10a\0.\0\0\0\0";
    const SIGNER: &str = "admin@janes.bakery";
    const TIMESTAMP: &str = "2026-12-25T09:30:00.125-05:00";

    fn key() -> SigningKey {
        SigningKey::generate(MlDsa65).unwrap()
    }

    fn sign(format: DataFormat, data: &[u8], key: &SigningKey) -> Result<Document, Error> {
        let metadata = Metadata {
            signer: SIGNER.parse().unwrap(),
            timestamp: TIMESTAMP.parse().unwrap(),
            record_type: "test_record".parse().unwrap(),
            schema: SchemaReference::Hash(ContentHash::of(b"schema")),
            data_format: format,
        };
        Document::sign(metadata, data, key)
    }

    fn envelope(key: &SigningKey) -> String {
        format!(
            r#"{{"type":"supply-link","version":"1.0","timestamp":"{TIMESTAMP}","signer":"{SIGNER}","key":"{}","record_type":"test_record","schema":"{}","data_format":"JSON"}}"#,
            key.public_key().fingerprint(),
            ContentHash::of(b"schema")
        )
    }

    fn encode(signature: &Signature) -> String {
        URL_SAFE_NO_PAD.encode(signature.as_bytes())
    }

    /// Signs arbitrary text as if it were a document up to its signature.
    fn sign_raw(text: &str, key: &SigningKey) -> Vec<u8> {
        let signature = key.sign(text.as_bytes()).unwrap();
        format!("{text}{}", encode(&signature)).into_bytes()
    }

    /// Reads a correctly signed document that has the given envelope.
    fn read_with_envelope(envelope: &str, key: &SigningKey) -> Result<Document, Error> {
        Document::from_bytes(&sign_raw(&format!("{envelope}.{{}}.ml-dsa-65:"), key))
    }

    #[test]
    fn stored_form_is_as_specified() {
        let key = key();
        let document = sign(DataFormat::Json, DATA, &key).unwrap();
        let expected = format!(
            "{}.{}.ml-dsa-65:{}",
            envelope(&key),
            str::from_utf8(DATA).unwrap(),
            encode(document.signature())
        );
        assert_eq!(document.as_bytes(), expected.as_bytes());
        assert_eq!(document.hash(), ContentHash::of(expected.as_bytes()));
    }

    #[test]
    fn json_and_bson_containing_separators_can_be_read_back() {
        let key = key();
        for (format, data) in [(DataFormat::Json, DATA), (DataFormat::Bson, BSON)] {
            let document = sign(format, data, &key).unwrap();
            let read = Document::from_bytes(document.as_bytes()).unwrap();
            assert_eq!(read, document);
            assert_eq!(read.data(), data);
            assert_eq!(read.data_format(), format);
            assert_eq!(read.signer().to_string(), SIGNER);
            assert_eq!(read.timestamp().as_str(), TIMESTAMP);
            assert_eq!(read.key(), &key.public_key().fingerprint());
            assert_eq!(read.verify(&key.public_key()), Ok(()));
        }
    }

    #[test]
    fn changing_any_signed_byte_is_detected() {
        let key = key();
        let public_key = key.public_key();
        let document = sign(DataFormat::Json, DATA, &key).unwrap();
        for i in 0..document.signed_length {
            let mut bytes = document.as_bytes().to_vec();
            bytes[i] ^= 1;
            let result = Document::from_bytes(&bytes).and_then(|d| d.verify(&public_key));
            assert!(result.is_err(), "change to byte {i} was accepted");
        }
    }

    #[test]
    fn only_the_named_key_is_accepted() {
        let (key, other) = (key(), key());
        let document = sign(DataFormat::Json, DATA, &key).unwrap();
        assert_eq!(document.verify(&other.public_key()), Err(Error::WrongKey));

        // Signed by `other`, but naming `key`.
        let document = read_with_envelope(&envelope(&key), &other).unwrap();
        assert_eq!(document.verify(&other.public_key()), Err(Error::WrongKey));
        assert_eq!(
            document.verify(&key.public_key()),
            Err(Error::InvalidSignature)
        );
    }

    #[test]
    fn signature_must_cover_the_algorithm_name() {
        let key = key();
        let covered = format!("{}.{{}}.", envelope(&key));
        let signature = key.sign(covered.as_bytes()).unwrap();
        let bytes = format!("{covered}ml-dsa-65:{}", encode(&signature));
        let document = Document::from_bytes(bytes.as_bytes()).unwrap();
        assert_eq!(
            document.verify(&key.public_key()),
            Err(Error::InvalidSignature)
        );
    }

    #[test]
    fn invalid_signature_from_a_faulty_signer_is_detected() {
        struct Faulty(SigningKey);
        impl Signer for Faulty {
            fn public_key(&self) -> PublicKey {
                self.0.public_key()
            }
            fn sign(&self, _content: &[u8]) -> Result<Signature, Error> {
                self.0.sign(b"something else")
            }
        }
        let metadata = sign(DataFormat::Json, DATA, &key()).unwrap().metadata;
        assert_eq!(
            Document::sign(metadata, DATA, &Faulty(key())),
            Err(Error::InvalidSignature)
        );
    }

    #[test]
    fn separator_in_a_damaged_signature_is_reported_correctly() {
        let document = sign(DataFormat::Json, DATA, &key()).unwrap();
        let read_with_separator_at = |position: usize| {
            let mut bytes = document.as_bytes().to_vec();
            bytes[position] = b'.';
            Document::from_bytes(&bytes).unwrap_err()
        };
        let end = document.as_bytes().len();
        for position in [
            document.signed_length,
            document.signed_length + 100,
            end - 1,
        ] {
            assert_eq!(
                read_with_separator_at(position),
                Error::MalformedDocument("malformed signature")
            );
        }
        // This leaves `dsa-65` as the name of the algorithm.
        let name = document.signed_length - "ml-dsa-65:".len();
        assert_eq!(
            read_with_separator_at(name + 2),
            Error::UnsupportedAlgorithm("dsa-65".to_owned())
        );
    }

    #[test]
    fn json_data_must_be_an_object_without_repeated_names() {
        let key = key();
        let repeated = "the JSON data is malformed, repeats a field name or is nested too deeply";
        for (data, reason) in [
            ("42", "the JSON data is not an object"),
            ("[1]", "the JSON data is not an object"),
            (r#"{"price":5,"price":500}"#, repeated),
        ] {
            let error = Error::MalformedDocument(reason);
            let signed = sign(DataFormat::Json, data.as_bytes(), &key);
            assert_eq!(signed, Err(error.clone()));
            let text = format!("{}.{data}.ml-dsa-65:", envelope(&key));
            let read = Document::from_bytes(&sign_raw(&text, &key));
            assert_eq!(read, Err(error.clone()));
        }
    }

    #[test]
    fn extra_envelope_fields_are_accepted_and_signed() {
        let key = key();
        let envelope = envelope(&key).replace('}', r#","extra":"x"}"#);
        let document = read_with_envelope(&envelope, &key).unwrap();
        assert_eq!(document.verify(&key.public_key()), Ok(()));

        let changed = str::from_utf8(document.as_bytes())
            .unwrap()
            .replace(r#":"x""#, r#":"y""#);
        let document = Document::from_bytes(changed.as_bytes()).unwrap();
        assert_eq!(
            document.verify(&key.public_key()),
            Err(Error::InvalidSignature)
        );
    }

    #[test]
    fn envelope_length_is_limited() {
        let key = key();
        let good = envelope(&key);
        let too_long = Err(Error::MalformedDocument("the envelope has more than 16 KB"));
        // The extra field and its punctuation take 7 bytes besides the filler.
        let read = |length: usize, filler: &str| {
            let filler = filler.repeat((length - good.len() - 7) / filler.len());
            let envelope = good.replace('}', &format!(r#","x":"{filler}"}}"#));
            read_with_envelope(&envelope, &key).map(drop)
        };
        assert_eq!(read(MAX_ENVELOPE_LENGTH, "a"), Ok(()));
        assert_eq!(read(MAX_ENVELOPE_LENGTH + 1, "a"), too_long);
        // The limit can be in the middle of a character.
        for length in 0..3 {
            assert_eq!(read(2 * MAX_ENVELOPE_LENGTH + length, "世"), too_long);
        }
        // The data can be longer.
        let data = format!(r#"{{"x":"{}"}}"#, "a".repeat(2 * MAX_ENVELOPE_LENGTH));
        let document = sign(DataFormat::Json, data.as_bytes(), &key).unwrap();
        assert!(Document::from_bytes(document.as_bytes()).is_ok());
        // An envelope that ends too early is damaged, not too long.
        let damaged = Document::from_bytes(&good.as_bytes()[..good.len() - 1]).map(drop);
        let malformed = Err(Error::MalformedDocument("malformed envelope"));
        assert_eq!(damaged, malformed);
    }

    #[test]
    fn envelope_fields_cannot_be_repeated() {
        let key = key();
        let good = envelope(&key);
        let read = |extra: &str| {
            let envelope = good.replace('}', &format!(",{extra}}}"));
            read_with_envelope(&envelope, &key).map(drop)
        };
        for extra in [r#""x":1,"X":2"#, r#""x":{"a":1},"y":{"a":1}"#] {
            assert_eq!(read(extra), Ok(()), "{extra}");
        }
        let repeated = Err(Error::MalformedDocument(
            "the envelope repeats a field name, or has a name or number that is not allowed",
        ));
        for extra in [
            r#""x":1,"x":2"#,
            r#""x":1,"\u0078":1"#,
            r#""x":[{"a":1,"a":1}]"#,
        ] {
            assert_eq!(read(extra), repeated, "{extra}");
        }
        for extra in [r#""type":"supply-link""#, r#""signer":"admin@a""#] {
            assert!(read(extra).is_err(), "{extra}");
        }
        // The rules for other versions are not known.
        let other = good.replace(r#""version":"1.0""#, r#""x":1,"x":2,"version":"9""#);
        assert_eq!(
            read_with_envelope(&other, &key).map(drop),
            Err(Error::UnsupportedDocumentVersion("9".to_owned()))
        );
    }

    #[test]
    fn envelope_values_are_required_and_checked() {
        let key = key();
        let good = envelope(&key);
        let read = |old: &str, new: &str| {
            assert!(good.contains(old), "{old}");
            read_with_envelope(&good.replace(old, new), &key).unwrap_err()
        };
        for field in [
            "type",
            "version",
            "timestamp",
            "signer",
            "key",
            "record_type",
            "schema",
            "data_format",
        ] {
            let error = read(&format!(r#""{field}":"#), r#""renamed":"#);
            assert_eq!(error, Error::MalformedDocument("malformed envelope"));
        }
        for (old, new) in [
            (r#""supply-link""#, r#""Supply-Link""#),
            (r#""JSON""#, r#""json""#),
            (r#""JSON""#, r#""XML""#),
            ("}", r#","version":"1.0"}"#),
        ] {
            let error = read(old, new);
            assert!(
                matches!(error, Error::MalformedDocument(_)),
                "{new}: {error}"
            );
        }
        for version in ["1", "1.1", "2.0"] {
            assert_eq!(
                read("1.0", version),
                Error::UnsupportedDocumentVersion(version.to_owned())
            );
        }
        assert_eq!(
            read(r#""1.0""#, "1.0"),
            Error::UnsupportedDocumentVersion("1.0".to_owned())
        );
        // The version is reported even if the other fields are not those of version 1.0.
        let other = r#"{"type":"supply-link","version":"other"}"#;
        assert_eq!(
            read_with_envelope(other, &key).unwrap_err(),
            Error::UnsupportedDocumentVersion("other".to_owned())
        );
        assert_eq!(read(".125-05:00", ""), Error::MalformedTimestamp);
        assert_eq!(read(SIGNER, "admin"), Error::MalformedPrincipalId);
        let key_hash = key.public_key().fingerprint().to_string();
        assert_eq!(read(&key_hash, "1234"), Error::MalformedHash);
        assert_eq!(read("test_record", "Test"), Error::MalformedRecordType);
        let schema = ContentHash::of(b"schema").to_string();
        assert_eq!(read(&schema, "1234"), Error::MalformedHash);
        assert_eq!(read(&schema, "root"), Error::UntrustedRootSchema);
    }

    #[test]
    fn bad_structure_is_rejected() {
        let key = key();
        let envelope = envelope(&key);
        let read = |text: &str| Document::from_bytes(&sign_raw(text, &key)).unwrap_err();
        let malformed = [
            String::new(),
            format!(" {envelope}.{{}}.ml-dsa-65:"),
            r#"["supply-link","1.0","","","","","","JSON"].{}.ml-dsa-65:"#.to_owned(),
            format!("{envelope}{{}}.ml-dsa-65:"),
            format!("{envelope}.ml-dsa-65:"),
            format!("{envelope}.{{.ml-dsa-65:"),
            format!("{envelope}.{{}}.ml-dsa-65"),
            format!("{envelope}.{{}}.ml-dsa-65:="),
        ];
        for text in malformed {
            let error = read(&text);
            assert!(
                matches!(error, Error::MalformedDocument(_)),
                "{text}: {error}"
            );
        }
        assert_eq!(
            read(&format!("{envelope}.{{}}.none:")),
            Error::UnsupportedAlgorithm("none".to_owned())
        );
    }

    #[test]
    fn data_must_match_its_format() {
        let key = key();
        for (format, data) in [
            (DataFormat::Json, &b""[..]),
            (DataFormat::Json, b"{} {}"),
            (DataFormat::Json, BSON),
            (DataFormat::Bson, b""),
            (DataFormat::Bson, DATA),
            (DataFormat::Bson, &BSON[..BSON.len() - 1]),
        ] {
            assert!(matches!(
                sign(format, data, &key),
                Err(Error::MalformedDocument(_))
            ));
        }
    }
}
