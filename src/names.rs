//! Which organization names can be registered.

use std::collections::HashSet;

use crate::{Error, OrganizationName};

/// The list from <https://publicsuffix.org>. It is embedded until it can be part of the
/// network's shared configuration; see the to-do list in `docs/architecture-decisions.md`.
const BUILT_IN: &str = include_str!("../data/public_suffix_list.dat");

/// The DNS suffixes under which the public can register names, such as `com` and `co.uk`.
#[derive(Debug, Clone, Default)]
pub struct PublicSuffixes {
    rules: HashSet<String>,
}

impl PublicSuffixes {
    /// The list that is embedded in the library.
    pub fn built_in() -> Self {
        Self::parse(BUILT_IN)
    }

    /// Reads a list in the format used by <https://publicsuffix.org>.
    pub fn parse(text: &str) -> Self {
        let rules = text
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .filter(|rule| !rule.starts_with("//"))
            .map(str::to_owned)
            .collect();
        Self { rules }
    }

    /// Finds the parent of a name. The result is `None` if the name is that of an
    /// organization rather than a suborganization.
    ///
    /// A name that ends in a public suffix is an organization if it has exactly one part
    /// before the suffix. Any other name is an organization if it has only one part. It is
    /// an error if the name is itself a public suffix.
    pub fn parent(&self, name: &OrganizationName) -> Result<Option<OrganizationName>, Error> {
        let parts: Vec<&str> = name.as_str().split('.').collect();
        let suffix_length = self.suffix_length(&parts);
        if parts.len() == suffix_length {
            return Err(Error::NameNotAllowed);
        }
        if parts.len() == suffix_length + 1 {
            return Ok(None);
        }
        parts[1..].join(".").parse().map(Some)
    }

    /// The number of parts in the public suffix that a name ends with.
    fn suffix_length(&self, parts: &[&str]) -> usize {
        let from = |i: usize| parts[i..].join(".");
        let count = parts.len();
        if let Some(i) = (0..count).find(|i| self.rules.contains(&format!("!{}", from(*i)))) {
            return count - i - 1;
        }
        (0..count)
            .find(|&i| {
                self.rules.contains(&from(i))
                    || (i + 1 < count && self.rules.contains(&format!("*.{}", from(i + 1))))
            })
            .map_or(0, |i| count - i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_parent_of_a_name() {
        let list = "// comment\n\ncom\nuk\nco.uk\n*.ck\n!www.ck\nck\n";
        let suffixes = PublicSuffixes::parse(list);
        let parent = |name: &str| {
            suffixes
                .parent(&name.parse().unwrap())
                .map(|p| p.map(|p| p.to_string()))
        };
        for name in [
            "janesbakery",
            "example.com",
            "example.co.uk",
            "a.b.ck",
            "www.ck",
        ] {
            assert_eq!(parent(name), Ok(None), "{name}");
        }
        for (name, expected) in [
            ("east.janesbakery", "janesbakery"),
            ("a.east.janesbakery", "east.janesbakery"),
            ("east.example.com", "example.com"),
            ("a.www.ck", "www.ck"),
        ] {
            assert_eq!(parent(name), Ok(Some(expected.to_owned())), "{name}");
        }
        for name in ["com", "uk", "co.uk", "b.ck"] {
            assert_eq!(parent(name), Err(Error::NameNotAllowed), "{name}");
        }
    }

    #[test]
    fn embedded_list_is_used() {
        let suffixes = PublicSuffixes::built_in();
        let parent = |name: &str| suffixes.parent(&name.parse().unwrap());
        for name in [
            "example.com",
            "example.co.uk",
            "janesbakery",
            "notary",
            "supply-link",
        ] {
            assert_eq!(parent(name), Ok(None), "{name}");
        }
        for name in ["com", "co.uk", "github.io"] {
            assert_eq!(parent(name), Err(Error::NameNotAllowed), "{name}");
        }
    }
}
