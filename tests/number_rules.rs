//! Checks that results about numbers do not depend on how the JSON packages read them. CI also
//! runs this with features that make them read numbers exactly.

mod common;

use common::*;
use supply_link_core::{Error, SchemaCheck, SchemaReference};

#[test]
fn numbers_conform_to_the_same_schemas_with_any_features() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let mut node = network.registry().clone();
    for (rule, conforming, others) in [
        (
            r#""maximum":0.3"#,
            ["0.3", "3e-1"],
            ["0.300000000000001", "1e300"],
        ),
        (
            r#""minimum":1e15"#,
            ["1e15", "1.00000000000001e15"],
            ["999999999999999", "-1e300"],
        ),
        (
            r#""const":1.5e200"#,
            ["1.50e200", "15e199"],
            ["1.50000000000001e200", "1.5e199"],
        ),
        (
            r#""enum":[0.1,1]"#,
            ["0.10", "1.0"],
            ["0.100000000000001", "0"],
        ),
        (
            r#""type":"integer""#,
            ["1e300", "2.0"],
            ["1.00000000000001", "0.5"],
        ),
    ] {
        let data = format!(
            r#"{{"name":"cake","version":1,"schema":{{"properties":{{"a":{{{rule}}}}}}}}}"#
        );
        let schema = schema_document("admin@janesbakery", &jane.admin, &data);
        node.add_schema(&schema).unwrap();
        let reference = SchemaReference::Hash(schema.hash());
        let check = |number: &str| {
            let data = format!(r#"{{"a":{number}}}"#);
            let cake = document("admin@janesbakery", &jane.admin, "cake", &reference, &data);
            node.check_document(&cake)
        };
        for number in conforming {
            assert_eq!(check(number), Ok(SchemaCheck::Conforms), "{rule} {number}");
        }
        for number in others {
            let result = check(number);
            assert!(
                matches!(result, Err(Error::SchemaViolation(_))),
                "{rule} {number}"
            );
        }
    }
}
