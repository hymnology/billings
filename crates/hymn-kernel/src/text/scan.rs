//! # `text::scan` — metrical scanning (EPIC-01)
//!
//! The kernel's first total validation function: does every stanza match the
//! declared [`Meter`]? Scanning **reports** violations and
//! never panics, never "fixes". An empty result means the text scans clean.

use super::HymnText;
use super::meter::Meter;

/// A way in which a [`HymnText`] fails to scan against its declared meter.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ScanViolation {
    /// A stanza has the wrong number of lines for the meter.
    LineCount {
        /// Zero-based stanza index.
        stanza: usize,
        /// Lines the meter requires.
        expected: usize,
        /// Lines the stanza actually has.
        found: usize,
    },
    /// A line has the wrong syllable count for its position in the meter.
    Syllables {
        /// Zero-based stanza index.
        stanza: usize,
        /// Zero-based line index within the stanza.
        line: usize,
        /// Syllables the meter requires at this line.
        expected: usize,
        /// Syllables the line actually has.
        found: usize,
    },
    /// A stanza has no lines at all.
    EmptyStanza {
        /// Zero-based stanza index.
        stanza: usize,
    },
    /// The text declares [`Meter::Irregular`], so scanning is vacuous — said
    /// explicitly rather than silently returning "clean".
    IrregularUnchecked,
}

impl HymnText {
    /// Scan every stanza of `text` against its declared meter, returning all
    /// violations found (empty = scans clean). Total and pure: never panics.
    pub fn scan(&self) -> Vec<ScanViolation> {
        let signature = match &self.meter {
            Meter::Irregular => return vec![ScanViolation::IrregularUnchecked],
            Meter::Measured(signature) => signature,
        };
        let expected = signature.stanza_counts();

        let mut violations = Vec::new();
        for (s, stanza) in self.stanzas.iter().enumerate() {
            if stanza.lines.is_empty() {
                violations.push(ScanViolation::EmptyStanza { stanza: s });
                continue;
            }
            if stanza.lines.len() != expected.len() {
                violations.push(ScanViolation::LineCount {
                    stanza: s,
                    expected: expected.len(),
                    found: stanza.lines.len(),
                });
            }
            for (l, line) in stanza.lines.iter().enumerate() {
                let Some(&want) = expected.get(l) else { break };
                let want = usize::from(want);
                let found = line.syllable_count();
                if found != want {
                    violations.push(ScanViolation::Syllables {
                        stanza: s,
                        line: l,
                        expected: want,
                        found,
                    });
                }
            }
        }
        violations
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures;
    use super::super::{Line, Syllable};
    use super::*;

    #[test]
    fn amazing_grace_scans_clean() {
        assert_eq!(HymnText::scan(&fixtures::amazing_grace()), vec![]);
    }

    #[test]
    fn seven_syllable_line_in_cm_reported() {
        let mut ag = fixtures::amazing_grace();
        // Drop "sound": line 0 now has 7 syllables where CM wants 8.
        ag.stanzas[0].lines[0].syllables.pop();
        assert_eq!(
            ag.scan(),
            vec![ScanViolation::Syllables {
                stanza: 0,
                line: 0,
                expected: 8,
                found: 7,
            }]
        );
    }

    #[test]
    fn stanza_line_count_mismatch_reported() {
        let mut ag = fixtures::amazing_grace();
        // A fifth line where CM wants four.
        ag.stanzas[0].lines.push(Line {
            syllables: vec![Syllable::word("extra")],
        });
        assert!(ag.scan().contains(&ScanViolation::LineCount {
            stanza: 0,
            expected: 4,
            found: 5,
        }));
    }

    #[test]
    fn empty_stanza_reported() {
        let mut ag = fixtures::amazing_grace();
        ag.stanzas[0].lines.clear();
        assert_eq!(ag.scan(), vec![ScanViolation::EmptyStanza { stanza: 0 }]);
    }

    #[test]
    fn irregular_reports_unchecked() {
        let mut ag = fixtures::amazing_grace();
        ag.meter = Meter::Irregular;
        assert_eq!(ag.scan(), vec![ScanViolation::IrregularUnchecked]);
    }

    #[test]
    fn while_shepherds_watched_scans_clean() {
        assert_eq!(HymnText::scan(&fixtures::while_shepherds_watched()), vec![]);
    }

    #[test]
    fn syllable_count_above_255_reported_exactly() {
        // A pathological line with more syllables than a u8 can hold must report
        // its *true* count, not a value clamped to 255.
        let mut ag = fixtures::amazing_grace();
        ag.stanzas[0].lines[0].syllables = (0..256).map(|_| Syllable::word("la")).collect();
        assert!(ag.scan().contains(&ScanViolation::Syllables {
            stanza: 0,
            line: 0,
            expected: 8,
            found: 256,
        }));
    }
}
