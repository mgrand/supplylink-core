//! Calculates the size of a pattern in a schema.
//!
//! The size limits the memory that a pattern needs. It is calculated from the text of the
//! pattern alone, and not measured, because all nodes must agree about whether a schema is
//! acceptable even if they use different versions of the pattern engine. Changing anything
//! here would change which schemas are acceptable.
//!
//! The numbers are roughly the bytes that the pattern engine needs.

use regex_syntax::ast::parse::ParserBuilder;
use regex_syntax::ast::{
    Ast, ClassBracketed, ClassPerl, ClassPerlKind, ClassSet, ClassSetItem, GroupKind,
    RepetitionKind, RepetitionRange,
};

/// The most groups and repetitions that may be nested.
const MAX_NESTING: u32 = 50;
/// The size of one step in matching, such as one byte of a character.
const STEP: u64 = 32;
/// The size of a range or class that contains characters outside ASCII. It takes many steps,
/// because such characters have several bytes.
const WIDE_CLASS: u64 = 48 * STEP;
/// The size of a class of characters that is defined by Unicode, such as `\p{L}`.
const UNICODE_CLASS: u64 = 40 * 1024;

/// The size of a pattern, or `None` if it is not a supported regular expression.
pub(crate) fn pattern_size(pattern: &str) -> Option<u64> {
    let mut parser = ParserBuilder::new().nest_limit(MAX_NESTING).build();
    size(&parser.parse(pattern).ok()?)
}

fn size(ast: &Ast) -> Option<u64> {
    Some(match ast {
        Ast::Empty(_) => STEP,
        Ast::Assertion(_) => 8 * STEP,
        // JSON Schema does not have these.
        Ast::Flags(_) => return None,
        Ast::Literal(literal) => STEP * literal.c.len_utf8() as u64,
        Ast::Dot(_) => WIDE_CLASS,
        Ast::ClassPerl(class) => perl_size(class),
        Ast::ClassUnicode(_) => UNICODE_CLASS,
        Ast::ClassBracketed(class) => bracketed_size(class),
        Ast::Repetition(repetition) => {
            let copies = match &repetition.op.kind {
                RepetitionKind::Range(RepetitionRange::Exactly(n)) => *n,
                RepetitionKind::Range(RepetitionRange::AtLeast(n)) => n.saturating_add(1),
                RepetitionKind::Range(RepetitionRange::Bounded(_, n)) => *n,
                _ => 1,
            };
            let each = size(&repetition.ast)?.saturating_add(STEP);
            each.saturating_mul(u64::from(copies.max(1)))
        }
        Ast::Group(group) => {
            if let GroupKind::NonCapturing(flags) = &group.kind
                && !flags.items.is_empty()
            {
                return None;
            }
            size(&group.ast)?.saturating_add(2 * STEP)
        }
        Ast::Alternation(alternation) => sum(&alternation.asts)?,
        Ast::Concat(concat) => sum(&concat.asts)?,
    })
}

fn sum(parts: &[Ast]) -> Option<u64> {
    parts.iter().try_fold(STEP, |total, part| {
        Some(total.saturating_add(size(part)?).saturating_add(STEP))
    })
}

/// `\d` and `\w` contain only ASCII characters. `\s` and the opposites of all three do not.
fn perl_size(class: &ClassPerl) -> u64 {
    if class.negated || class.kind == ClassPerlKind::Space {
        WIDE_CLASS
    } else {
        8 * STEP
    }
}

fn bracketed_size(class: &ClassBracketed) -> u64 {
    let base = if class.negated { WIDE_CLASS } else { STEP };
    set_size(&class.kind).saturating_add(base)
}

fn set_size(set: &ClassSet) -> u64 {
    match set {
        ClassSet::Item(item) => item_size(item),
        ClassSet::BinaryOp(op) => set_size(&op.lhs).saturating_add(set_size(&op.rhs)),
    }
}

fn item_size(item: &ClassSetItem) -> u64 {
    match item {
        ClassSetItem::Empty(_) => 0,
        ClassSetItem::Literal(literal) => STEP * literal.c.len_utf8() as u64,
        ClassSetItem::Range(range) if range.end.c.is_ascii() => STEP,
        ClassSetItem::Range(_) | ClassSetItem::Ascii(_) => WIDE_CLASS,
        ClassSetItem::Perl(class) => perl_size(class),
        ClassSetItem::Unicode(_) => UNICODE_CLASS,
        ClassSetItem::Bracketed(class) => bracketed_size(class),
        ClassSetItem::Union(union) => union
            .items
            .iter()
            .fold(0, |total, item| total.saturating_add(item_size(item))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These values are fixed. A change to any of them would make nodes disagree.
    #[test]
    fn sizes_do_not_change() {
        for (pattern, size) in [
            ("", 32),
            ("a", 32),
            ("é", 64),
            (".", 1536),
            (r"\d", 256),
            (r"\S", 1536),
            ("[a-z]", 64),
            ("[^a-z]", 1568),
            (r"\p{L}", 40_960),
            ("a?", 64),
            ("a{3}", 192),
            ("a{3,}", 256),
            ("a{3,5}", 320),
            ("(a|bc)", 352),
            ("^sha-384:[0-9a-f]{96}$", 13_440),
            (r"^\p{L}+( \p{L}+)*$", 82_880),
        ] {
            assert_eq!(pattern_size(pattern), Some(size), "{pattern}");
        }
    }

    #[test]
    fn enormous_repetitions_do_not_overflow() {
        let pattern = "(((((a{4000000000}){4000000000}){4000000000}){9}){9}){9}";
        assert_eq!(pattern_size(pattern), Some(u64::MAX));
    }

    #[test]
    fn unsupported_patterns_have_no_size() {
        let nested = |depth| "(".repeat(depth) + "a" + &")".repeat(depth);
        assert!(pattern_size(&nested(40)).is_some());
        for pattern in ["(", "(?=a)", r"(a)\1", "(?i)a", "(?i:a)", &nested(60)] {
            assert_eq!(pattern_size(pattern), None, "{pattern}");
        }
    }
}
