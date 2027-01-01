//! Which organization names can be registered.

use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, LazyLock};

use crate::{Error, OrganizationId};

/// The list from <https://publicsuffix.org>. It is embedded until it can be part of the
/// network's shared configuration; see the to-do list in `docs/architecture-decisions.md`.
const BUILT_IN: &str = include_str!("../data/public_suffix_list.dat");

/// The DNS suffixes under which the public can register names, such as `com` and `co.uk`.
///
/// Copies share one list, so making them is cheap.
#[derive(Clone, Default)]
pub struct PublicSuffixes {
    list: Arc<List>,
}

#[derive(Default)]
struct List {
    public: Rules,
    /// The suffixes under which the owners of domains give out names, such as `uk.com`.
    private: Rules,
}

/// The rules in one section of the list.
#[derive(Default)]
struct Rules {
    rules: HashSet<String>,
    /// The names that suffixes are under. For example, `*.ck` makes every name directly under
    /// `ck` a public suffix, but the list has no rule for `ck` itself.
    parents: HashSet<String>,
}

impl PublicSuffixes {
    /// The list that is embedded in the library. It is read the first time that it is
    /// needed, and then kept.
    pub fn built_in() -> Self {
        static LIST: LazyLock<PublicSuffixes> = LazyLock::new(|| PublicSuffixes::parse(BUILT_IN));
        LIST.clone()
    }

    /// Reads a list in the format used by <https://publicsuffix.org>.
    ///
    /// The section for private domains describes how companies divide up their own domains. Each
    /// company should control the names under its domain, so these are not public suffixes.
    pub fn parse(text: &str) -> Self {
        let mut is_private = false;
        let (mut public, mut private) = (HashSet::new(), HashSet::new());
        for line in text.lines() {
            if line.contains("===BEGIN PRIVATE DOMAINS===") {
                is_private = true;
            } else if line.contains("===END PRIVATE DOMAINS===") {
                is_private = false;
            }
            let Some(rule) = line.split_whitespace().next() else {
                continue;
            };
            if !rule.starts_with("//") {
                let section = if is_private {
                    &mut private
                } else {
                    &mut public
                };
                section.insert(rule.to_owned());
            }
        }
        Self {
            list: Arc::new(List {
                public: Rules::new(public),
                private: Rules::new(private),
            }),
        }
    }

    /// Finds the parent of a name. The result is `None` if the name is that of an
    /// organization rather than a suborganization.
    ///
    /// A name that ends in a public suffix is an organization if it has exactly one part
    /// before the suffix. Any other name is an organization if it has only one part. It is
    /// an error if the name is itself a public suffix, or if public suffixes are under it.
    pub fn parent(&self, name: &OrganizationId) -> Result<Option<OrganizationId>, Error> {
        let parts: Vec<&str> = name.as_str().split('.').collect();
        let suffix_length = self.list.public.suffix_length(&parts);
        if parts.len() == suffix_length || self.list.public.parents.contains(name.as_str()) {
            return Err(Error::NameNotAllowed);
        }
        if parts.len() == suffix_length + 1 {
            return Ok(None);
        }
        parts[1..].join(".").parse().map(Some)
    }

    /// Whether a name is directly under a private suffix, such as `janesbakery.uk.com`. This is
    /// also true for the suffixes themselves and the names that they are under, because their
    /// owners must be able to register them.
    pub(crate) fn is_under_private_suffix(&self, name: &OrganizationId) -> bool {
        let parts: Vec<&str> = name.as_str().split('.').collect();
        let private = &self.list.private;
        let suffix_length = private.suffix_length(&parts);
        let is_near_suffix = suffix_length > 0 && parts.len() <= suffix_length + 1;
        is_near_suffix || private.parents.contains(name.as_str())
    }
}

impl Rules {
    fn new(rules: HashSet<String>) -> Self {
        // An exception, which starts with `!`, is a name that is not a suffix.
        let suffixes = rules.iter().filter(|rule| !rule.starts_with('!'));
        let parents = suffixes
            .flat_map(|rule| {
                rule.match_indices('.')
                    .map(|(i, _)| rule[i + 1..].to_owned())
            })
            .collect();
        Self { rules, parents }
    }

