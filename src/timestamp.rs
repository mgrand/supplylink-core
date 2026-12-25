//! Timestamps.

use std::fmt;
use std::str::FromStr;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::Error;

/// An ISO 8601 timestamp that keeps its original text.
///
/// The accepted forms are `YYYY-MM-DDThh:mm:ss`, optionally followed by a `.` and any
/// number of digits, and then a required timezone, which is `Z` or `±hh:mm`. Examples
/// are `2026-12-25T14:30:00Z` and `2026-12-25T09:30:00.125-05:00`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timestamp {
    text: String,
    instant: OffsetDateTime,
}

impl Timestamp {
    /// The current time according to this device's clock, in UTC.
    pub fn now() -> Self {
        let instant = OffsetDateTime::now_utc();
        let text = instant
            .format(&Rfc3339)
            .expect("the current year has four digits");
        Self { text, instant }
    }

    /// The timestamp exactly as it was written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Nanoseconds since the start of 1970 in UTC. Use this to compare timestamps,
    /// which may have different timezones. Any finer precision is dropped.
    pub fn unix_nanoseconds(&self) -> i128 {
        self.instant.unix_timestamp_nanos()
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl FromStr for Timestamp {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        // The time crate accepts some other forms, so check the layout first.
        if !has_required_layout(text) {
            return Err(Error::MalformedTimestamp);
        }
        let instant =
            OffsetDateTime::parse(text, &Rfc3339).map_err(|_| Error::MalformedTimestamp)?;
        Ok(Self {
            text: text.to_owned(),
            instant,
        })
    }
}

fn has_required_layout(text: &str) -> bool {
    let Some((date_time, rest)) = text.split_at_checked(19) else {
        return false;
    };
    let zone = match rest.strip_prefix('.') {
        Some(fraction) => {
            let zone = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
            if zone.len() == fraction.len() {
                return false;
            }
            zone
        }
        None => rest,
    };
    // ISO 8601 does not allow an offset of negative zero.
    let zone_is_valid =
        zone == "Z" || fits(zone, "+dd:dd") || (fits(zone, "-dd:dd") && zone != "-00:00");
    fits(date_time, "dddd-dd-ddTdd:dd:dd") && zone_is_valid
}

/// Whether text fits a pattern in which `d` stands for any digit.
fn fits(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text.bytes().zip(pattern.bytes()).all(|(t, p)| match p {
            b'd' => t.is_ascii_digit(),
            _ => t == p,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_timestamps_keep_their_text() {
        for text in [
            "2026-12-25T14:30:00Z",
            "2026-12-25T14:30:00+00:00",
            "2026-12-25T14:30:00.5Z",
            "2026-12-25T09:30:00.123456789012-05:00",
            "2028-02-29T00:00:00+05:45",
        ] {
            assert_eq!(text.parse::<Timestamp>().unwrap().as_str(), text);
        }
    }

    #[test]
    fn invalid_timestamps_are_rejected() {
        for text in [
            "",
            "2026-12-25",
            "2026-12-25T14:30Z",
            "2026-12-25T14:30:00",
            "2026-12-25T14:30:00.5",
            "2026-12-25T14:30:00.Z",
            "2026-12-25T14:30:00,5Z",
            "2026-12-25 14:30:00Z",
            "2026-12-25t14:30:00z",
            "2026-12-25T14:30:00-00:00",
            "2026-12-25T14:30:00-0500",
            "2026-12-25T14:30:00Z ",
            "2026-02-29T14:30:00Z",
            "2026-13-01T14:30:00Z",
            "2026-12-25T25:30:00Z",
            "2026-12-25T14:30:00+99:00",
            "2026-12-25T14:30:0é",
        ] {
            assert_eq!(
                text.parse::<Timestamp>(),
                Err(Error::MalformedTimestamp),
                "{text}"
            );
        }
    }

    #[test]
    fn timezones_are_taken_into_account() {
        let nanoseconds = |text: &str| text.parse::<Timestamp>().unwrap().unix_nanoseconds();
        assert_eq!(nanoseconds("1970-01-01T00:00:01.5Z"), 1_500_000_000);
        assert_eq!(
            nanoseconds("2026-12-25T14:30:00Z"),
            nanoseconds("2026-12-25T09:30:00-05:00")
        );
    }

    #[test]
    fn current_time_has_the_required_form() {
        let now = Timestamp::now();
        assert_eq!(now.as_str().parse(), Ok(now));
    }
}
