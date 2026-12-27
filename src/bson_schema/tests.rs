use bson::oid::ObjectId;
use bson::spec::BinarySubtype;
use bson::{Binary, Bson, DateTime, Document, Regex, Timestamp, doc};
use serde_json::json;

use super::*;
use crate::schema_safety;

fn schema(text: &str) -> Result<BsonSchema, Error> {
    BsonSchema::new(&serde_json::from_str(text).unwrap())
}

fn check_document(rule: &str, data: &Document) -> Result<(), Error> {
    schema(rule).unwrap().check(&data.to_vec().unwrap())
}

/// Checks a value of the field `a` against a schema for it.
fn check(rule: &str, value: impl Into<Bson>) -> Result<(), Error> {
    let rule = format!(r#"{{"properties":{{"a":{rule}}}}}"#);
    check_document(&rule, &doc! { "a": value.into() })
}

fn message(result: Result<(), Error>) -> String {
    match result {
        Err(Error::SchemaViolation(message)) => message,
        other => panic!("{other:?}"),
    }
}

fn decimal(text: &str) -> Bson {
    Bson::Decimal128(text.parse().unwrap())
}

/// A value of each type, with the name of the type.
fn every_type() -> [(&'static str, Bson); 14] {
    let binary = Binary {
        subtype: BinarySubtype::Generic,
        bytes: vec![1],
    };
    let regex = Regex {
        pattern: "a".try_into().unwrap(),
        options: "".try_into().unwrap(),
    };
    let timestamp = Timestamp {
        time: 1,
        increment: 1,
    };
    [
        ("double", 1.0.into()),
        ("string", "1".into()),
        ("object", doc! {}.into()),
        ("array", Bson::Array(vec![])),
        ("binData", Bson::Binary(binary)),
        ("objectId", ObjectId::from_bytes([1; 12]).into()),
        ("bool", true.into()),
        ("date", DateTime::from_millis(1).into()),
        ("null", Bson::Null),
        ("regex", Bson::RegularExpression(regex)),
        ("int", 1_i32.into()),
        ("timestamp", Bson::Timestamp(timestamp)),
        ("long", 1_i64.into()),
        ("decimal", decimal("1")),
    ]
}

#[test]
fn types_match_exactly() {
    for (name, _) in every_type() {
        for (other, value) in every_type() {
            let result = check(&format!(r#"{{"bsonType":"{name}"}}"#), value.clone());
            assert_eq!(result.is_ok(), name == other, "{name} {other}");
            let result = check(&format!(r#"{{"bsonType":["{name}","null"]}}"#), value);
            assert_eq!(result.is_ok(), name == other || other == "null");
        }
    }
    assert_eq!(
        message(check(r#"{"bsonType":["long","int","decimal"]}"#, "1")),
        r#"at "/a": the type of the value is string, but must be int, long or decimal"#
    );
}

#[test]
fn numbers_of_all_types_are_compared_by_value() {
    let five = [5_i32.into(), 5_i64.into(), 5.0.into()];
    let five = five.into_iter().chain(["5", "5.00", "0.5E1"].map(decimal));
    for value in five {
        for (rule, conforms) in [
            (r#"{"const":5}"#, true),
            (r#"{"const":5.0}"#, true),
            (r#"{"const":-5}"#, false),
            (r#"{"const":"5"}"#, false),
            (r#"{"enum":["5",5e0]}"#, true),
            (r#"{"enum":[4,6]}"#, false),
            (r#"{"minimum":5,"maximum":5}"#, true),
            (r#"{"minimum":-6,"maximum":5.00000000000001}"#, true),
            (r#"{"minimum":5.00000000000001}"#, false),
            (r#"{"maximum":4.99999999999999}"#, false),
            (r#"{"maximum":-5}"#, false),
        ] {
            assert_eq!(
                check(rule, value.clone()).is_ok(),
                conforms,
                "{rule} {value}"
            );
        }
    }
    for zero in [0_i32.into(), 0.0.into(), (-0.0).into(), decimal("-0E3")] {
        for rule in [
            r#"{"const":0}"#,
            r#"{"const":-0.0,"minimum":0,"maximum":0}"#,
        ] {
            assert_eq!(check(rule, zero.clone()), Ok(()), "{rule} {zero}");
        }
    }
}

#[test]
fn large_numbers_are_not_rounded() {
    // A `double` cannot tell these apart from 1e18.
    for (value, order) in [
        (Bson::from(10_i64.pow(18) - 1), Ordering::Less),
        (10_i64.pow(18).into(), Ordering::Equal),
        ((10_i64.pow(18) + 1).into(), Ordering::Greater),
        (decimal("999999999999999999.9999999999"), Ordering::Less),
        (decimal("1E+18"), Ordering::Equal),
        (
            decimal("1000000000000000000.000000000000001"),
            Ordering::Greater,
        ),
        (
            decimal("9.999999999999999999999999999999999E+6144"),
            Ordering::Greater,
        ),
        (decimal("-1E+6144"), Ordering::Less),
        (decimal("1E-6176"), Ordering::Less),
    ] {
        let conforms = |rule| check(rule, value.clone()).is_ok();
        assert_eq!(conforms(r#"{"minimum":1e18}"#), order.is_ge(), "{value}");
        assert_eq!(conforms(r#"{"maximum":1e18}"#), order.is_le(), "{value}");
        assert_eq!(conforms(r#"{"const":1e18}"#), order.is_eq(), "{value}");
    }
    assert!(check(r#"{"maximum":0}"#, decimal("1E-6176")).is_err());
    assert_eq!(check(r#"{"minimum":-1e300}"#, i64::MIN), Ok(()));
}

#[test]
fn limits_are_rounded_only_for_doubles() {
    // The `double` nearest to 0.1 is slightly larger than 0.1, and the one nearest to 0.3 is
    // slightly smaller than 0.3.
    for number in ["0.1", "0.3", "1e300", "0.000123456789012345"] {
        let rule = format!(r#"{{"minimum":{number},"maximum":{number},"const":{number}}}"#);
        assert_eq!(check(&rule, number.parse::<f64>().unwrap()), Ok(()));
        assert_eq!(check(&rule, decimal(number)), Ok(()));
    }
    let larger = decimal("0.1000000000000000055511151231257827");
    assert!(check(r#"{"maximum":0.1}"#, larger).is_err());
    assert!(check(r#"{"maximum":0.3}"#, 0.1 + 0.2).is_err());
}

#[test]
fn nan_conforms_to_no_limit_and_infinity_is_beyond_all() {
    for nan in [f64::NAN.into(), decimal("NaN")] {
        for rule in [
            r#"{"minimum":-1e300}"#,
            r#"{"maximum":1e300}"#,
            r#"{"const":0}"#,
            r#"{"enum":[0,1]}"#,
        ] {
            assert!(check(rule, nan.clone()).is_err(), "{rule} {nan}");
        }
        assert_eq!(check(r#"{"bsonType":["double","decimal"]}"#, nan), Ok(()));
    }
    for (value, is_high) in [
        (f64::INFINITY.into(), true),
        (f64::NEG_INFINITY.into(), false),
        (decimal("Infinity"), true),
        (decimal("-Infinity"), false),
    ] {
        let high = check(r#"{"minimum":1e300}"#, value.clone());
        assert_eq!(high.is_ok(), is_high);
        assert_eq!(check(r#"{"maximum":-1e300}"#, value).is_ok(), !is_high);
    }
}

#[test]
fn decimals_with_too_many_digits_are_zero() {
    let from_bits = |bits: u128| Bson::Decimal128(Decimal128::from_bytes(bits.to_le_bytes()));
    let one = 6176_u128 << 113 | 1;
    assert_eq!(check(r#"{"const":1}"#, from_bits(one)), Ok(()));
    let largest = 10_u128.pow(34) - 1;
    assert!(check(r#"{"const":0}"#, from_bits(6176 << 113 | largest)).is_err());
    for bits in [
        6176 << 113 | (largest + 1),
        // The other form, which has two more digits in binary.
        0b11 << 125 | 6176 << 111 | 1,
        1 << 127 | 0b11 << 125 | 1,
    ] {
        assert_eq!(check(r#"{"const":0}"#, from_bits(bits)), Ok(()));
    }
    // No value causes a crash.
    let schema = schema(r#"{"properties":{"a":{"minimum":1}}}"#).unwrap();
    for high in 0..=u16::MAX {
        for low in [0, 1, u128::MAX >> 16] {
            let data = doc! { "a": from_bits(u128::from(high) << 112 | low) };
            let _ = schema.check(&data.to_vec().unwrap());
        }
    }
}

#[test]
fn numbers_are_described_exactly() {
    for (text, expected) in [
        ("0", "0"),
        ("-0.0", "0"),
        ("5.00", "5"),
        ("-1200", "-1200"),
        ("12.5", "12.5"),
        ("0.001", "0.001"),
        ("0.00000001", "1e-8"),
        ("9223372036854775807", "9223372036854775807"),
        ("1.5e+300", "15e299"),
        ("-1E-300", "-1e-300"),
    ] {
        assert_eq!(Decimal::parse(text).unwrap().to_string(), expected);
    }
    for text in ["a", "1.2.3", "1e", "1e99999999999", &"9".repeat(40)] {
        assert_eq!(Decimal::parse(text), None, "{text}");
    }
    assert_eq!(
        message(check(r#"{"maximum":1e18}"#, i64::MAX)),
        r#"at "/a": 9223372036854775807 is not at most the maximum, which is 1000000000000000000"#
    );
    assert!(message(check(r#"{"minimum":1.5}"#, f64::NAN)).contains("NaN is not at least"));
}

#[test]
fn fixed_objects_ignore_field_order_and_arrays_do_not() {
    let rule = r#"{"const":{"x":1,"y":[true,null,"z"]}}"#;
    let list = |items: &[Bson]| Bson::Array(items.to_vec());
    let y = [true.into(), Bson::Null, "z".into()];
    for (value, conforms) in [
        (doc! { "x": 1, "y": list(&y) }, true),
        (doc! { "y": list(&y), "x": 1.0 }, true),
        (doc! { "x": 1 }, false),
        (doc! { "x": 1, "y": list(&y), "z": 1 }, false),
        (doc! { "x": 1, "y": list(&y[..2]) }, false),
        (
            doc! { "x": 1, "y": list(&[&y[..], &y[..1]].concat()) },
            false,
        ),
        (
            doc! { "x": 1, "y": list(&[y[1].clone(), y[0].clone(), y[2].clone()]) },
            false,
        ),
    ] {
        assert_eq!(check(rule, value.clone()).is_ok(), conforms, "{value}");
    }
    let values = every_type();
    for (name, value) in &values {
        let equals_text = check(r#"{"const":"1"}"#, value.clone()).is_ok();
        assert_eq!(equals_text, *name == "string");
        assert_eq!(
            check(r#"{"const":null}"#, value.clone()).is_ok(),
            *name == "null"
        );
    }
}

#[test]
fn keywords_ignore_values_of_other_types() {
    let rules = r#"{"minLength":5,"pattern":"^b","minimum":5,"minItems":5,"required":["b"]}"#;
    for (name, value) in every_type() {
        let applies = [
            "double", "string", "object", "array", "int", "long", "decimal",
        ];
        assert_eq!(
            check(rules, value).is_err(),
            applies.contains(&name),
            "{name}"
        );
    }
}

#[test]
fn violations_state_the_place_and_reason() {
    let rule = r##"{"required":["list"],"additionalProperties":false,"properties":{
        "list":{"minItems":1,"maxItems":2.0,"items":{"$ref":"#/$defs/item"}},
        "a/b":{"anyOf":[{"bsonType":"int"},{"bsonType":"string","maxLength":1}]},
        "text":{"minLength":2,"pattern":"^[a-z]+$"}},
        "$defs":{"item":{"required":["x","y"],"additionalProperties":{"enum":[1]}}}}"##;
    let item = doc! { "x": 1, "y": 1 };
    let good = doc! { "list": [item.clone()], "a/b": "é", "text": "ab" };
    assert_eq!(check_document(rule, &good), Ok(()));
    for (field, value, expected) in [
        (
            "other",
            Bson::Null,
            r#"at the top level: the field "other" is not allowed"#,
        ),
        (
            "a/b",
            "ab".into(),
            r#"at "/a~1b": the value does not conform to any"#,
        ),
        (
            "text",
            "a".into(),
            r#"at "/text": "a" is shorter than 2 characters"#,
        ),
        ("text", "a1".into(), r#"at "/text": "a1" does not match "#),
        (
            "list",
            Bson::Array(vec![]),
            r#"at "/list": the array has 0 items, but must"#,
        ),
        (
            "list",
            vec![item.clone(); 3].into(),
            r#"at "/list": the array has 3 items, but may have at most 2"#,
        ),
        (
            "list",
            vec![item.clone(), doc! { "x": 1 }].into(),
            r#"at "/list/1": the required field "y" is missing"#,
        ),
        (
            "list",
            vec![doc! { "x": 1, "y": 2 }].into(),
            r#"at "/list/0/y": the value is not one of those that "enum" allows"#,
        ),
    ] {
        let mut data = good.clone();
        data.insert(field, value);
        let message = message(check_document(rule, &data));
        assert!(message.starts_with(expected), "{message}");
    }
    let missing = message(check_document(rule, &doc! {}));
    assert_eq!(
        missing,
        r#"at the top level: the required field "list" is missing"#
    );
    let long = message(check(r#"{"maxLength":1}"#, "é".repeat(5_000)));
    assert!(long.chars().count() < 600 && long.ends_with("..."));
}

#[test]
fn rules_without_effect_are_mistakes() {
    for (rule, expected) in [
        (
            r#"{"properties":{"made":{"bsonType":"date","minimum":5}}}"#,
            r##"at "#/properties/made", "minimum" has no effect, because it applies only to the type double, int, long or decimal, but "bsonType" allows only date"##,
        ),
        (
            r#"{"$defs":{"unused":{"bsonType":["int","long"],"pattern":"a"}}}"#,
            r##"at "#/$defs/unused", "pattern" has no effect"##,
        ),
        (
            r#"{"items":{"$defs":{"a":{"bsonType":"binData","maxLength":5}}}}"#,
            r##"at "#/items/$defs/a", "maxLength" has no effect"##,
        ),
        (
            r#"{"anyOf":[{},{"bsonType":"array","required":["a"]}]}"#,
            r##"at "#/anyOf/1", "required" has no effect"##,
        ),
        (
            r#"{"bsonType":"date","const":"2026-12-27"}"#,
            r##"at "#", "const" has a value that no data can equal, because the value has the type string"##,
        ),
        (
            r#"{"bsonType":["int","string"],"enum":[1,"a",null]}"#,
            r##"at "#", "enum" has a value that no data can equal, because the value has the type null"##,
        ),
        (
            r#"{"additionalProperties":{"const":[{"$date":1}]}}"#,
            r##"at "#/additionalProperties", a value in "const" has the field "$date""##,
        ),
    ] {
        let error = schema(rule).err().unwrap().to_string();
        assert!(error.contains(expected), "{error}");
    }
    for rule in [
        r#"{"bsonType":["date","int"],"minimum":5}"#,
        r#"{"minimum":5,"minLength":5}"#,
        r#"{"bsonType":["decimal","null"],"enum":[1,null]}"#,
        r#"{"properties":{"$date":{"const":"$date"}}}"#,
    ] {
        assert!(schema(rule).is_ok(), "{rule}");
    }
}

/// Threads on phones can have small stacks.
#[test]
fn deeply_nested_data_needs_little_stack() {
    const STACK_SIZE: usize = 128 * 1024;

    // The longest chains of rules for the same value that a schema may have.
    let last = json!({ "additionalProperties": { "$ref": "#/$defs/d0" } });
    let mut references = Map::from_iter([("d13".to_owned(), last.clone())]);
    let mut alternatives = last;
    for i in 0..13 {
        let next = json!({ "$ref": format!("#/$defs/d{}", i + 1) });
        references.insert(format!("d{i}"), next);
        alternatives = json!({ "anyOf": [{ "bsonType": "null" }, alternatives] });
    }
    let alternatives = Map::from_iter([("d0".to_owned(), alternatives)]);

    let mut data = doc! {};
    for _ in 1..128 {
        data = doc! { "a": data };
    }
    let data = data.to_vec().unwrap();
    assert_eq!(crate::strict_bson::check_document(&data), Ok(()));
    for definitions in [references, alternatives] {
        let schema = json!({ "$ref": "#/$defs/d0", "$defs": definitions });
        assert_eq!(schema_safety::check(&schema), Ok(()));
        let schema = BsonSchema::new(&schema).unwrap();
        let data = data.clone();
        let thread = std::thread::Builder::new().stack_size(STACK_SIZE);
        let result = thread.spawn(move || schema.check(&data)).unwrap().join();
        assert_eq!(result.unwrap(), Ok(()));
    }
}

#[test]
fn alternatives_are_tried_until_one_conforms() {
    let rule = r#"{"anyOf":[
        {"properties":{"b":{"anyOf":[{"const":1},{"const":2}]}},"required":["b","c"]},
        {"properties":{"b":{"items":{"anyOf":[{"bsonType":"int"},{"minLength":2}]}}}},
        {"bsonType":"null"}],
        "properties":{"b":{"bsonType":["int","array"]}},"required":["b"]}"#;
    for (value, expected) in [
        (doc! { "b": 2, "c": 1 }, ""),
        (doc! { "b": [1, "ab"] }, ""),
        // The second alternative applies only to arrays.
        (doc! { "b": 3 }, ""),
        (
            doc! { "b": [1, "a"], "c": 1 },
            r#"at "/a": the value does not conform to any"#,
        ),
        // An alternative conforms, but the rest of the rule does not.
        (
            doc! { "b": "x" },
            r#"at "/a/b": the type of the value is string"#,
        ),
        (doc! {}, r#"at "/a": the required field "b" is missing"#),
    ] {
        let result = check(rule, value.clone());
        if expected.is_empty() {
            assert_eq!(result, Ok(()), "{value}");
        } else {
            let message = message(result);
            assert!(message.starts_with(expected), "{value} {message}");
        }
    }
}

/// Produces the same sequence of numbers every time.
struct Generator(u64);

impl Generator {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.0 >> 33).unwrap() % limit
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }

    fn number(&mut self) -> Value {
        let numbers = ["-1", "0", "0.1", "0.5", "1", "1.0", "2", "3", "1e20"];
        serde_json::from_str(self.pick(&numbers)).unwrap()
    }

    fn value(&mut self, depth: usize) -> Value {
        match self.below(if depth == 0 { 5 } else { 9 }) {
            0 => Value::Null,
            1 => json!(self.below(2) == 0),
            2 | 3 => self.number(),
            4 => json!(self.pick(&["", "a", "b", "ab", "é", "aaa"])),
            5 | 6 => (0..self.below(4)).map(|_| self.value(depth - 1)).collect(),
            _ => self.object(depth),
        }
    }

    fn object(&mut self, depth: usize) -> Value {
        let mut fields = Map::new();
        for name in ["a", "b", "c"] {
            if self.below(3) > 0 {
                fields.insert(name.to_owned(), self.value(depth - 1));
            }
        }
        Value::Object(fields)
    }

    /// Creates a schema for JSON and the same schema for BSON.
    fn schemas(&mut self, depth: usize) -> (Value, Value) {
        let (mut for_json, mut for_bson) = (Map::new(), Map::new());
        let mut add = |keyword: &str, json: Value, bson: Value| {
            for_json.insert(keyword.to_owned(), json);
            for_bson.insert(keyword.to_owned(), bson);
        };
        for _ in 0..=self.below(2) {
            let same = match self.below(if depth == 0 { 7 } else { 12 }) {
                0 => ("const", self.value(1)),
                1 => ("enum", json!([self.value(1), self.value(0), self.value(0)])),
                2 => ("minimum", self.number()),
                3 => ("maximum", self.number()),
                4 => ("minLength", json!(self.below(3))),
                5 => ("maxLength", json!(self.below(3))),
                6 => ("pattern", json!(self.pick(&["^a", "b$", "^\\w$", "a{2}"]))),
                7 => ("minItems", json!(self.below(3))),
                8 => ("required", json!([self.pick(&["a", "b"]), "c"])),
                9 => {
                    let (a, b) = (self.schemas(depth - 1), self.schemas(depth - 1));
                    add("anyOf", json!([a.0, b.0]), json!([a.1, b.1]));
                    continue;
                }
                10 => {
                    let (json, bson) = self.schemas(depth - 1);
                    add("items", json, bson);
                    continue;
                }
                _ => {
                    let (a, b) = (self.schemas(depth - 1), self.schemas(depth - 1));
                    add("properties", json!({ "a": a.0 }), json!({ "a": a.1 }));
                    if self.below(2) == 0 {
                        add("additionalProperties", false.into(), false.into());
                    } else {
                        add("additionalProperties", b.0, b.1);
                    }
                    continue;
                }
            };
            add(same.0, same.1.clone(), same.1);
        }
        (Value::Object(for_json), Value::Object(for_bson))
    }

    /// Converts JSON to BSON, with any type of number that can represent the value.
    fn bson(&mut self, value: &Value) -> Bson {
        match value {
            Value::Null => Bson::Null,
            Value::Bool(value) => (*value).into(),
            Value::String(text) => text.as_str().into(),
            Value::Number(number) => {
                let double = number.as_f64().unwrap();
                #[expect(clippy::cast_possible_truncation)]
                let integer = double as i32;
                let is_integer = f64::from(integer).total_cmp(&double).is_eq();
                match self.below(4) {
                    0 if is_integer => integer.into(),
                    1 if is_integer => i64::from(integer).into(),
                    2 => double.into(),
                    _ => decimal(&number.to_string()),
                }
            }
            Value::Array(items) => {
                let items: Vec<Bson> = items.iter().map(|item| self.bson(item)).collect();
                items.into()
            }
            Value::Object(fields) => {
                let fields = fields.iter().map(|(k, v)| (k.clone(), self.bson(v)));
                fields.collect::<Document>().into()
            }
        }
    }
}

#[test]
fn results_are_the_same_as_for_json() {
    let mut generator = Generator(1);
    let mut conforming = 0;
    let mut others = 0;
    for _ in 0..3_000 {
        let (for_json, for_bson) = generator.schemas(2);
        let json_schema = compile(&for_json).unwrap();
        let bson_schema = BsonSchema::new(&for_bson).unwrap();
        for _ in 0..10 {
            let data = generator.object(3);
            let Bson::Document(bson) = generator.bson(&data) else {
                unreachable!();
            };
            let expected = json_schema.is_valid(&data);
            let result = bson_schema.check(&bson.to_vec().unwrap());
            assert_eq!(
                result.is_ok(),
                expected,
                "{for_json}\n{data}\n{bson}\n{result:?}"
            );
            *(if expected {
                &mut conforming
            } else {
                &mut others
            }) += 1;
        }
    }
    // The test is only meaningful if both results are common.
    assert!(
        conforming > 3_000 && others > 3_000,
        "{conforming} {others}"
    );
}
