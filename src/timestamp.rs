//! Timestamps.

use std::fmt;
use std::str::FromStr;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::Error;

/// An ISO 8601 timestamp that keeps its original text.
///
/// The accepted forms are `YYYY-MM-DDThh:mm:ss`, optionally followed by a `.` and 1 to
/// 9 digits, and then a required timezone, which is `Z` or `±hh:mm`. Examples
/// are `2026-12-25T14:30:00Z` and `2026-12-25T09:30:00.125-05:00`.
///
/// Two timestamps are equal (`==`) only if their text is exactly the same, because the
/// text is part of the signed bytes of a document. Use [`Timestamp::is_same_instant`] to
/// find out whether they stand for the same moment, and [`Timestamp::unix_nanoseconds`] to
/// find out which is earlier. There is no `<` or `>`, because they would not agree with
/// `==`.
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

    /// Whether two timestamps stand for the same moment, even if they are written
    /// differently.
    pub fn is_same_instant(&self, other: &Self) -> bool {
        self.unix_nanoseconds() == other.unix_nanoseconds()
    }

    /// Nanoseconds since the start of 1970 in UTC. Use this to put timestamps in order,
    /// which may have different timezones.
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

/// The most digits after the decimal point. Times are compared in nanoseconds, so more digits
/// would be ignored.
const MAX_FRACTION_DIGITS: usize = 9;

fn has_required_layout(text: &str) -> bool {
    let Some((date_time, rest)) = text.split_at_checked(19) else {
        return false;
    };
    let zone = match rest.strip_prefix('.') {
        Some(fraction) => {
            let zone = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
            let digits = fraction.len() - zone.len();
            if !(1..=MAX_FRACTION_DIGITS).contains(&digits) {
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
    fn digits_after_the_decimal_point_are_limited() {
        let parse = |digits: usize, zone: &str| {
            format!("2026-12-25T09:00:00.{}{zone}", "1".repeat(digits)).parse::<Timestamp>()
        };
        for zone in ["Z", "-05:00"] {
            assert!(parse(1, zone).is_ok());
            let longest = parse(9, zone).unwrap();
            assert!(longest.to_string().len() <= 35);
            assert_eq!(longest.unix_nanoseconds() % 1_000_000_000, 111_111_111);
            for digits in [0, 10, 1_000_000] {
                assert_eq!(parse(digits, zone), Err(Error::MalformedTimestamp));
            }
        }
        let message = Error::MalformedTimestamp.to_string();
        assert!(message.contains("at most 9 digits"), "{message}");
    }

    #[test]
    fn valid_timestamps_keep_their_text() {
        for text in [
            "2026-12-25T14:30:00Z",
            "2026-12-25T14:30:00+00:00",
            "2026-12-25T14:30:00.5Z",
            "2026-12-25T09:30:00.123456789-05:00",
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
            "2026-12-25T14:30:00+24:00",
            "2026-12-25T14:30:00-24:00",
            "2026-12-25T14:30:00+25:59",
            "2026-12-25T14:30:00+05:60",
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
    fn same_instant_written_differently_is_not_equal() {
        let parse = |text: &str| text.parse::<Timestamp>().unwrap();
        let time = parse("2026-12-25T14:30:00Z");
        for text in ["2026-12-25T09:30:00-05:00", "2026-12-25T14:30:00.0Z"] {
            assert!(time.is_same_instant(&parse(text)), "{text}");
            assert_ne!(time, parse(text));
        }
        assert_eq!(time, parse("2026-12-25T14:30:00Z"));
        assert!(!time.is_same_instant(&parse("2026-12-25T14:30:00-05:00")));
    }

    #[test]
    fn current_time_has_the_required_form() {
        let now = Timestamp::now();
        assert_eq!(now.as_str().parse(), Ok(now));
    }
}
