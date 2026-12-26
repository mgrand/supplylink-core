//! Checks that a schema cannot be used to exhaust the computer that uses it.
//!
//! The time to check data against a schema must grow only in proportion to the size of the
//! data. A schema can break this in several ways:
//!
//! * It refers to itself without moving on to a smaller part of the data, so checking
//!   never finishes.
//! * It refers to itself in more than one way for the same part of the data, so the work
//!   doubles at each level of nesting.
//! * It is small but expands enormously, because each definition uses the next one more
//!   than once.
//! * It has a long chain of definitions for the same part of the data, which overflows the
//!   stack when the data is deeply nested.
//!
//! To find these, the schema is treated as a graph. Each subschema is a node. It has edges
//! to the subschemas that apply to the same part of the data ("in place"), which come from
//! `anyOf` and `$ref`, and to those that apply to a smaller part ("inner"), which come from
//! `properties`, `additionalProperties` and `items`.

use std::collections::HashMap;

use serde_json::Value;

use crate::Error;

/// The most subschemas that may have to be considered for one part of the data.
const MAX_COST: usize = 10_000;
/// The most subschemas that may be nested for the same part of the data.
const MAX_IN_PLACE_DEPTH: usize = 16;

#[derive(Default)]
struct Node {
    in_place: Vec<usize>,
    inner: Vec<usize>,
}

/// Checks a schema that conforms to the schema for schemas.
pub(crate) fn check(schema: &Value) -> Result<(), Error> {
    let nodes = build_graph(schema)?;
    let groups = Groups::find(&nodes);
    let order = in_place_order(&nodes)?;

    // Count how many ways each node leads, in place, to a node that starts another round
    // of the same recursion.
    let mut recursions = vec![0_usize; nodes.len()];
    let mut depths = vec![1_usize; nodes.len()];
    for &node in &order {
        let deepest = nodes[node].in_place.iter().map(|&n| depths[n]).max();
        depths[node] += deepest.unwrap_or(0);
        if depths[node] > MAX_IN_PLACE_DEPTH {
            return Err(invalid("too many definitions refer to each other"));
        }
        let same_group = |other: &&usize| groups.of[**other] == groups.of[node];
        let own = usize::from(nodes[node].inner.iter().any(|n| same_group(&n)));
        let others = nodes[node].in_place.iter().filter(same_group);
        recursions[node] = others.fold(own, |sum, &n| sum.saturating_add(recursions[n]));
        if recursions[node] > 1 {
            return Err(invalid(
                "it refers to itself in more than one way for the same data",
            ));
        }
    }

    // Later groups are used by earlier ones, so work backward.
    let mut costs = vec![0_usize; groups.members.len()];
    for group in (0..costs.len()).rev() {
        let mut cost = groups.members[group].len();
        for &member in &groups.members[group] {
            for &next in nodes[member].in_place.iter().chain(&nodes[member].inner) {
                if groups.of[next] != group {
                    cost = cost.saturating_add(costs[groups.of[next]]);
                }
            }
        }
        costs[group] = cost;
    }
    if costs[groups.of[0]] > MAX_COST {
        return Err(invalid("it is too complex"));
    }
    Ok(())
}

fn invalid(reason: &str) -> Error {
    Error::InvalidSchema(reason.to_owned())
}

/// Finds the subschemas that are reachable from a schema, which is the first node.
fn build_graph(root: &Value) -> Result<Vec<Node>, Error> {
    let mut found: Vec<&Value> = vec![root];
    let mut index: HashMap<*const Value, usize> = HashMap::from([(root as *const _, 0)]);
    let mut nodes = Vec::new();
    while let Some(&schema) = found.get(nodes.len()) {
        let mut number = |subschema| {
            *index.entry(subschema as *const Value).or_insert_with(|| {
                found.push(subschema);
                found.len() - 1
            })
        };
        let mut node = Node::default();
        if let Some(target) = schema.get("$ref") {
            let target = target
                .as_str()
                .and_then(|t| t.strip_prefix("#/$defs/"))
                .and_then(|name| root.get("$defs")?.get(name))
                .ok_or_else(|| invalid("it refers to a definition that does not exist"))?;
            node.in_place.push(number(target));
        }
        for subschema in schema
            .get("anyOf")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            node.in_place.push(number(subschema));
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        let others = ["additionalProperties", "items"]
            .into_iter()
            .filter_map(|k| schema.get(k));
        for subschema in properties
            .into_iter()
            .flat_map(|p| p.values())
            .chain(others)
        {
            node.inner.push(number(subschema));
        }
        nodes.push(node);
    }
    Ok(nodes)
}

/// Orders nodes so that each comes after all those that it leads to in place.
fn in_place_order(nodes: &[Node]) -> Result<Vec<usize>, Error> {
    let mut users: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    for (user, node) in nodes.iter().enumerate() {
        for &used in &node.in_place {
            users[used].push(user);
        }
    }
    let mut waiting_for: Vec<usize> = nodes.iter().map(|n| n.in_place.len()).collect();
    let mut order: Vec<usize> = (0..nodes.len()).filter(|&n| waiting_for[n] == 0).collect();
    let mut next = 0;
    while let Some(&used) = order.get(next) {
        next += 1;
        for &user in &users[used] {
            waiting_for[user] -= 1;
            if waiting_for[user] == 0 {
                order.push(user);
            }
        }
    }
    if order.len() == nodes.len() {
        Ok(order)
    } else {
        Err(invalid("it refers to itself for the same data"))
    }
}

/// The nodes divided into groups in which every node leads to every other node. Groups
/// are in an order in which each comes before those that it leads to.
struct Groups {
    of: Vec<usize>,
    members: Vec<Vec<usize>>,
}

