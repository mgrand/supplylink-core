//! Principals, which are businesses and other participants in supply-link.

use std::fmt;
use std::str::FromStr;

use crate::Error;

/// The ID of a principal, such as `admin@janesbakery`.
///
/// The exact syntax has not been decided. For now an ID must have one `@` with text on
/// both sides, and no whitespace or control characters. IDs are compared exactly.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PrincipalId(String);

impl PrincipalId {
    /// The ID as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PrincipalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for PrincipalId {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let valid = text.split_once('@').is_some_and(|(account, organization)| {
            !account.is_empty() && !organization.is_empty() && !organization.contains('@')
        }) && !text.contains(|c: char| c.is_whitespace() || c.is_control());
        if valid {
            Ok(Self(text.to_owned()))
        } else {
            Err(Error::MalformedPrincipalId)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_must_look_like_email_addresses() {
        for text in ["admin@janesbakery", "info@a.example.com"] {
            assert_eq!(text.parse::<PrincipalId>().unwrap().as_str(), text);
        }
        for text in ["", "admin", "@a", "a@", "a@b@c", "a b@c", "a@b\n"] {
            assert_eq!(
                text.parse::<PrincipalId>(),
                Err(Error::MalformedPrincipalId),
                "{text:?}"
            );
        }
    }
}
