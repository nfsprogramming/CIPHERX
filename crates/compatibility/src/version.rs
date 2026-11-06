//! Semantic version comparison for dependency requirements (Phase 4 §14).
//!
//! The registry schema (v1) does not yet declare `minimum_version` fields, so
//! nothing in the shipped catalog uses this today — but the comparator ships
//! now, fully tested, so a future schema revision can adopt minimum versions
//! without touching the decision engine. Comparisons are version-aware:
//! numeric segments compare numerically (`3.10 > 3.9`), missing segments are
//! zero, and non-numeric segments compare lexically.

/// A parsed semantic-ish version: dot-separated numeric and text segments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Segment {
    numeric: Option<u64>,
    text: Option<String>,
}

impl Segment {
    fn parse(raw: &str) -> Segment {
        match raw.parse::<u64>() {
            Ok(value) => Segment {
                numeric: Some(value),
                text: None,
            },
            Err(_) => Segment {
                numeric: None,
                text: Some(raw.to_string()),
            },
        }
    }

    fn compare(&self, other: &Segment) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self.numeric, other.numeric) {
            (Some(a), Some(b)) => a.cmp(&b),
            (Some(_), None) => Ordering::Greater,
            (None, Some(_)) => Ordering::Less,
            (None, None) => self.text.cmp(&other.text),
        }
    }
}

impl Version {
    /// Parses a version string such as `3.10`, `7.94-beta`, or `1.2.3.4`.
    /// Returns `None` for empty input; unknown segments never panic.
    pub fn parse(raw: &str) -> Option<Version> {
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        let segments = raw.split('.').map(Segment::parse).collect::<Vec<_>>();
        Some(Version { segments })
    }

    /// Compares semantically: `3.10` is greater than `3.9` (§14).
    pub fn at_least(&self, minimum: &Version) -> bool {
        self.cmp(minimum) != std::cmp::Ordering::Less
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let len = self.segments.len().max(other.segments.len());
        for index in 0..len {
            // Missing segments are zero (3.9 == 3.9.0).
            let left = self.segments.get(index).cloned().unwrap_or(Segment {
                numeric: Some(0),
                text: None,
            });
            let right = other.segments.get(index).cloned().unwrap_or(Segment {
                numeric: Some(0),
                text: None,
            });
            match left.compare(&right) {
                Ordering::Equal => continue,
                non_equal => return non_equal,
            }
        }
        Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn numeric_segments_compare_numerically() {
        let v310 = Version::parse("3.10").unwrap();
        let v39 = Version::parse("3.9").unwrap();
        assert!(v310.at_least(&v39));
        assert!(!v39.at_least(&v310));
    }

    #[test]
    fn missing_segments_are_zero() {
        let v39 = Version::parse("3.9").unwrap();
        let v390 = Version::parse("3.9.0").unwrap();
        assert_eq!(v39.cmp(&v390), std::cmp::Ordering::Equal);
        let v391 = Version::parse("3.9.1").unwrap();
        assert!(v391.at_least(&v39));
    }

    #[test]
    fn pre_release_text_orders_below_release() {
        let beta = Version::parse("7.94-beta").unwrap();
        let release = Version::parse("7.94").unwrap();
        // "beta" (text) is less than "" missing/zero (numeric) segment.
        assert!(!beta.at_least(&release));
        assert!(release.at_least(&beta));
    }

    #[test]
    fn garbage_and_empty_are_none_not_panics() {
        assert!(Version::parse("").is_none());
        assert!(Version::parse("   ").is_none());
        // Weird but parseable input must not panic.
        assert!(Version::parse("...").is_some());
        assert!(Version::parse("3.a.-").is_some());
    }

    #[test]
    fn fuzzish_inputs_never_panic() {
        for input in [
            "99999999999999999999.1",
            "-1.2",
            "3..2",
            "v1.2",
            "1.2.3.4.5.6.7.8.9",
        ] {
            let _ = Version::parse(input);
        }
    }
}
