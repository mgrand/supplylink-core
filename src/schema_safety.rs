//! Checks that a schema cannot be used to exhaust the computer that uses it, and that its
//! limits make sense.
//!
//! The time to check data against a schema must grow only in proportion to the size of the
//! data. A schema can break this in several ways:
//!
//! * It refers to itself without moving on to a smaller part of the data, so checking
//!   never finishes.
//! * It can repeat a recursive definition for some data, and can also apply another
//!   recursive definition, or the same one again, to the same data. Each level of nesting
//!   then multiplies the work.
//! * It is small but expands enormously, because each definition uses the next one more
//!   than once.
//! * It has a long chain of definitions for the same part of the data, which overflows the
//!   stack when the data is deeply nested.
//!
//! To find these, the schema is treated as a graph. Each subschema is a node. It has edges
//! to the subschemas that apply to the same part of the data ("in place"), which come from
//! `anyOf` and `$ref`, and to those that apply to a smaller part ("inner"), which come from
//! `properties`, `additionalProperties` and `items`.
//!
//! Definitions are checked even if nothing uses them, because an approval is permanent and
//! other schemas may be able to use them in the future.
//!
//! The error messages are for the authors of schemas. They name the places in the schema
//! that are involved and say what to change.

use std::collections::HashMap;
use std::fmt;

use serde_json::{Number, Value};

use crate::{Error, RecordType};

/// The most subschemas that may have to be considered for one part of the data.
const MAX_COST: usize = 10_000;
/// The most subschemas that may be nested for the same part of the data.
const MAX_IN_PLACE_DEPTH: usize = 16;

/// The most characters of a schema's own text to put in an error message at one place.
const MAX_QUOTED_LENGTH: usize = 100;

/// Which smaller part of the data an inner subschema applies to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part<'a> {
    /// The field with this name.
    Field(&'a str),
    /// The fields that the subschema's `properties` does not list.
    OtherFields,
    /// The items of an array.
    Items,
}

impl fmt::Display for Part<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Field(name) => write!(f, "the field {}", quote(name)),
            Self::OtherFields => write!(f, "fields covered by \"additionalProperties\""),
            Self::Items => write!(f, "the items of an array"),
        }
    }
}

struct Node<'a> {
    schema: &'a Value,
    /// Where the subschema is: the node that contains it, if any, and the path from there.
    parent: Option<usize>,
    path: String,
    /// Whether this is in `$defs`, so that it must be safe to use on its own.
    is_definition: bool,
    in_place: Vec<usize>,
    inner: Vec<(Part<'a>, usize)>,
}

impl Node<'_> {
    fn targets(&self) -> impl Iterator<Item = usize> {
        let inner = self.inner.iter().map(|(_, target)| *target);
        self.in_place.iter().copied().chain(inner)
    }

    fn lists_field(&self, name: &str) -> bool {
        let properties = self.schema.get("properties");
        properties.is_some_and(|p| p.get(name).is_some())
    }
}

/// Checks a schema that conforms to the schema for schemas.
pub(crate) fn check(schema: &Value) -> Result<(), Error> {
    let nodes = build_graph(schema)?;
    let order = in_place_order(&nodes)?;

    let mut depths = vec![1_usize; nodes.len()];
    for &node in &order {
        let deepest = nodes[node].in_place.iter().map(|&n| depths[n]).max();
        depths[node] += deepest.unwrap_or(0);
        if depths[node] > MAX_IN_PLACE_DEPTH {
            return Err(invalid(format!(
                "{} starts a chain of more than {MAX_IN_PLACE_DEPTH} uses of \"$ref\" and \
                 \"anyOf\" for the same data. Combine some of them",
                location(&nodes, node)
            )));
        }
    }

    // Later groups are used by earlier ones, so work backward.
    let groups = Groups::find(&nodes);
    let mut costs = vec![0_usize; groups.members.len()];
    let mut recursive = vec![false; groups.members.len()];
    for group in (0..costs.len()).rev() {
        let mut cost = groups.members[group].len();
        for &member in &groups.members[group] {
            for next in nodes[member].targets() {
                let next_group = groups.of[next];
                if next_group == group {
                    recursive[group] = true;
                } else {
                    cost = cost.saturating_add(costs[next_group]);
                    recursive[group] |= recursive[next_group];
                }
            }
        }
        costs[group] = cost;
    }
    check_recursion(&nodes, &groups, &recursive)?;
    if let Some(node) = (0..nodes.len()).find(|&n| costs[groups.of[n]] > MAX_COST) {
        return Err(invalid(format!(
            "{} is too complex. When every \"$ref\" is replaced by its definition, there are \
             more than {MAX_COST} parts. Use \"$ref\" to the same definition in fewer places",
            location(&nodes, node)
        )));
    }
    Ok(())
}

