//! The meter-compatibility rule table — the executable form of hymnody's
//! central constraint: a text and a tune fit only when the text's per-line
//! syllable pattern matches the tune's [lyric capacity].
//!
//! Compatibility is defined over two `Vec<u8>`s — the text's sung counts and
//! the tune's capacity — never string equality. Each rule below is named and
//! independently testable.
//!
//! [lyric capacity]: crate::tune::melody::Melody::lyric_capacity

use crate::text::HymnText;
use crate::text::meter::Meter;

/// How a text and tune *do* fit — the compatible outcomes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeterFit {
    /// Text sung-counts equal the tune capacity exactly.
    Exact,
    /// The text is a doubled form; the tune is played twice per stanza, and
    /// twice its capacity equals the text's stanza pattern.
    TuneDoubled,
}

/// How a text and tune *fail* to fit — the incompatible outcomes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MeterClash {
    /// The per-line counts simply don't match, in any allowed shape.
    CountMismatch {
        /// The counts the text needs sung (stanza, then refrain if any).
        expected: Vec<u8>,
        /// The tune's per-phrase capacity.
        capacity: Vec<u8>,
    },
    /// The tune covers the stanza but not the text's refrain lines.
    RefrainUncarried {
        /// The refrain's per-line syllable counts.
        refrain: Vec<u8>,
        /// The tune's per-phrase capacity.
        capacity: Vec<u8>,
    },
    /// The text declares an irregular meter; it can pair only by explicit
    /// override (see `PairingPolicy::Force`).
    IrregularNeedsForce,
}

impl core::fmt::Display for MeterClash {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MeterClash::CountMismatch { expected, capacity } => write!(
                f,
                "text counts {expected:?} do not match tune capacity {capacity:?}"
            ),
            MeterClash::RefrainUncarried { refrain, capacity } => write!(
                f,
                "tune capacity {capacity:?} does not carry the refrain {refrain:?}"
            ),
            MeterClash::IrregularNeedsForce => {
                f.write_str("an irregular meter can pair only with an explicit Force policy")
            }
        }
    }
}

impl core::error::Error for MeterClash {}

impl HymnText {
    /// The per-line syllable counts a text's refrain carries (empty if none).
    pub fn refrain_counts(&self) -> Vec<u8> {
        self.refrain
            .as_ref()
            .map(|r| {
                r.lines
                    .iter()
                    .map(|l| u8::try_from(l.syllable_count()).unwrap_or(u8::MAX))
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Meter {
    /// Decide whether a text's meter (plus any refrain) fits a tune's per-phrase
    /// `capacity`. Pure and total — the whole rule table in one function.
    ///
    /// Rules, in order:
    /// - **Irregular** — an irregular meter never fits mechanically.
    /// - **Exact** — stanza-plus-refrain counts equal the capacity.
    /// - **Doubled** — a refrain-free doubled text whose stanza pattern is the
    ///   capacity played twice.
    /// - **Refrain** — the tune matches the stanza but omits the refrain.
    /// - otherwise a plain **count mismatch**.
    pub fn fit(&self, refrain: &[u8], capacity: &[u8]) -> Result<MeterFit, MeterClash> {
        let stanza = match self {
            Meter::Irregular => return Err(MeterClash::IrregularNeedsForce),
            Meter::Measured(sig) => sig.stanza_counts(),
        };

        let mut full = stanza.clone();
        full.extend_from_slice(refrain);
        if capacity == full.as_slice() {
            return Ok(MeterFit::Exact);
        }

        if refrain.is_empty() && !capacity.is_empty() {
            let twice: Vec<u8> = capacity.iter().chain(capacity).copied().collect();
            if stanza == twice {
                return Ok(MeterFit::TuneDoubled);
            }
        }

        if !refrain.is_empty() && capacity == stanza.as_slice() {
            return Err(MeterClash::RefrainUncarried {
                refrain: refrain.to_vec(),
                capacity: capacity.to_vec(),
            });
        }

        Err(MeterClash::CountMismatch {
            expected: full,
            capacity: capacity.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn cm() -> Meter {
            "CM".parse().unwrap()
        }
    }

    #[test]
    fn exact_cm_over_cm_tune_ok() {
        assert_eq!(Fixture::cm().fit(&[], &[8, 6, 8, 6]), Ok(MeterFit::Exact));
    }

    #[test]
    fn exact_mismatch_rejected() {
        // A CM text over an LM (8.8.8.8) tune is a plain count mismatch.
        assert_eq!(
            Fixture::cm().fit(&[], &[8, 8, 8, 8]),
            Err(MeterClash::CountMismatch {
                expected: vec![8, 6, 8, 6],
                capacity: vec![8, 8, 8, 8],
            })
        );
    }

    #[test]
    fn doubled_text_over_single_tune_ok() {
        // An 8.7.8.7.D text sings to an 8.7.8.7 tune played twice.
        let cmd: Meter = "8.7.8.7.D".parse().unwrap();
        assert_eq!(cmd.fit(&[], &[8, 7, 8, 7]), Ok(MeterFit::TuneDoubled));
    }

    #[test]
    fn doubled_inverse_not_assumed() {
        // The inverse — a single 8.7.8.7 text over a doubled tune capacity — is
        // NOT auto-compatible.
        let single: Meter = "8.7.8.7".parse().unwrap();
        assert!(matches!(
            single.fit(&[], &[8, 7, 8, 7, 8, 7, 8, 7]),
            Err(MeterClash::CountMismatch { .. })
        ));
    }

    #[test]
    fn refrain_carried_is_exact() {
        // Tune capacity covers stanza (8.6.8.6) plus a two-line refrain (7.7).
        assert_eq!(
            Fixture::cm().fit(&[7, 7], &[8, 6, 8, 6, 7, 7]),
            Ok(MeterFit::Exact)
        );
    }

    #[test]
    fn refrain_missing_rejected() {
        // Text has a refrain the tune (stanza-only capacity) does not carry.
        assert_eq!(
            Fixture::cm().fit(&[7, 7], &[8, 6, 8, 6]),
            Err(MeterClash::RefrainUncarried {
                refrain: vec![7, 7],
                capacity: vec![8, 6, 8, 6],
            })
        );
    }

    #[test]
    fn irregular_needs_force() {
        assert_eq!(
            Meter::fit(&Meter::Irregular, &[], &[8, 6, 8, 6]),
            Err(MeterClash::IrregularNeedsForce)
        );
    }
}
