//! Checks the form of BSON data in documents.

use std::collections::HashSet;

use bson::RawDocument;
use bson::raw::RawBsonRef;

/// How deeply objects and arrays may be nested, including the outermost object. This is
/// about the same as the limit for JSON.
const MAX_DEPTH: usize = 128;

/// Whether data is a well-formed BSON document in which no object, at any depth, repeats a
/// field name.
///
/// BSON stores the position of each array item as its name. These must be correct, because
/// some programs use them and others ignore them.
pub(crate) fn is_strict_document(data: &[u8]) -> bool {
    RawDocument::from_bytes(data).is_ok_and(|document| is_valid(document, false, 1))
}

fn is_valid(document: &RawDocument, is_array: bool, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let mut names = HashSet::new();
    for (index, element) in document.iter().enumerate() {
        let Ok((name, value)) = element else {
            return false;
        };
        let name_is_valid = if is_array {
            is_position(name.as_str(), index)
        } else {
            names.insert(name.as_str())
        };
        let value_is_valid = match value {
            RawBsonRef::Document(inner) => is_valid(inner, false, depth + 1),
            RawBsonRef::Array(inner) => RawDocument::from_bytes(inner.as_bytes())
                .is_ok_and(|d| is_valid(d, true, depth + 1)),
            RawBsonRef::JavaScriptCodeWithScope(code) => is_valid(code.scope, false, depth + 1),
            _ => true,
        };
        if !name_is_valid || !value_is_valid {
            return false;
        }
    }
    true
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

    /// A document that has a value of every type.
    fn every_type() -> Vec<u8> {
        let inner = document(&[&int("a"), &int("b")]);
        let code = [string(b"x"), inner.clone()].concat();
        let code_length = i32::try_from(code.len() + 4).unwrap();
        document(&[
            &element(0x01, "double", &1.5f64.to_le_bytes()),
            &element(0x02, "string", &string("é".as_bytes())),
            &element(0x03, "object", &inner),
            &element(0x04, "array", &document(&[&int("0"), &int("1")])),
            &element(0x05, "binary", &[2, 0, 0, 0, 0, 7, 8]),
            &element(0x05, "old binary", &[5, 0, 0, 0, 2, 1, 0, 0, 0, 7]),
            &element(0x06, "undefined", &[]),
            &element(0x07, "object id", &[1; 12]),
            &element(0x08, "boolean", &[1]),
            &element(0x09, "date", &[1; 8]),
            &element(0x0a, "null", &[]),
            &element(0x0b, "pattern", b"a+\0i\0"),
            &element(0x0c, "pointer", &[string(b"x"), vec![1; 12]].concat()),
            &element(0x0d, "code", &string(b"x")),
            &element(0x0e, "symbol", &string(b"x")),
            &element(
                0x0f,
                "scope",
                &[&code_length.to_le_bytes(), &code[..]].concat(),
            ),
            &int("int"),
            &element(0x11, "timestamp", &[1; 8]),
            &element(0x12, "long", &[1; 8]),
            &element(0x13, "decimal", &[1; 16]),
            &element(0xff, "min", &[]),
            &element(0x7f, "max", &[]),
        ])
    }

    fn nested(depth: usize) -> Vec<u8> {
        (1..depth).fold(document(&[]), |inner, _| {
            document(&[&element(0x03, "a", &inner)])
        })
    }

    #[test]
    fn well_formed_documents_are_accepted() {
        for data in [document(&[]), every_type(), nested(MAX_DEPTH)] {
            assert!(is_strict_document(&data));
        }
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
            assert!(!is_strict_document(&data), "{data:?}");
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
            assert!(!is_strict_document(&data), "{data:?}");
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
        assert!(is_strict_document(&document(&[&array])));
    }

    #[test]
    fn deep_nesting_is_rejected() {
        assert!(!is_strict_document(&nested(MAX_DEPTH + 1)));
        assert!(!is_strict_document(&nested(5_000)));
    }

    #[test]
    fn damaged_data_never_causes_a_crash() {
        let valid = every_type();
        for length in 0..valid.len() {
            assert!(!is_strict_document(&valid[..length]));
            // Correct the length, so that the elements are read.
            let mut cut = valid[..length].to_vec();
            if let Some(start) = cut.first_chunk_mut() {
                *start = i32::try_from(length).unwrap().to_le_bytes();
            }
            is_strict_document(&cut);
            cut.push(0);
            if let Some(start) = cut.first_chunk_mut() {
                *start = i32::try_from(length + 1).unwrap().to_le_bytes();
            }
            is_strict_document(&cut);
        }
        for i in 0..valid.len() {
            for value in 0..=u8::MAX {
                let mut changed = valid.clone();
                changed[i] = value;
                is_strict_document(&changed);
            }
            for value in [i32::MIN, -1, 0, 1, 3, 4, 5, i32::MAX] {
                let mut changed = valid.clone();
                if let Some(bytes) = changed[i..].first_chunk_mut() {
                    *bytes = value.to_le_bytes();
                    is_strict_document(&changed);
                }
            }
        }
    }
}
