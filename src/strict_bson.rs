//! Checks the form of BSON data in documents.

use std::collections::HashSet;

use bson::RawDocument;
use bson::raw::RawBsonRef;

use crate::Error;

/// How deeply objects and arrays may be nested, including the outermost object. This is
/// about the same as the limit for JSON.
const MAX_DEPTH: usize = 128;

/// The most characters of a field name that an error includes.
const MAX_REPORTED_NAME: usize = 100;

/// Checks that data is a well-formed BSON document in which no object, at any depth, repeats a
/// field name, and that it has no values of the types that supply-link does not support.
///
/// BSON stores the position of each array item as its name. These must be correct, because
/// some programs use them and others ignore them.
pub(crate) fn check_document(data: &[u8]) -> Result<(), Error> {
    check(data, false, 1)
}

fn check(data: &[u8], is_array: bool, depth: usize) -> Result<(), Error> {
    let malformed = |_| Error::MalformedDocument("the BSON data is malformed");
    if depth > MAX_DEPTH {
        return Err(Error::MalformedDocument(
            "the BSON data is nested more than 128 levels deep",
        ));
    }
    let mut names = HashSet::new();
    let document = RawDocument::from_bytes(data).map_err(malformed)?;
    for (index, element) in document.iter().enumerate() {
        let (name, value) = element.map_err(malformed)?;
        let name = name.as_str();
        if is_array && !is_position(name, index) {
            return Err(Error::MalformedDocument(
                "an array in the BSON data has a wrong position",
            ));
        }
        if !is_array && !names.insert(name) {
            return Err(Error::MalformedDocument(
                "the BSON data repeats a field name",
            ));
        }
        match value {
            RawBsonRef::Document(inner) => check(inner.as_bytes(), false, depth + 1)?,
            RawBsonRef::Array(inner) => check(inner.as_bytes(), true, depth + 1)?,
            _ => {
                if let Some(bson_type) = unsupported_type(&value) {
                    return Err(Error::UnsupportedBsonType {
                        field: name.chars().take(MAX_REPORTED_NAME).collect(),
                        bson_type,
                    });
                }
            }
        }
    }
    Ok(())
}

