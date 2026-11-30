//! # `text::meter` — metrical signatures (EPIC-01)
//!
//! A [`Meter`] is either a [`MeterSignature`] — a sequence of per-line syllable
//! counts such as `8.7.8.7`, optionally doubled — or [`Meter::Irregular`].
//!
//! Aliases (`CM`, `LM`, `SM`, …) are *parse/display sugar over one canonical
//! signature*, never separate values: `"CM"` parses **equal** to `"8.6.8.6"`.
//! Equality is therefore signature equality, alias-blind — the property the
//! metrical index (EPIC-09) depends on.

use core::fmt;
use core::str::FromStr;

/// The smallest and largest syllable count a single line may declare.
const MIN_COUNT: u8 = 1;
const MAX_COUNT: u8 = 20;

/// A hymn's meter: measured per-line counts, or explicitly irregular.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Meter {
    /// A measured signature, e.g. `8.7.8.7` or `CM`.
    Measured(MeterSignature),
    /// No regular meter; metrical scanning is vacuous.
    Irregular,
}

/// Per-line syllable counts of a measured meter.
///
/// The canonical form keeps the *base* line counts plus a `doubled` flag; the
/// expanded stanza pattern is computed by [`MeterSignature::stanza_counts`].
/// This keeps `8.6.8.6.D` equal in structure to itself regardless of how it was
/// spelled (`CMD`, `DCM`, or `8.6.8.6.D`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MeterSignature {
    lines: Vec<u8>,
    doubled: bool,
}

/// A classic named meter that a [`MeterSignature`] may abbreviate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MeterAlias {
    /// Common Metre — `8.6.8.6`.
    Common,
    /// Long Metre — `8.8.8.8`.
    Long,
    /// Short Metre — `6.6.8.6`.
    Short,
    /// Common Metre Doubled — `8.6.8.6.D`.
    CommonDoubled,
}

/// Why a string is not a valid [`Meter`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum MeterParseError {
    /// The input was empty or whitespace only.
    Empty,
    /// A line count was `0`, out of the `1..=20` range, or not a number.
    BadCount(String),
    /// A `.`-delimited component was empty (e.g. `8..7`).
    EmptyComponent,
}

impl fmt::Display for MeterParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeterParseError::Empty => f.write_str("meter is empty"),
            MeterParseError::BadCount(s) => {
                write!(f, "invalid line count {s:?} (each must be 1..=20)")
            }
            MeterParseError::EmptyComponent => {
                f.write_str("empty component in meter (e.g. \"8..7\")")
            }
        }
    }
}

impl core::error::Error for MeterParseError {}

impl MeterSignature {
    /// The per-line counts a stanza must scan to, with doubling expanded.
    pub fn stanza_counts(&self) -> Vec<u8> {
        if self.doubled {
            let mut out = self.lines.clone();
            out.extend_from_slice(&self.lines);
            out
        } else {
            self.lines.clone()
        }
    }

    /// Canonical dotted form, e.g. `"8.7.8.7.D"`.
    pub fn dotted(&self) -> String {
        let mut s = self
            .lines
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(".");
        if self.doubled {
            s.push_str(".D");
        }
        s
    }

    /// The classic alias for this signature, if it has one.
    pub fn alias(&self) -> Option<MeterAlias> {
        match (self.lines.as_slice(), self.doubled) {
            ([8, 6, 8, 6], false) => Some(MeterAlias::Common),
            ([8, 8, 8, 8], false) => Some(MeterAlias::Long),
            ([6, 6, 8, 6], false) => Some(MeterAlias::Short),
            ([8, 6, 8, 6], true) => Some(MeterAlias::CommonDoubled),
            _ => None,
        }
    }
}

impl MeterAlias {
    /// The canonical abbreviation, e.g. `"CM"`.
    pub fn abbrev(self) -> &'static str {
        match self {
            MeterAlias::Common => "CM",
            MeterAlias::Long => "LM",
            MeterAlias::Short => "SM",
            MeterAlias::CommonDoubled => "CMD",
        }
    }

    /// The base line counts this alias expands to (before doubling).
    fn signature(self) -> MeterSignature {
        match self {
            MeterAlias::Common => MeterSignature::of(&[8, 6, 8, 6], false),
            MeterAlias::Long => MeterSignature::of(&[8, 8, 8, 8], false),
            MeterAlias::Short => MeterSignature::of(&[6, 6, 8, 6], false),
            MeterAlias::CommonDoubled => MeterSignature::of(&[8, 6, 8, 6], true),
        }
    }
}

impl FromStr for Meter {
    type Err = MeterParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if s.is_empty() {
            return Err(MeterParseError::Empty);
        }
        if s.eq_ignore_ascii_case("irregular") {
            return Ok(Meter::Irregular);
        }
        if let Some(alias) = MeterAlias::from_token(s) {
            return Ok(Meter::Measured(alias.signature()));
        }

        // Dotted form: digits separated by `.`, with an optional trailing `.D`.
        let mut parts: Vec<&str> = s.split('.').collect();
        let mut doubled = false;
        if matches!(parts.last(), Some(last) if last.eq_ignore_ascii_case("d")) {
            doubled = true;
            parts.pop();
        }
        if parts.is_empty() {
            return Err(MeterParseError::Empty);
        }

