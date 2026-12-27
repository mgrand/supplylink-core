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
    Ast, ClassBracketed, ClassPerl, ClassPerlKind, ClassSet, ClassSetItem, ClassUnicode,
    ClassUnicodeKind, GroupKind, RepetitionKind, RepetitionRange,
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

/// The general categories of Unicode characters that a pattern can use, such as `L` for
/// letters. Other properties are not supported, because later versions of Unicode add new ones,
/// which only some nodes would know. `C` (other) is left out because most of its characters
/// have no meaning yet.
#[rustfmt::skip]
const CATEGORIES: [&str; 31] = [
    "L", "Lu", "Ll", "Lt", "Lm", "Lo", // Letters
    "M", "Mn", "Mc", "Me", // Marks
    "N", "Nd", "Nl", "No", // Numbers
    "P", "Pc", "Pd", "Ps", "Pe", "Pi", "Pf", "Po", // Punctuation
    "S", "Sm", "Sc", "Sk", "So", // Symbols
    "Z", "Zs", "Zl", "Zp", // Separators
];

/// Why a pattern has no size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unsupported {
    /// It is not a supported regular expression.
    Syntax,
    /// It uses a Unicode property other than a general category.
    Property,
}

/// The size of a pattern.
pub(crate) fn pattern_size(pattern: &str) -> Result<u64, Unsupported> {
    let mut parser = ParserBuilder::new().nest_limit(MAX_NESTING).build();
    let ast = parser.parse(pattern).map_err(|_| Unsupported::Syntax)?;
    size(&ast)
}

fn size(ast: &Ast) -> Result<u64, Unsupported> {
    Ok(match ast {
        Ast::Empty(_) => STEP,
        Ast::Assertion(_) => 8 * STEP,
        // JSON Schema does not have these.
        Ast::Flags(_) => return Err(Unsupported::Syntax),
        Ast::Literal(literal) => STEP * literal.c.len_utf8() as u64,
        Ast::Dot(_) => WIDE_CLASS,
        Ast::ClassPerl(class) => perl_size(class),
        Ast::ClassUnicode(class) => unicode_size(class)?,
        Ast::ClassBracketed(class) => bracketed_size(class)?,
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
                return Err(Unsupported::Syntax);
            }
            size(&group.ast)?.saturating_add(2 * STEP)
        }
        Ast::Alternation(alternation) => sum(&alternation.asts)?,
        Ast::Concat(concat) => sum(&concat.asts)?,
    })
}

fn sum(parts: &[Ast]) -> Result<u64, Unsupported> {
    parts.iter().try_fold(STEP, |total, part| {
        Ok(total.saturating_add(size(part)?).saturating_add(STEP))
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

fn unicode_size(class: &ClassUnicode) -> Result<u64, Unsupported> {
    let is_supported = match &class.kind {
        ClassUnicodeKind::OneLetter(letter) => CATEGORIES.contains(&&*letter.to_string()),
        ClassUnicodeKind::Named(name) => CATEGORIES.contains(&&**name),
        ClassUnicodeKind::NamedValue { .. } => false,
    };
    if is_supported {
        Ok(UNICODE_CLASS)
    } else {
        Err(Unsupported::Property)
    }
}

fn bracketed_size(class: &ClassBracketed) -> Result<u64, Unsupported> {
    let base = if class.negated { WIDE_CLASS } else { STEP };
    Ok(set_size(&class.kind)?.saturating_add(base))
}

fn set_size(set: &ClassSet) -> Result<u64, Unsupported> {
    match set {
        ClassSet::Item(item) => item_size(item),
        ClassSet::BinaryOp(op) => Ok(set_size(&op.lhs)?.saturating_add(set_size(&op.rhs)?)),
    }
}

fn item_size(item: &ClassSetItem) -> Result<u64, Unsupported> {
    Ok(match item {
        ClassSetItem::Empty(_) => 0,
        ClassSetItem::Literal(literal) => STEP * literal.c.len_utf8() as u64,
        ClassSetItem::Range(range) if range.end.c.is_ascii() => STEP,
        ClassSetItem::Range(_) | ClassSetItem::Ascii(_) => WIDE_CLASS,
        ClassSetItem::Perl(class) => perl_size(class),
        ClassSetItem::Unicode(class) => unicode_size(class)?,
        ClassSetItem::Bracketed(class) => bracketed_size(class)?,
        ClassSetItem::Union(union) => union.items.iter().try_fold(0u64, |total, item| {
            Ok(total.saturating_add(item_size(item)?))
        })?,
    })
}

#[cfg(test)]
mod tests {
    use regex_syntax::hir::{Class, HirKind};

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
            assert_eq!(pattern_size(pattern), Ok(size), "{pattern}");
        }
    }

    #[test]
    fn enormous_repetitions_do_not_overflow() {
        let pattern = "(((((a{4000000000}){4000000000}){4000000000}){9}){9}){9}";
        assert_eq!(pattern_size(pattern), Ok(u64::MAX));
    }

    #[test]
    fn unsupported_patterns_have_no_size() {
        let nested = |depth| "(".repeat(depth) + "a" + &")".repeat(depth);
        assert!(pattern_size(&nested(40)).is_ok());
        for pattern in ["(", "(?=a)", r"(a)\1", "(?i)a", "(?i:a)", &nested(60)] {
            assert_eq!(pattern_size(pattern), Err(Unsupported::Syntax), "{pattern}");
        }
    }

    #[test]
    fn only_general_categories_are_supported() {
        for category in CATEGORIES {
            for pattern in [
                format!(r"\p{{{category}}}"),
                format!(r"[a\P{{{category}}}]"),
            ] {
                assert!(pattern_size(&pattern).is_ok(), "{pattern}");
            }
        }
        assert!(pattern_size(r"\pL").is_ok());
        for pattern in [
            r"\p{C}",
            r"\pC",
            r"\p{l}",
            r"\p{Letter}",
            r"\p{Greek}",
            r"\p{Script=Greek}",
            r"\p{gc=L}",
            r"\p{Age=15.0}",
            r"\p{Nonsense}",
            r"(a|[b\p{Greek}])+",
            r"[a&&\p{Greek}]",
        ] {
            assert_eq!(
                pattern_size(pattern),
                Err(Unsupported::Property),
                "{pattern}"
            );
        }
    }

    /// A new version of Unicode adds characters to the categories, so nodes with different
    /// versions can disagree about data that contains them. See decision 57 in
    /// `docs/architecture-decisions.md`.
    #[test]
    fn categories_have_not_changed() {
        let mut contents = String::new();
        for category in CATEGORIES {
            // The `a` makes sure that there are several characters, which makes this a class.
            let pattern = regex_syntax::parse(&format!(r"[a\p{{{category}}}]")).unwrap();
            let HirKind::Class(Class::Unicode(class)) = pattern.kind() else {
                panic!("{category} is not a class");
            };
            contents += category;
            for range in class.ranges() {
                let (start, end) = (u32::from(range.start()), u32::from(range.end()));
                contents += &format!(" {start}-{end}");
            }
            contents += "\n";
        }
        assert_eq!(
            crate::ContentHash::of(contents.as_bytes()).to_string(),
            "sha-384:\
             abd32cab6dc06968c1ada757caf3b3c8df1ba3fba0f5dbfd\
             de94f92cc4e5984766de694ff53edceecc1d5f9005b3b700",
            "the pattern engine has a different version of Unicode. Read decision 57 before \
             updating this hash"
        );
    }
}
