//! Principals, which are businesses and other participants in supply-link, and the
//! organizations that they belong to.

use std::fmt;
use std::str::FromStr;

use crate::Error;

const MAX_ORGANIZATION_LENGTH: usize = 253;
const MAX_PART_LENGTH: usize = 63;

/// The supply-link ID of an organization or suborganization, such as `janesbakery` or
/// `janesbakery.uk.com`. It is unique, unlike the name that is shown to users.
///
/// For now, all letters must be lowercase ASCII. This is expected to be relaxed in the
/// future. An ID is one or more parts separated by `.`. Each part has at most 63 lowercase
/// letters, digits and hyphens, and does not start or end with a hyphen. Parts that start with `xn--`, which stand for non-ASCII
/// characters in DNS names, are not allowed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OrganizationId(String);

impl OrganizationId {
    /// The ID as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The ID of the organization's administrator.
    pub fn admin(&self) -> PrincipalId {
        PrincipalId {
            account: "admin".to_owned(),
            organization: self.clone(),
        }
    }

    /// Whether this is the given organization or one of its suborganizations.
    pub fn is_within(&self, organization: &str) -> bool {
        self.0
            .strip_suffix(organization)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    }
}

impl fmt::Display for OrganizationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for OrganizationId {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let valid = text.len() <= MAX_ORGANIZATION_LENGTH
            && text.split('.').all(|part| {
                (1..=MAX_PART_LENGTH).contains(&part.len())
                    && part.bytes().all(|b| is_lowercase_or_digit(b) || b == b'-')
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && !part.starts_with("xn--")
            });
        if valid {
            Ok(Self(text.to_owned()))
        } else {
            Err(Error::MalformedOrganizationId)
        }
    }
}

/// The ID of a principal's account, such as `admin@janesbakery`. It contains the ID of the
/// organization.
///
/// For now, all letters must be lowercase ASCII. This is expected to be relaxed in the
/// future. The account name, which is the part before the `@`, has at most 63 characters.
/// It is one or more parts separated by `.`. Each part has letters, digits, `_` and `-`, and
/// starts and ends with a letter or digit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PrincipalId {
    account: String,
    organization: OrganizationId,
}

impl PrincipalId {
    /// The part of the ID before the `@`.
    pub fn account(&self) -> &str {
        &self.account
    }

    /// The part of the ID after the `@`.
    pub fn organization(&self) -> &OrganizationId {
        &self.organization
    }

    /// Whether this is an administrator.
    pub fn is_admin(&self) -> bool {
        self.account == "admin"
    }

    /// Whether the account name is reserved in every organization. These are `admin`, for
    /// the administrator, and `info`, for the organization as a whole.
    pub fn is_reserved(&self) -> bool {
        matches!(&*self.account, "admin" | "info")
    }

    /// Whether the ID is one that belongs to a notary. This does not show that such a
    /// notary has been registered.
    pub fn is_notary(&self) -> bool {
        self.organization.is_within("notary") && !self.is_reserved()
    }
}

impl fmt::Display for PrincipalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.account, self.organization)
    }
}

impl FromStr for PrincipalId {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let (account, organization) = text.split_once('@').ok_or(Error::MalformedPrincipalId)?;
        let valid = (1..=MAX_PART_LENGTH).contains(&account.len())
            && account.split('.').all(|part| {
                part.bytes()
                    .all(|b| is_lowercase_or_digit(b) || b"_-".contains(&b))
                    && part.bytes().next().is_some_and(is_lowercase_or_digit)
                    && part.bytes().next_back().is_some_and(is_lowercase_or_digit)
            });
        if !valid {
            return Err(Error::MalformedPrincipalId);
        }
        Ok(Self {
            account: account.to_owned(),
            organization: organization
                .parse()
                .map_err(|_| Error::MalformedPrincipalId)?,
        })
    }
}

fn is_lowercase_or_digit(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_must_look_like_email_addresses() {
        for text in [
            "admin@janesbakery",
            "jo.smith_2@a.example.com",
            "a--b.c@a",
            "7@a",
        ] {
            assert_eq!(text.parse::<PrincipalId>().unwrap().to_string(), text);
        }
        for text in [
            "",
            "admin",
            "@a",
            "a@",
            "a@b@c",
            "a b@c",
            "a@b\n",
            "Admin@a",
            "a@B",
            "é@a",
            "a@b..c",
            "a@.b",
            "a@b.",
            "a@-b",
            "a@b-",
            "a@xn--p1ai",
            ".a@b",
            "a.@b",
            "a..b@c",
            ".@a",
            "-a@b",
            "a_@b",
            "a.-b@c",
        ] {
            assert_eq!(
                text.parse::<PrincipalId>(),
                Err(Error::MalformedPrincipalId),
                "{text:?}"
            );
        }
    }

    #[test]
    fn reserved_ids_are_recognized() {
        let is_reserved = |id: &str| id.parse::<PrincipalId>().unwrap().is_reserved();
        assert!(is_reserved("admin@a"));
        assert!(is_reserved("info@east.a"));
        for id in ["admin.a@b", "administrator@a", "a@admin", "a@info"] {
            assert!(!is_reserved(id), "{id}");
        }
    }

    #[test]
    fn notary_ids_are_recognized() {
        let is_notary = |id: &str| id.parse::<PrincipalId>().unwrap().is_notary();
        assert!(is_notary("first@notary"));
        assert!(is_notary("first@east.notary"));
        for id in [
            "admin@notary",
            "info@east.notary",
            "a@mynotary",
            "a@notary.com",
        ] {
            assert!(!is_notary(id), "{id}");
        }
    }
}