    /// The number of parts in the suffix that a name ends with.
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

impl fmt::Debug for PublicSuffixes {
    /// Gives only the number of rules, because there are thousands.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicSuffixes")
            .field("public", &self.list.public.rules.len())
            .field("private", &self.list.private.rules.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_parent_of_a_name() {
        let list = "// comment\n\ncom\nuk\nco.uk\n*.ck\n!www.ck\n*.sch.uk\n\
                    // ===BEGIN PRIVATE DOMAINS===\nshop.example.com\n\
                    // ===END PRIVATE DOMAINS===\norg\n";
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
            ("shop.example.com", "example.com"),
            ("a.shop.example.com", "shop.example.com"),
        ] {
            assert_eq!(parent(name), Ok(Some(expected.to_owned())), "{name}");
        }
        for name in [
            "com", "uk", "co.uk", "b.ck", "ck", "sch.uk", "a.sch.uk", "org",
        ] {
            assert_eq!(parent(name), Err(Error::NameNotAllowed), "{name}");
        }
    }

    /// Nodes with different lists disagree about who owns names, so the list must not change
    /// after the first release until the history chain records which list applies. See
    /// decision 51 in `docs/architecture-decisions.md`.
    #[test]
    fn embedded_list_has_not_changed() {
        let expected = "sha-384:\
                        6ea788308e56dc5ddf320383e1131f6f26050480e6ecd74b\
                        dac302c7e1276645e901e96e4f5c373ab01d05e894e594fb";
        assert_eq!(
            crate::ContentHash::of(BUILT_IN.as_bytes()).to_string(),
            expected,
            "the Public Suffix List has changed. Before the first release, update the expected \
             hash. After it, restore the list, because a new one makes nodes disagree about who \
             owns names (decision 51)"
        );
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
        for name in [
            "com",
            "co.uk",
            "ck",
            "foo.ck",
            "np",
            "za",
            "sch.uk",
            "kawasaki.jp",
        ] {
            assert_eq!(parent(name), Err(Error::NameNotAllowed), "{name}");
        }
        // Companies control the names under their own domains.
        for (name, expected) in [
            ("amazonaws.com", None),
            ("s3.amazonaws.com", Some("amazonaws.com")),
            ("bucket.s3.amazonaws.com", Some("s3.amazonaws.com")),
            ("github.io", None),
            ("jane.github.io", Some("github.io")),
        ] {
            let expected = expected.map(|p| p.parse().unwrap());
            assert_eq!(parent(name), Ok(expected), "{name}");
        }
    }

    #[test]
    fn finds_names_under_private_suffixes() {
        let list = "com\n// ===BEGIN PRIVATE DOMAINS===\nuk.com\n*.host.com\n!www.host.com\n\
                    eu.shop.com\n// ===END PRIVATE DOMAINS===\n";
        let suffixes = PublicSuffixes::parse(list);
        let is_under = |name: &str| suffixes.is_under_private_suffix(&name.parse().unwrap());
        for name in [
            "jane.uk.com",
            "jane.a.host.com",
            "www.host.com",
            "jane.eu.shop.com",
            // The owners need these to approve the names above.
            "uk.com",
            "a.host.com",
            "eu.shop.com",
            "shop.com",
        ] {
            assert!(is_under(name), "{name}");
        }
        for name in [
            "east.jane.uk.com",
            "east.jane.a.host.com",
            "a.www.host.com",
            "us.shop.com",
            "east.janesbakery",
            "east.example.com",
        ] {
            assert!(!is_under(name), "{name}");
        }

        let suffixes = PublicSuffixes::built_in();
        let is_under = |name: &str| suffixes.is_under_private_suffix(&name.parse().unwrap());
        for name in [
            "janesbakery.uk.com",
            "jane.github.io",
            "bucket.s3.amazonaws.com",
        ] {
            assert!(is_under(name), "{name}");
        }
        for name in [
            "east.janesbakery",
            "east.janesbakery.uk.com",
            "east.janesbakery.co.uk",
        ] {
            assert!(!is_under(name), "{name}");
        }
    }

    #[test]
    fn built_in_list_is_shared() {
        let list = PublicSuffixes::built_in();
        assert!(Arc::ptr_eq(&list.list, &PublicSuffixes::built_in().list));
        assert!(Arc::ptr_eq(&list.list, &list.clone().list));
    }

    #[test]
    fn debug_output_is_short() {
        let list = PublicSuffixes::parse("com\nco.uk");
        assert_eq!(
            format!("{list:?}"),
            "PublicSuffixes { public: 2, private: 0 }"
        );
    }
}
