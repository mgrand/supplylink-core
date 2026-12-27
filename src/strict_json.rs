//! Checks the form of JSON data in documents.

use std::collections::HashSet;
use std::fmt;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};

/// The most digits that a number may have, not counting leading zeros or the exponent. A
/// 64-bit floating-point number can tell apart all numbers with this many digits.
const MAX_DIGITS: usize = 15;

/// The most digits that the exponent of a number may have. This only matters for zero, because
/// other numbers with a longer exponent are too large or too close to zero.
const MAX_EXPONENT_DIGITS: usize = 3;

/// The most characters that a number may have in all. Only extra zeros can make it longer.
const MAX_NUMBER_LENGTH: usize = 40;

/// `serde_json` uses names that start with this for its own purposes when some of its
/// features are enabled, and would then misread an object that contains one.
const RESERVED_PREFIX: &str = "$serde_json::private::";

/// Checks that data is a JSON object in which no object, at any depth, repeats a field name,
/// and that every program reads its numbers in the same way. If not, the error is the reason.
///
/// Programs disagree about the meaning of a repeated name, so signed data that has one
/// could be read in different ways. Data that is nested too deeply is not accepted either.
///
/// Another package in the same program can enable features of `serde_json` that change how
/// it reads numbers. The result of this function must not depend on them.
pub(crate) fn check_object(data: &[u8]) -> Result<(), &'static str> {
    let first = data.iter().find(|b| !b" \t\n\r".contains(b));
    if first != Some(&b'{') {
        return Err("the JSON data is not an object");
    }
    check_tokens(data)?;
    match serde_json::from_slice(data) {
        Ok(Checked) => Ok(()),
        Err(_) => Err("the JSON data is malformed, repeats a field name or is nested too deeply"),
    }
}

/// Checks the numbers and field names in data that may not be well-formed JSON.
fn check_tokens(data: &[u8]) -> Result<(), &'static str> {
    let mut rest = data;
    while let Some(&first) = rest.first() {
        let length = match first {
            b'"' => {
                let length = string_length(rest);
                let next = rest[length..].iter().find(|b| !b" \t\n\r".contains(b));
                if next == Some(&b':') && is_reserved(&rest[..length]) {
                    return Err(
                        "a field name in the JSON data starts with \"$serde_json::private::\"",
                    );
                }
                length
            }
            b'-' | b'0'..=b'9' => {
                let end = |b: &u8| !matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E');
                let length = rest.iter().position(end).unwrap_or(rest.len());
                check_number(&rest[..length])?;
                length
            }
            _ => 1,
        };
        rest = &rest[length..];
    }
    Ok(())
}

/// The length of the string at the start of some JSON, including its quotation marks.
fn string_length(json: &[u8]) -> usize {
    let mut escaped = false;
    let end = json.iter().skip(1).position(|&b| {
        let is_end = b == b'"' && !escaped;
        escaped = b == b'\\' && !escaped;
        is_end
    });
    end.map_or(json.len(), |end| end + 2)
}

fn is_reserved(name: &[u8]) -> bool {
    serde_json::from_slice::<String>(name).is_ok_and(|name| name.starts_with(RESERVED_PREFIX))
}

fn check_number(number: &[u8]) -> Result<(), &'static str> {
    let digits = number
        .iter()
        .take_while(|b| !b"eE".contains(b))
        .filter(|b| b.is_ascii_digit())
        .skip_while(|b| **b == b'0')
        .count();
    if digits > MAX_DIGITS {
        return Err("a number in the JSON data has more than 15 digits. Write it as text instead");
    }
    // A malformed number is reported later.
    let value = str::from_utf8(number)
        .ok()
        .and_then(|n| n.parse::<f64>().ok());
    if digits > 0 && value.is_some_and(|value| !value.is_normal()) {
        return Err(
            "a number in the JSON data is too large or too close to zero. Write it as text instead",
        );
    }
    if number.len() > MAX_NUMBER_LENGTH {
        return Err("a number in the JSON data has more than 40 characters. Remove extra zeros");
    }
    let exponent = number.iter().skip_while(|b| !b"eE".contains(b));
    if exponent.filter(|b| b.is_ascii_digit()).count() > MAX_EXPONENT_DIGITS {
        return Err("a number in the JSON data has an exponent of more than 3 digits");
    }
    Ok(())
}

