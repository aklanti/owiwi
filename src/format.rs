//! Trace output formatting styles.

use std::fmt;
use std::str::FromStr;

/// Trace event output format.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(rename_all = "lowercase")
)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum EventFormat {
    /// Compact, single-line output.
    Compact,
    /// Full verbose output with timestamps.
    #[default]
    Full,
    /// Multi-line, indented output.
    Pretty,
}

impl EventFormat {
    /// Returns the string representation of this format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Full => "full",
            Self::Pretty => "pretty",
        }
    }
}

impl fmt::Display for EventFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

impl FromStr for EventFormat {
    type Err = ParseEventFormatError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        [Self::Compact, Self::Full, Self::Pretty]
            .into_iter()
            .find(|format| format.as_str() == value)
            .ok_or_else(|| ParseEventFormatError(value.to_owned()))
    }
}

/// An error parsing an [`EventFormat`].
#[derive(Debug, thiserror::Error)]
#[error("invalid event format: {0} (expected compact, full or pretty)")]
pub struct ParseEventFormatError(String);

#[cfg(test)]
mod tests {
    use googletest::assert_that;
    use googletest::gtest;
    use googletest::matchers::anything;
    use googletest::matchers::eq;
    use googletest::matchers::err;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(EventFormat::Compact, "compact")]
    #[case(EventFormat::Full, "full")]
    #[case(EventFormat::Pretty, "pretty")]
    fn display_correct_trace_format(#[case] event_format: EventFormat, #[case] display: &str) {
        assert_that!(event_format.to_string(), eq(display));
    }

    #[rstest]
    #[case("compact", EventFormat::Compact)]
    #[case("full", EventFormat::Full)]
    #[case("pretty", EventFormat::Pretty)]
    fn from_str_reads_format_name(#[case] name: &str, #[case] expected: EventFormat) {
        let format = EventFormat::from_str(name).expect("a known name");
        assert_that!(format, eq(expected));
    }

    #[gtest]
    fn from_str_rejects_unknown_name() {
        assert_that!(EventFormat::from_str("compactor"), err(anything()));
    }
}