/// Checks that when a recursive definition is repeated for some part of the data, nothing
/// else that is recursive applies to the same part.
///
/// There is then only one way to repeat a definition at each level of nesting, and only one
/// level at which it can lead to another recursive definition. `recursive` tells which
/// groups contain or lead to recursion.
fn check_recursion(nodes: &[Node], groups: &Groups, recursive: &[bool]) -> Result<(), Error> {
    // Find the nodes at which data enters a group.
    let mut is_entry: Vec<bool> = nodes.iter().map(|n| n.is_definition).collect();
    is_entry[0] = true;
    for (from, node) in nodes.iter().enumerate() {
        for &(_, to) in &node.inner {
            is_entry[to] = true;
        }
        for &to in &node.in_place {
            is_entry[to] |= groups.of[to] != groups.of[from];
        }
    }

    // The last entry from which each node was reached.
    let mut reached_from = vec![usize::MAX; nodes.len()];
    for entry in (0..nodes.len()).filter(|&n| is_entry[n]) {
        let group = groups.of[entry];
        if !recursive[group] {
            continue;
        }
        // Collect what applies to each part of the same data and leads to recursion.
        let mut uses = Uses::default();
        reached_from[entry] = entry;
        let mut found = vec![entry];
        let mut next = 0;
        while let Some(&node) = found.get(next) {
            next += 1;
            for &(part, to) in &nodes[node].inner {
                if recursive[groups.of[to]] {
                    let repeats = groups.of[node] == group && groups.of[to] == group;
                    uses.add(
                        nodes,
                        Use {
                            node,
                            part,
                            to,
                            repeats,
                        },
                    )?;
                }
            }
            for &to in &nodes[node].in_place {
                if std::mem::replace(&mut reached_from[to], entry) != entry {
                    found.push(to);
                } else if groups.of[to] == group {
                    // Everything in a group leads to a repetition.
                    return Err(invalid(format!(
                        "{} applies {} more than once to the same data, and that definition \
                         refers to itself, so the work would multiply at each level of nesting. \
                         Remove the duplicate from \"anyOf\"",
                        location(nodes, entry),
                        location(nodes, to)
                    )));
                }
            }
        }
    }
    Ok(())
}

/// The application of a subschema that leads to recursion to a smaller part of the data.
#[derive(Clone, Copy)]
struct Use<'a> {
    node: usize,
    part: Part<'a>,
    to: usize,
    /// Whether this repeats the definition that is being checked.
    repeats: bool,
}

/// The uses that apply to the same data.
#[derive(Default)]
struct Uses<'a> {
    items: Vec<Use<'a>>,
    other_fields: Vec<Use<'a>>,
    fields: HashMap<&'a str, Vec<Use<'a>>>,
}

impl<'a> Uses<'a> {
    fn add(&mut self, nodes: &[Node], new: Use<'a>) -> Result<(), Error> {
        let conflict = |old: &&Use| old.repeats || new.repeats;
        let found = match new.part {
            Part::Items => self.items.iter().find(conflict),
            Part::Field(name) => {
                let same_field = self.fields.get(name).into_iter().flatten();
                let mut other = self.other_fields.iter();
                same_field.into_iter().find(conflict).or_else(|| {
                    other.find(|old| conflict(old) && !nodes[old.node].lists_field(name))
                })
            }
            Part::OtherFields => self.other_fields.iter().find(conflict).or_else(|| {
                let fields = self.fields.iter();
                let mut unlisted = fields
                    .filter(|(name, _)| !nodes[new.node].lists_field(name))
                    .flat_map(|(_, uses)| uses);
                unlisted.find(conflict)
            }),
        };
        if let Some(old) = found {
            return Err(ambiguous(nodes, old, &new));
        }
        match new.part {
            Part::Items => self.items.push(new),
            Part::Field(name) => self.fields.entry(name).or_default().push(new),
            Part::OtherFields => self.other_fields.push(new),
        }
        Ok(())
    }
}