/// Stands for a JSON value that has been checked.
struct Checked;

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
        Ok(Checked)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Checked, A::Error> {
        while items.next_element::<Checked>()?.is_some() {}
        Ok(Checked)
    }

    fn visit_unit<E>(self) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_str<E>(self, _: &str) -> Result<Checked, E> {
        Ok(Checked)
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
            assert_eq!(check_object(json.as_bytes()), Ok(()), "{json}");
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
            assert!(check_object(json.as_bytes()).is_err(), "{json}");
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
            assert!(check_object(json.as_bytes()).is_err(), "{json}");
        }
    }

    #[test]
    fn numbers_must_be_exact_enough() {
        let check = |number: &str| check_object(format!("{{\"a\": [{number}]}}").as_bytes());
        for good in [
            "0",
            "-0",
            "0.00000000000000000000",
            "999999999999999",
            "-0.000123456789012345",
            "1.23456789012345E+300",
            "1e308",
            "2.3e-308",
            "\"12345678901234567890\"",
            "\"\\\"12345678901234567890\"",
        ] {
            assert_eq!(check(good), Ok(()), "{good}");
        }
        // Zeros at the end count.
        for long in [
            "1234567890123456",
            "1000000000000000",
            "-1.000000000000000",
            "0.30000000000000001",
        ] {
            let reason = check(long).unwrap_err();
            assert!(reason.contains("more than 15 digits"), "{long}: {reason}");
        }
        for extreme in [
            "1e309",
            "-1e500",
            "2e-308",
            "1e-400",
            "1e99999999999999999999",
        ] {
            let reason = check(extreme).unwrap_err();
            assert!(
                reason.contains("too large or too close to zero"),
                "{extreme}: {reason}"
            );
        }
        let zeros = |count| "0".repeat(count);
        for good in ["0e999", "0E-999", "1e+007", &format!("0.{}", zeros(38))] {
            assert_eq!(check(good), Ok(()), "{good}");
        }
        for exponent in ["0e1000", "-0.0E-1000", "1e0007", "0e99999999999999999999"] {
            let reason = check(exponent).unwrap_err();
            assert!(
                reason.contains("exponent of more than 3 digits"),
                "{exponent}: {reason}"
            );
        }
        let (zero, one) = (format!("0.{}", zeros(39)), format!("0.{}1e501", zeros(500)));
        for padded in [zero, one, format!("0e{}", zeros(100_000))] {
            let reason = check(&padded).unwrap_err();
            assert!(reason.contains("more than 40 characters"), "{reason}");
        }
        for malformed in ["01", "1.", ".5", "+1", "1e", "--1", "1-1", "-", "1e5.0"] {
            assert!(check(malformed).is_err(), "{malformed}");
        }
    }

    #[test]
    fn names_that_serde_json_reserves_are_rejected() {
        for json in [
            r#"{"$serde_json::private::Number": "1"}"#,
            r#"{"a": {"$serde_json::private::RawValue" : "1"}}"#,
            r#"{"a": {"\u0024serde_json::private::Number": "1"}}"#,
        ] {
            assert!(check_object(json.as_bytes()).is_err(), "{json}");
        }
        let text = r#"{"a": "$serde_json::private::Number", "$serde_json": 1}"#;
        assert_eq!(check_object(text.as_bytes()), Ok(()));
    }

    #[test]
    fn deep_nesting_is_rejected_without_a_crash() {
        let depth = 1_000_000;
        let json = format!("{{\"a\":{}{}}}", "[".repeat(depth), "]".repeat(depth));
        assert!(check_object(json.as_bytes()).is_err());
    }
}