        let mut lines = Vec::with_capacity(parts.len());
        for part in parts {
            if part.is_empty() {
                return Err(MeterParseError::EmptyComponent);
            }
            let n: u8 = part
                .parse()
                .map_err(|_| MeterParseError::BadCount(part.to_owned()))?;
            if !(MIN_COUNT..=MAX_COUNT).contains(&n) {
                return Err(MeterParseError::BadCount(part.to_owned()));
            }
            lines.push(n);
        }

        Ok(Meter::Measured(MeterSignature { lines, doubled }))
    }
}

impl fmt::Display for Meter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Meter::Irregular => f.write_str("Irregular"),
            Meter::Measured(sig) => match sig.alias() {
                Some(alias) => f.write_str(alias.abbrev()),
                None => f.write_str(&sig.dotted()),
            },
        }
    }
}

impl fmt::Display for MeterAlias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.abbrev())
    }
}

impl MeterSignature {
    fn of(lines: &[u8], doubled: bool) -> MeterSignature {
        MeterSignature {
            lines: lines.to_vec(),
            doubled,
        }
    }
}

impl MeterAlias {
    /// Match a case-insensitive alias token to its [`MeterAlias`].
    fn from_token(token: &str) -> Option<MeterAlias> {
        match token.to_ascii_uppercase().as_str() {
            "CM" => Some(MeterAlias::Common),
            "LM" => Some(MeterAlias::Long),
            "SM" => Some(MeterAlias::Short),
            "CMD" | "DCM" => Some(MeterAlias::CommonDoubled),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn measured(s: &str) -> MeterSignature {
            match s.parse::<Meter>().unwrap() {
                Meter::Measured(sig) => sig,
                Meter::Irregular => panic!("expected measured meter for {s:?}"),
            }
        }
    }

    #[test]
    fn parses_dotted() {
        assert_eq!(
            Fixture::measured("8.7.8.7").stanza_counts(),
            vec![8, 7, 8, 7]
        );
    }

    #[test]
    fn parses_cm_alias() {
        // Alias-blind equality: CM *is* 8.6.8.6, not a distinct value.
        assert_eq!(
            "CM".parse::<Meter>().unwrap(),
            "8.6.8.6".parse::<Meter>().unwrap()
        );
    }

    #[test]
    fn display_prefers_alias() {
        assert_eq!("8.6.8.6".parse::<Meter>().unwrap().to_string(), "CM");
    }

    #[test]
    fn display_dotted_when_no_alias() {
        assert_eq!("8.7.8.7".parse::<Meter>().unwrap().to_string(), "8.7.8.7");
    }

    #[test]
    fn doubled_expands_stanza_counts() {
        let sig = Fixture::measured("CMD");
        assert_eq!(sig.dotted(), "8.6.8.6.D");
        assert_eq!(sig.stanza_counts(), vec![8, 6, 8, 6, 8, 6, 8, 6]);
    }

    #[test]
    fn dcm_parses_same_as_cmd() {
        assert_eq!(
            "DCM".parse::<Meter>().unwrap(),
            "CMD".parse::<Meter>().unwrap()
        );
    }

    #[test]
    fn cmd_displays_as_cmd() {
        assert_eq!("8.6.8.6.D".parse::<Meter>().unwrap().to_string(), "CMD");
    }

    #[test]
    fn parses_irregular() {
        assert_eq!("Irregular".parse::<Meter>().unwrap(), Meter::Irregular);
        assert_eq!(
            "Irregular".parse::<Meter>().unwrap().to_string(),
            "Irregular"
        );
    }

    #[test]
    fn accepts_min_and_max_line_counts() {
        // The inclusive 1..=20 boundary edges themselves must parse.
        assert!("1.1.1.1".parse::<Meter>().is_ok());
        assert!("20.20.20.20".parse::<Meter>().is_ok());
    }

    #[test]
    fn rejects_zero_and_empty() {
        assert_eq!("".parse::<Meter>(), Err(MeterParseError::Empty));
        assert!(matches!(
            "8.0.8".parse::<Meter>(),
            Err(MeterParseError::BadCount(_))
        ));
        assert!(matches!(
            "8.21".parse::<Meter>(),
            Err(MeterParseError::BadCount(_))
        ));
        assert_eq!(
            "8..7".parse::<Meter>(),
            Err(MeterParseError::EmptyComponent)
        );
    }

    // Phase 1b: parse ∘ display = identity over every valid signature. Pins the
    // metrical-index requirement that a meter survives a display/parse round trip
    // regardless of whether it prints as an alias or a dotted form.
    proptest::proptest! {
        #[test]
        fn parse_display_roundtrip(
            lines in proptest::collection::vec(MIN_COUNT..=MAX_COUNT, 1..=8usize),
            doubled in proptest::prelude::any::<bool>(),
        ) {
            let meter = Meter::Measured(MeterSignature { lines, doubled });
            let reparsed: Meter = meter.to_string().parse().unwrap();
            proptest::prop_assert_eq!(reparsed, meter);
        }
    }
}