fn ambiguous(nodes: &[Node], a: &Use, b: &Use) -> Error {
    // If only one of them names a field, that is the part that both apply to.
    let part = match a.part {
        Part::OtherFields => b.part,
        _ => a.part,
    };
    invalid(format!(
        "{} and {} both apply to {part}, and both lead to definitions that refer to \
         themselves, so the work would multiply at each level of nesting. Use fields with \
         different names for the two kinds of data, or remove one of the alternatives",
        location(nodes, a.to),
        location(nodes, b.to),
    ))
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::InvalidSchema(reason.into())
}

/// Text from a schema in a form that is safe to put in an error message.
pub(crate) fn quote(text: &str) -> String {
    let mut characters = text.chars();
    let start: String = characters.by_ref().take(MAX_QUOTED_LENGTH).collect();
    let rest = if characters.next().is_some() {
        "..."
    } else {
        ""
    };
    format!("{:?}{rest}", start)
}

/// The place of a subschema in the schema, such as `"#/$defs/list/items"`.
fn location(nodes: &[Node], node: usize) -> String {
    let mut steps = vec![];
    let mut next = Some(node);
    while let Some(node) = next {
        steps.push(nodes[node].path.as_str());
        next = nodes[node].parent;
    }
    steps.reverse();
    quote(&steps.concat())
}

/// Finds the subschemas that are reachable from a schema, which is the first node.
fn build_graph<'a>(root: &'a Value) -> Result<Vec<Node<'a>>, Error> {
    fn new_node(schema: &Value, parent: Option<usize>, path: String) -> Node<'_> {
        Node {
            schema,
            parent,
            path,
            is_definition: false,
            in_place: vec![],
            inner: vec![],
        }
    }
    let mut nodes = vec![new_node(root, None, "#".to_owned())];
    let mut index: HashMap<*const Value, usize> = HashMap::from([(root as *const _, 0)]);
    let mut current = 0;
    while current < nodes.len() {
        let schema = nodes[current].schema;
        let mut number = |nodes: &mut Vec<Node<'a>>, schema, parent, path: String| {
            *index.entry(schema as *const Value).or_insert_with(|| {
                nodes.push(new_node(schema, parent, path));
                nodes.len() - 1
            })
        };
        if let Some(target) = schema.get("$ref") {
            let target = target.as_str().unwrap_or_default();
            let Some(name) = target.strip_prefix("#/$defs/") else {
                return Err(invalid(format!(
                    "{} refers to {}. \"$ref\" must have the form \"#/$defs/name\"",
                    location(&nodes, current),
                    quote(target)
                )));
            };
            check_name(&nodes, current, name)?;
            let definition = root.get("$defs").and_then(|d| d.get(name));
            let Some(definition) = definition else {
                return Err(invalid(format!(
                    "{} refers to {}, which does not exist. Add the definition to \"$defs\" at \
                     the top of the schema, or correct the name",
                    location(&nodes, current),
                    quote(target)
                )));
            };
            let to = number(&mut nodes, definition, None, format!("#/$defs/{name}"));
            nodes[current].in_place.push(to);
        }
        let alternatives = schema.get("anyOf").and_then(Value::as_array);
        for (i, subschema) in alternatives.into_iter().flatten().enumerate() {
            let to = number(&mut nodes, subschema, Some(current), format!("/anyOf/{i}"));
            nodes[current].in_place.push(to);
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (name, subschema) in properties.into_iter().flatten() {
            let path = format!("/properties/{name}");
            let to = number(&mut nodes, subschema, Some(current), path);
            nodes[current].inner.push((Part::Field(name), to));
        }
        for (keyword, part) in [
            ("additionalProperties", Part::OtherFields),
            ("items", Part::Items),
        ] {
            if let Some(subschema) = schema.get(keyword) {
                let path = format!("/{keyword}");
                let to = number(&mut nodes, subschema, Some(current), path);
                nodes[current].inner.push((part, to));
            }
        }
        let definitions = schema.get("$defs").and_then(Value::as_object);
        for (name, subschema) in definitions.into_iter().flatten() {
            check_name(&nodes, current, name)?;
            // Only the definitions at the top can be used by `$ref`.
            let (parent, path) = if current == 0 {
                (None, format!("#/$defs/{name}"))
            } else {
                (Some(current), format!("/$defs/{name}"))
            };
            let definition = number(&mut nodes, subschema, parent, path);
            nodes[definition].is_definition = true;
        }
        check_limits(&nodes, current)?;
        current += 1;
    }
    Ok(nodes)
}