/// The name of a value's type, if it is deprecated, only for use inside a database, or program
/// code. Schemas cannot describe these types either.
fn unsupported_type(value: &RawBsonRef<'_>) -> Option<&'static str> {
    match value {
        RawBsonRef::Undefined => Some("Undefined"),
        RawBsonRef::DbPointer(_) => Some("DBPointer"),
        RawBsonRef::Symbol(_) => Some("Symbol"),
        RawBsonRef::JavaScriptCode(_) => Some("JavaScript"),
        RawBsonRef::JavaScriptCodeWithScope(_) => Some("JavaScript with scope"),
        RawBsonRef::MinKey => Some("MinKey"),
        RawBsonRef::MaxKey => Some("MaxKey"),
        _ => None,
    }
}

/// Whether a name is the standard form of an array position. This does not create the text of
/// the position, because arrays can be long.
fn is_position(name: &str, index: usize) -> bool {
    let is_standard =
        name == "0" || (!name.starts_with('0') && name.bytes().all(|b| b.is_ascii_digit()));
    is_standard && name.parse() == Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes a BSON document from its elements.
    fn document(elements: &[&[u8]]) -> Vec<u8> {
        let body = elements.concat();
        let length = i32::try_from(body.len() + 5).unwrap();
        [&length.to_le_bytes(), &body[..], &[0]].concat()
    }

    /// Encodes one element of a BSON document.
    fn element(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
        [&[kind], name.as_bytes(), &[0], value].concat()
    }

    fn string(text: &[u8]) -> Vec<u8> {
        let length = i32::try_from(text.len() + 1).unwrap();
        [&length.to_le_bytes(), text, &[0]].concat()
    }

    fn int(name: &str) -> Vec<u8> {
        element(0x10, name, &[1, 0, 0, 0])
    }

    /// A document that has a value of every supported type.
    fn every_supported_type() -> Vec<u8> {
        let inner = document(&[&int("a"), &int("b")]);
        document(&[
            &element(0x01, "double", &1.5f64.to_le_bytes()),
            &element(0x02, "string", &string("é".as_bytes())),
            &element(0x03, "object", &inner),
            &element(0x04, "array", &document(&[&int("0"), &int("1")])),
            &element(0x05, "binary", &[2, 0, 0, 0, 0, 7, 8]),
            &element(0x05, "old binary", &[5, 0, 0, 0, 2, 1, 0, 0, 0, 7]),
            &element(0x07, "object id", &[1; 12]),
            &element(0x08, "boolean", &[1]),
            &element(0x09, "date", &[1; 8]),
            &element(0x0a, "null", &[]),
            &element(0x0b, "pattern", b"a+\0i\0"),
            &int("int"),
            &element(0x11, "timestamp", &[1; 8]),
            &element(0x12, "long", &[1; 8]),
            &element(0x13, "decimal", &[1; 16]),
        ])
    }

    /// An element of each type that is not supported, with the name of the type.
    fn unsupported_elements() -> Vec<(&'static str, Vec<u8>)> {
        let code = [string(b"x"), document(&[])].concat();
        let code_length = i32::try_from(code.len() + 4).unwrap();
        let scope = [&code_length.to_le_bytes(), &code[..]].concat();
        let pointer = [string(b"x"), vec![1; 12]].concat();
        [
            ("Undefined", 0x06, vec![]),
            ("DBPointer", 0x0c, pointer),
            ("JavaScript", 0x0d, string(b"x")),
            ("Symbol", 0x0e, string(b"x")),
            ("JavaScript with scope", 0x0f, scope),
            ("MinKey", 0xff, vec![]),
            ("MaxKey", 0x7f, vec![]),
        ]
        .map(|(bson_type, kind, value)| (bson_type, element(kind, "0", &value)))
        .into()
    }

    fn nested(depth: usize) -> Vec<u8> {
        (1..depth).fold(document(&[]), |inner, _| {
            document(&[&element(0x03, "a", &inner)])
        })
    }

    #[test]
    fn well_formed_documents_are_accepted() {
        for data in [document(&[]), every_supported_type(), nested(MAX_DEPTH)] {
            assert_eq!(check_document(&data), Ok(()));
        }
    }

    #[test]
    fn unsupported_types_are_named_at_any_depth() {
        for (bson_type, element_0) in unsupported_elements() {
            let error = Error::UnsupportedBsonType {
                field: "0".to_owned(),
                bson_type,
            };
            let inner = document(&[&element_0]);
            for data in [
                document(&[&int("a"), &element_0]),
                document(&[&element(0x03, "a", &inner)]),
                document(&[&element(0x04, "a", &inner)]),
                inner,
            ] {
                assert_eq!(check_document(&data), Err(error.clone()));
            }
        }
        let long = document(&[&element(0xff, &"é".repeat(500), &[])]);
        let message = check_document(&long).unwrap_err().to_string();
        assert_eq!(message.matches('é').count(), MAX_REPORTED_NAME);
        assert!(message.ends_with("has the BSON type MinKey, which is not supported"));
    }

    #[test]
    fn malformed_values_are_rejected() {
        let valid = document(&[&int("a")]);
        let mut wrong_length = valid.clone();
        wrong_length[0] += 1;
        let mut wrong_inner_length = document(&[&element(0x03, "a", &valid)]);
        wrong_inner_length[7] += 1;
        for data in [
            vec![],
            wrong_length,
            wrong_inner_length,
            [&valid[..], &[0]].concat(),
            document(&[&element(0x20, "unknown type", &[])]),
            document(&[&element(0x02, "a", &string(b"\xff"))]),
            document(&[&element(0x08, "a", &[2])]),
            document(&[&element(0x02, "a", &[0xff; 4])]),
            document(&[&element(0x05, "a", &[0xff, 0xff, 0xff, 0x7f, 0])]),
        ] {
            assert!(check_document(&data).is_err(), "{data:?}");
        }
    }

    #[test]
    fn repeated_names_and_wrong_array_positions_are_rejected() {
        let repeated = document(&[&int("a"), &int("b"), &int("a")]);
        for data in [
            document(&[&element(0x03, "x", &repeated)]),
            document(&[&element(
                0x04,
                "x",
                &document(&[&element(0x03, "0", &repeated)]),
            )]),
            repeated,
            document(&[&element(0x04, "x", &document(&[&int("0"), &int("0")]))]),
            document(&[&element(0x04, "x", &document(&[&int("1"), &int("0")]))]),
        ] {
            assert!(check_document(&data).is_err(), "{data:?}");
        }
    }

    #[test]
    fn array_positions_must_have_the_standard_form() {
        for index in [0, 1, 9, 10, 11, 100, 65_535, usize::MAX] {
            let name = index.to_string();
            assert!(is_position(&name, index));
            assert!(!is_position(&name, index ^ 1));
            for other in [format!("0{name}"), format!("+{name}"), format!(" {name}")] {
                assert!(!is_position(&other, index), "{other:?}");
            }
        }
        let too_large = format!("{}0", usize::MAX);
        for name in ["", "-0", "00", "a", "1a", "\u{661}", &too_large] {
            assert!(!is_position(name, 0) && !is_position(name, 1), "{name:?}");
        }
        // This has two-digit positions.
        let items: Vec<Vec<u8>> = (0..12).map(|i| int(&i.to_string())).collect();
        let items: Vec<&[u8]> = items.iter().map(Vec::as_slice).collect();
        let array = element(0x04, "a", &document(&items));
        assert_eq!(check_document(&document(&[&array])), Ok(()));
    }

    #[test]
    fn deep_nesting_is_rejected() {
        assert!(check_document(&nested(MAX_DEPTH + 1)).is_err());
        assert!(check_document(&nested(5_000)).is_err());
    }

    #[test]
    fn damaged_data_never_causes_a_crash() {
        let valid = every_supported_type();
        for length in 0..valid.len() {
            assert!(check_document(&valid[..length]).is_err());
            // Correct the length, so that the elements are read.
            let mut cut = valid[..length].to_vec();
            if let Some(start) = cut.first_chunk_mut() {
                *start = i32::try_from(length).unwrap().to_le_bytes();
            }
            let _ = check_document(&cut);
            cut.push(0);
            if let Some(start) = cut.first_chunk_mut() {
                *start = i32::try_from(length + 1).unwrap().to_le_bytes();
            }
            let _ = check_document(&cut);
        }
        for i in 0..valid.len() {
            for value in 0..=u8::MAX {
                let mut changed = valid.clone();
                changed[i] = value;
                let _ = check_document(&changed);
            }
            for value in [i32::MIN, -1, 0, 1, 3, 4, 5, i32::MAX] {
                let mut changed = valid.clone();
                if let Some(bytes) = changed[i..].first_chunk_mut() {
                    *bytes = value.to_le_bytes();
                    let _ = check_document(&changed);
                }
            }
        }
    }
}