impl Groups {
    /// Uses Kosaraju's algorithm, without recursion so that it cannot overflow the stack.
    fn find(nodes: &[Node]) -> Self {
        let forward: Vec<Vec<usize>> = nodes
            .iter()
            .map(|n| n.in_place.iter().chain(&n.inner).copied().collect())
            .collect();
        let mut backward = vec![vec![]; nodes.len()];
        for (from, targets) in forward.iter().enumerate() {
            for &to in targets {
                backward[to].push(from);
            }
        }

        let mut finished = Vec::with_capacity(nodes.len());
        let mut seen = vec![false; nodes.len()];
        for start in 0..nodes.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut stack = vec![(start, 0)];
            while let Some((node, edge)) = stack.last_mut() {
                if let Some(&next) = forward[*node].get(*edge) {
                    *edge += 1;
                    if !std::mem::replace(&mut seen[next], true) {
                        stack.push((next, 0));
                    }
                } else {
                    finished.push(*node);
                    stack.pop();
                }
            }
        }

        const NONE: usize = usize::MAX;
        let mut of = vec![NONE; nodes.len()];
        let mut members = Vec::new();
        for &start in finished.iter().rev() {
            if of[start] != NONE {
                continue;
            }
            let group = members.len();
            of[start] = group;
            let mut found = vec![start];
            let mut next = 0;
            while let Some(&node) = found.get(next) {
                next += 1;
                for &from in &backward[node] {
                    if of[from] == NONE {
                        of[from] = group;
                        found.push(from);
                    }
                }
            }
            members.push(found);
        }
        Self { of, members }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_text(schema: &str) -> Result<(), Error> {
        check(&serde_json::from_str(schema).unwrap())
    }

    #[test]
    fn harmless_schemas_are_accepted() {
        for schema in [
            "{}",
            r##"{"properties":{"$ref":{"type":"string"},"anyOf":{}}}"##,
            r##"{"$ref":"#/$defs/a","$defs":{"a":{"type":"string"}}}"##,
            // A tree.
            r##"{"$ref":"#/$defs/tree","$defs":{"tree":{"properties":{
                "left":{"$ref":"#/$defs/tree"},"right":{"$ref":"#/$defs/tree"}}}}}"##,
            // A list that ends with a string.
            r##"{"$ref":"#/$defs/list","$defs":{"list":{"anyOf":[{"type":"string"},
                {"properties":{"next":{"$ref":"#/$defs/list"}}}]}}}"##,
            // Two different trees for the same data.
            r##"{"anyOf":[{"$ref":"#/$defs/a"},{"$ref":"#/$defs/b"}],"$defs":{
                "a":{"items":{"$ref":"#/$defs/a"}},"b":{"items":{"$ref":"#/$defs/b"}}}}"##,
        ] {
            assert_eq!(check_text(schema), Ok(()), "{schema}");
        }
    }

    #[test]
    fn harmful_schemas_are_rejected() {
        for (schema, reason) in [
            (
                r##"{"$ref":"#/$defs/missing"}"##,
                "it refers to a definition that does not exist",
            ),
            (
                r##"{"$ref":"#/$defs/a","$defs":{"a":{"anyOf":[{"$ref":"#/$defs/b"}]},
                    "b":{"$ref":"#/$defs/a"}}}"##,
                "it refers to itself for the same data",
            ),
            (
                r##"{"$ref":"#/$defs/a","$defs":{"a":{"anyOf":[
                    {"properties":{"x":{"$ref":"#/$defs/a"}},"required":["y"]},
                    {"properties":{"x":{"$ref":"#/$defs/a"}}}]}}}"##,
                "it refers to itself in more than one way for the same data",
            ),
        ] {
            assert_eq!(check_text(schema), Err(invalid(reason)));
        }
    }

    /// Makes definitions `d0` to `d<count - 1>`, each of which uses the next.
    fn chain(count: usize, uses_next: impl Fn(&str) -> String, last: &str) -> String {
        let definitions: Vec<String> = (0..count)
            .map(|i| {
                let next = format!(r##"{{"$ref":"#/$defs/d{}"}}"##, i + 1);
                format!(r#""d{i}":{}"#, uses_next(&next))
            })
            .collect();
        format!(
            r##"{{"$ref":"#/$defs/d0","$defs":{{{},"d{count}":{last}}}}}"##,
            definitions.join(",")
        )
    }

    #[test]
    fn schema_that_expands_enormously_is_rejected() {
        let twice = |next: &str| format!(r#"{{"items":{{"anyOf":[{next},{next}]}}}}"#);
        assert_eq!(check_text(&chain(5, twice, "{}")), Ok(()));
        assert_eq!(
            check_text(&chain(60, twice, "{}")),
            Err(invalid("it is too complex"))
        );
    }

    #[test]
    fn long_chain_is_rejected_without_overflowing_the_stack() {
        for count in [MAX_IN_PLACE_DEPTH, 50_000] {
            assert_eq!(
                check_text(&chain(count, str::to_owned, "{}")),
                Err(invalid("too many definitions refer to each other"))
            );
        }
    }

    #[test]
    fn longest_allowed_chain_works_with_deeply_nested_data() {
        let count = MAX_IN_PLACE_DEPTH - 2;
        let schema = chain(count, str::to_owned, r##"{"items":{"$ref":"#/$defs/d0"}}"##);
        assert_eq!(check_text(&schema), Ok(()));
        let validator = jsonschema::validator_for(&serde_json::from_str(&schema).unwrap()).unwrap();
        // This is the deepest nesting that serde_json accepts.
        let data = format!("{}{}", "[".repeat(127), "]".repeat(127));
        let data: Value = serde_json::from_str(&data).unwrap();
        assert!(validator.is_valid(&data));
    }
}