/// Checks the name of a definition, which follows the same rule as a record type.
fn check_name(nodes: &[Node], node: usize, name: &str) -> Result<(), Error> {
    name.parse::<RecordType>().map(drop).map_err(|_| {
        invalid(format!(
            "{} has or uses a definition with the name {}. The name of a definition must have \
             at most {} characters, which are lowercase letters (a to z), digits and \"_\", and \
             must start with a letter",
            location(nodes, node),
            quote(name),
            RecordType::MAX_LENGTH
        ))
    })
}

/// Checks that no minimum is larger than its maximum.
fn check_limits(nodes: &[Node], node: usize) -> Result<(), Error> {
    for (minimum, maximum, data) in [
        ("minLength", "maxLength", "text"),
        ("minItems", "maxItems", "array"),
        ("minimum", "maximum", "number"),
    ] {
        let limit = |keyword| nodes[node].schema.get(keyword).and_then(Value::as_number);
        if let (Some(low), Some(high)) = (limit(minimum), limit(maximum))
            && is_larger(low, high)
        {
            return Err(invalid(format!(
                "at {}, \"{minimum}\" is {low} but \"{maximum}\" is {high}, so no {data} can \
                 conform. Correct one of them",
                location(nodes, node)
            )));
        }
    }
    Ok(())
}

