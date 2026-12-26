//! Checks the form of JSON data in documents.

use std::collections::HashSet;
use std::fmt;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};

/// Whether data is a JSON object in which no object, at any depth, repeats a field name.
///
/// Programs disagree about the meaning of a repeated name, so signed data that has one
/// could be read in different ways. Data that is nested too deeply, or has a number that is
/// too large for a 64-bit floating-point number, is not accepted either.
pub(crate) fn is_strict_object(data: &[u8]) -> bool {
    matches!(serde_json::from_slice(data), Ok(Checked::Object))
}

/// What is left of a JSON value after it has been checked.
enum Checked {
    Object,
    Other,
}

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(CheckingVisitor)
    }
}

struct CheckingVisitor;

impl<'de> Visitor<'de> for CheckingVisitor {
    type Value = Checked;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Checked, A::Error> {
        let mut names = HashSet::new();
        while let Some(name) = map.next_key::<String>()? {
            if !names.insert(name) {
                return Err(A::Error::custom("repeated field name"));
            }
            map.next_value::<Checked>()?;
        }
        Ok(Checked::Object)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Checked, A::Error> {
        while items.next_element::<Checked>()?.is_some() {}
        Ok(Checked::Other)
    }

    fn visit_unit<E>(self) -> Result<Checked, E> {
        Ok(Checked::Other)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Checked, E> {
        Ok(Checked::Other)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Checked, E> {
        Ok(Checked::Other)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Checked, E> {
        Ok(Checked::Other)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Checked, E> {
        Ok(Checked::Other)
    }

    fn visit_str<E>(self, _: &str) -> Result<Checked, E> {
        Ok(Checked::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_with_distinct_names_are_accepted() {
        for json in [
            "{}",
            r#" {"a": [1, -2, 1.5, "x", true, null, {"a": {}}], "b": {"a": 1}} "#,
            r#"{"items": [{"a": 1}, {"a": 2}], "A": 1, "a": 2}"#,
        ] {
            assert!(is_strict_object(json.as_bytes()), "{json}");
        }
    }

    #[test]
    fn other_values_are_rejected() {
        for json in [
            "",
            "42",
            r#""hello""#,
            "[1, 2]",
            "[{}]",
            "null",
            "true",
            "{} {}",
            "{",
        ] {
            assert!(!is_strict_object(json.as_bytes()), "{json}");
        }
    }

    #[test]
    fn repeated_names_are_rejected_at_any_depth() {
        for json in [
            r#"{"price": 5, "price": 500}"#,
            r#"{"price": 5, "price": 5}"#,
            r#"{"a": 1, "\u0061": 2}"#,
            r#"{"a": {"b": 1, "b": 2}}"#,
            r#"{"a": [[{"b": 1, "c": 3, "b": 2}]]}"#,
        ] {
            assert!(!is_strict_object(json.as_bytes()), "{json}");
        }
    }

    #[test]
    fn deep_nesting_is_rejected_without_a_crash() {
        let depth = 1_000_000;
        let json = format!("{{\"a\":{}{}}}", "[".repeat(depth), "]".repeat(depth));
        assert!(!is_strict_object(json.as_bytes()));
    }
}