fn is_larger(a: &Number, b: &Number) -> bool {
    // This is exact, because of the limits on the numbers in documents.
    matches!((a.as_f64(), b.as_f64()), (Some(a), Some(b)) if a > b)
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
        // Every node that is left leads to another one, so following them finds a cycle.
        let left = |n: &usize| waiting_for[*n] > 0;
        let mut node = (0..nodes.len()).find(left).expect("some are left");
        for _ in 0..nodes.len() {
            let mut targets = nodes[node].in_place.iter().copied();
            node = targets.find(left).expect("it waits for one");
        }
        Err(invalid(format!(
            "{} refers back to itself for the same data, so checking would never finish. A \
             definition may refer to itself only from inside \"properties\", \
             \"additionalProperties\" or \"items\"",
            location(nodes, node)
        )))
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
        let forward: Vec<Vec<usize>> = nodes.iter().map(|n| n.targets().collect()).collect();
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

    /// The message for a schema that must be rejected.
    fn reason(schema: &str) -> String {
        match check_text(schema) {
            Err(Error::InvalidSchema(reason)) => reason,
            other => panic!("{other:?} for {schema}"),
        }
    }

    #[test]
    fn messages_name_the_places_and_the_remedy() {
        assert_eq!(
            reason(r##"{"items":{"$ref":"#/$defs/missing"}}"##),
            "\"#/items\" refers to \"#/$defs/missing\", which does not exist. Add the \
             definition to \"$defs\" at the top of the schema, or correct the name"
        );
        assert_eq!(
            reason(r##"{"$ref":"#/$defs/a","$defs":{"a":{"anyOf":[{"$ref":"#/$defs/a"}]}}}"##),
            "\"#/$defs/a\" refers back to itself for the same data, so checking would never \
             finish. A definition may refer to itself only from inside \"properties\", \
             \"additionalProperties\" or \"items\""
        );
        assert_eq!(
            reason(
                r##"{"$ref":"#/$defs/a","$defs":{"a":{"anyOf":[
                    {"items":{"$ref":"#/$defs/b"}},{"items":{"$ref":"#/$defs/a"}}]},
                    "b":{"items":{"$ref":"#/$defs/b"}}}}"##
            ),
            "\"#/$defs/a/anyOf/0/items\" and \"#/$defs/a/anyOf/1/items\" both apply to the \
             items of an array, and both lead to definitions that refer to themselves, so \
             the work would multiply at each level of nesting. Use fields with different \
             names for the two kinds of data, or remove one of the alternatives"
        );
        assert_eq!(
            reason(
                r##"{"$ref":"#/$defs/a","$defs":{"a":{"anyOf":[{"$ref":"#/$defs/b"},
                    {"$ref":"#/$defs/b"}]},"b":{"items":{"$ref":"#/$defs/a"}}}}"##
            ),
            "\"#/$defs/a\" applies \"#/$defs/b\" more than once to the same data, and that \
             definition refers to itself, so the work would multiply at each level of \
             nesting. Remove the duplicate from \"anyOf\""
        );
    }

    #[test]
    fn text_from_a_schema_is_limited_in_messages() {
        let target = format!("#/$defs/\n{}", "x".repeat(50_000));
        let schema = serde_json::json!({ "$ref": target });
        let message = check(&schema).unwrap_err().to_string();
        assert!(message.len() < 500);
        assert!(!message.contains('\n'));
    }

    /// Makes a recursive definition `a` that has the given alternatives, and a recursive
    /// definition `b`.
    fn two_recursive_definitions(alternatives: &str) -> String {
        format!(
            r##"{{"$ref":"#/$defs/a","$defs":{{"a":{{"anyOf":[{alternatives}]}},
                "b":{{"items":{{"$ref":"#/$defs/b"}}}}}}}}"##
        )
    }

    #[test]
    fn recursion_must_be_unambiguous_for_each_part_of_the_data() {
        const A: &str = r##"{"$ref":"#/$defs/a"}"##;
        const B: &str = r##"{"$ref":"#/$defs/b"}"##;
        for (alternatives, part) in [
            (
                format!(r#"{{"properties":{{"x":{A}}}}},{{"properties":{{"x":{B}}}}}"#),
                "the field \"x\"",
            ),
            (
                format!(r#"{{"properties":{{"x":{A}}}}},{{"properties":{{"x":{A}}}}}"#),
                "the field \"x\"",
            ),
            (
                format!(r#"{{"properties":{{"x":{A}}}}},{{"additionalProperties":{B}}}"#),
                "the field \"x\"",
            ),
            (
                format!(r#"{{"additionalProperties":{A}}},{{"properties":{{"x":{B}}}}}"#),
                "the field \"x\"",
            ),
            (
                format!(r#"{{"additionalProperties":{B}}},{{"additionalProperties":{A}}}"#),
                "fields covered by \"additionalProperties\"",
            ),
            // The other recursive definition applies in place, and not from the start.
            (format!(r#"{{"items":{A}}},{B}"#), "the items of an array"),
            (
                format!(r#"{{"items":{A}}},{{"items":{{"properties":{{"y":{B}}}}}}}"#),
                "the items of an array",
            ),
        ] {
            let message = reason(&two_recursive_definitions(&alternatives));
            assert!(message.contains(part), "{alternatives}: {message}");
        }
        for alternatives in [
            // Sections that contain sections and lists, in different fields.
            format!(r#"{{"properties":{{"sections":{A},"list":{B}}}}}"#),
            format!(r#"{{"properties":{{"x":{A}}}}},{{"properties":{{"y":{B}}}}}"#),
            format!(r#"{{"properties":{{"x":{A}}}}},{{"properties":{{"y":{A}}}}}"#),
            format!(r#"{{"properties":{{"x":{A}}},"additionalProperties":{B}}}"#),
            format!(
                r#"{{"properties":{{"x":{A}}}}},
                   {{"properties":{{"x":{{}}}},"additionalProperties":{B}}}"#
            ),
            format!(r#"{{"properties":{{"x":{A}}}}},{{"items":{B}}}"#),
            format!(r#"{{"items":{A}}},{{"items":{{"type":"string"}}}}"#),
        ] {
            let schema = two_recursive_definitions(&alternatives);
            assert_eq!(check_text(&schema), Ok(()), "{schema}");
        }
    }

    #[test]
    fn chain_of_recursive_definitions_is_rejected() {
        let definition = |i: usize| {
            format!(
                r##""d{i}":{{"anyOf":[{{"type":"array","items":{{"$ref":"#/$defs/d{}"}}}},
                    {{"type":"array","items":{{"$ref":"#/$defs/d{i}"}}}}]}}"##,
                i + 1
            )
        };
        let definitions: Vec<String> = (0..19).map(definition).collect();
        let last = r##""d19":{"items":{"$ref":"#/$defs/d19"}}"##;
        let schema = format!(
            r##"{{"$ref":"#/$defs/d0","$defs":{{{},{last}}}}}"##,
            definitions.join(",")
        );
        assert!(reason(&schema).contains("both apply to the items of an array"));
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
            Err(invalid(
                "\"#\" is too complex. When every \"$ref\" is replaced by its definition, there \
                 are more than 10000 parts. Use \"$ref\" to the same definition in fewer \
                 places"
            ))
        );
    }

    #[test]
    fn long_chain_is_rejected_without_overflowing_the_stack() {
        for count in [MAX_IN_PLACE_DEPTH, 50_000] {
            let message = reason(&chain(count, str::to_owned, "{}"));
            assert!(message.contains("starts a chain of more than 16 uses"));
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
