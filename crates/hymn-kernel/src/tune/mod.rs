//! # `tune` — the music side of hymnody (EPIC-02)
//!
//! A [`Tune`] is a named melodic identity (NICAEA, WINCHESTER OLD); an
//! `Arrangement` is one harmonized setting of it. Aggregates reference each
//! other by id, never by value, so each is independently loadable.

use core::fmt;
use core::str::FromStr;

use crate::common::{Slug, SlugError};

pub mod duration;
pub mod melody;
pub mod pitch;

#[cfg(test)]
pub mod fixtures;

use duration::{Dur, Key, TimeSig};
use melody::Melody;
use pitch::{Interval, TransposeError};

// Provenance vocabulary lives in `common`; re-exported here so tune's public
// paths (`hymn_kernel::tune::Rights`, etc.) mirror EPIC-01's `text` module.
pub use crate::common::{Credit, CreditRole, PdBasis, Rights, SourceRef, YearRange};

/// A validated slug identifying a [`Tune`], e.g. `winchester-old`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TuneId(Slug);

/// A validated slug identifying an arrangement, e.g. `winchester-old-satb`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ArrangementId(Slug);

macro_rules! slug_newtype {
    ($ty:ident) => {
        impl $ty {
            /// Validate `s` as a slug and construct.
            pub fn new(s: &str) -> Result<Self, SlugError> {
                Ok($ty(Slug::new(s)?))
            }
            /// The slug as a string slice.
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }
        impl FromStr for $ty {
            type Err = SlugError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.0.as_str())
            }
        }
    };
}
slug_newtype!(TuneId);
slug_newtype!(ArrangementId);

/// A tune's traditional name, displayed in small caps by convention
/// (NICAEA, WINCHESTER OLD). A free string; the uppercase convention is not
/// enforced here.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TuneName(String);

impl TuneName {
    /// Wrap a name string.
    pub fn new(name: impl Into<String>) -> Self {
        TuneName(name.into())
    }
    /// The name as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TuneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// ---------------------------------------------------------------------------
// The Tune aggregate (Phase 3a): a named melodic identity.
// ---------------------------------------------------------------------------

/// The **Tune** aggregate: a named melodic identity (NICAEA, AZMON) with its own
/// composer/source lineage, independent of any text or harmonization. The
/// melody is the canonical (usually soprano) line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tune {
    /// Stable slug identity.
    pub id: TuneId,
    /// The traditional name (small caps by convention).
    pub name: TuneName,
    /// The canonical melody line.
    pub melody: Melody,
    /// Who composed it (may be multiple, or empty for anonymous/traditional).
    pub composer: Vec<Credit>,
    /// Where the tune was found.
    pub origin: Vec<SourceRef>,
    /// Rights state.
    pub rights: Rights,
}

impl Tune {
    /// Syllable-bearing note count per phrase — the tune's lyric capacity,
    /// the shape EPIC-03 compares against a text's `stanza_counts` to check
    /// meter compatibility.
    pub fn lyric_capacity(&self) -> Vec<u8> {
        self.melody.lyric_capacity()
    }
}

// ---------------------------------------------------------------------------
// The Arrangement aggregate (Phase 3b): one harmonized setting of a tune.
// ---------------------------------------------------------------------------

/// One SATB voice. Declaration order is score order (top to bottom), so the
/// derived `Ord` sorts a voicing into Soprano→Alto→Tenor→Bass.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Voice {
    /// The top line (usually the tune).
    Soprano,
    /// The second line.
    Alto,
    /// The third line.
    Tenor,
    /// The bottom line.
    Bass,
}

impl fmt::Display for Voice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Voice::Soprano => "soprano",
            Voice::Alto => "alto",
            Voice::Tenor => "tenor",
            Voice::Bass => "bass",
        })
    }
}

/// A set of voices, each a [`Melody`]. Modeled as an ordered map (not four hard
/// fields) so unison and two-part settings are equally representable. Voices are
/// kept in score order.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Voicing {
    voices: Vec<(Voice, Melody)>,
}

impl Voicing {
    /// An empty voicing.
    pub fn new() -> Voicing {
        Voicing { voices: Vec::new() }
    }

    /// Set a voice's melody (replacing any existing one for that voice) and
    /// return the voicing, keeping voices in score order. Builder-style.
    pub fn with(mut self, voice: Voice, melody: Melody) -> Voicing {
        match self.voices.iter_mut().find(|(v, _)| *v == voice) {
            Some(slot) => slot.1 = melody,
            None => self.voices.push((voice, melody)),
        }
        self.voices.sort_by_key(|(v, _)| *v);
        self
    }

    /// The melody for a voice, if present.
    pub fn get(&self, voice: Voice) -> Option<&Melody> {
        self.voices
            .iter()
            .find(|(v, _)| *v == voice)
            .map(|(_, m)| m)
    }

    /// The voices and their melodies, in score order.
    pub fn iter(&self) -> impl Iterator<Item = (Voice, &Melody)> {
        self.voices.iter().map(|(v, m)| (*v, m))
    }

    /// How many voices the setting has.
    pub fn len(&self) -> usize {
        self.voices.len()
    }

    /// Whether the voicing has no voices.
    pub fn is_empty(&self) -> bool {
        self.voices.is_empty()
    }
}

/// One printed line of music, all its staves together, as a source sets it. It
/// says where the source breaks its lines and pages, not what the music is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PrintedSystem {
    /// The page it is on, counted from 1.
    pub page: u32,
    /// How long each of its measures lasts. A measure that was read wrongly can
    /// be shorter or longer than the time signature asks for.
    pub measures: Vec<Dur>,
}

/// A way an [`Arrangement`] is not well-formed. A homophonic SATB setting is
/// note-against-note, so every voice must agree on phrase count and total
/// duration; a voicing must also be non-empty.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ArrangementViolation {
    /// The voicing has no voices at all.
    EmptyVoicing,
    /// A voice has a different number of phrases than the reference (top) voice.
    PhraseCountMismatch {
        /// The offending voice.
        voice: Voice,
        /// The reference voice's phrase count.
        expected: usize,
        /// This voice's phrase count.
        found: usize,
    },
    /// A voice's total duration differs from the reference (top) voice's.
    DurationMismatch {
        /// The offending voice.
        voice: Voice,
        /// The reference voice's total duration.
        expected: Dur,
        /// This voice's total duration.
        found: Dur,
    },
    /// A voice's exact total duration does not fit in a [`Dur`], so it cannot
    /// be compared with the other voices.
    DurationOverflow {
        /// The offending voice.
        voice: Voice,
    },
    /// The pickup is empty, or is not shorter than one full bar.
    PickupOutOfRange {
        /// The declared pickup.
        pickup: Dur,
        /// The time signature that sets the bar length.
        time: TimeSig,
    },
    /// A double bar does not stand between two phrases.
    DoubleBarOutOfRange {
        /// How many phrases come before it.
        after: usize,
        /// How many phrases the setting has.
        phrases: usize,
    },
}

/// The **Arrangement** aggregate: one concrete setting of a tune — a
/// harmonization in a key and voicing by an arranger. References its tune by
/// [`TuneId`], never by value, so each aggregate loads independently.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Arrangement {
    /// Stable slug identity.
    pub id: ArrangementId,
    /// The tune this sets (one tune → many arrangements).
    pub tune: TuneId,
    /// The key.
    pub key: Key,
    /// The time signature.
    pub time: TimeSig,
    /// The pickup (upbeat, anacrusis): how much music comes before the first
    /// bar line. `None` when the setting starts on beat one.
    pub pickup: Option<Dur>,
    /// The voices.
    pub voices: Voicing,
    /// Where a thin double bar stands inside the music: each number is how many
    /// phrases come before it.
    pub double_bars: Vec<usize>,
    /// Who arranged it.
    pub arranger: Vec<Credit>,
    /// Rights state.
    pub rights: Rights,
}

impl Arrangement {
    /// One chorister's view of the setting: the melody a single voice sings.
    /// The kernel's projection invariant.
    pub fn part(&self, voice: Voice) -> Option<&Melody> {
        self.voices.get(voice)
    }

    /// Transpose the whole setting — every voice and the key — by a spelled
    /// interval, preserving spelling. Pure.
    ///
    /// # Errors
    ///
    /// The first [`TransposeError`] from the key or a voice: some note or the
    /// tonic would need more than two sharps or flats.
    pub fn transpose(&self, by: Interval) -> Result<Arrangement, TransposeError> {
        let mut voices = Voicing::new();
        for (voice, melody) in self.voices.iter() {
            voices = voices.with(voice, melody.transpose(by)?);
        }
        Ok(Arrangement {
            id: self.id.clone(),
            tune: self.tune.clone(),
            key: Key {
                tonic: self.key.tonic.transpose(by)?,
                mode: self.key.mode,
            },
            time: self.time,
            pickup: self.pickup,
            voices,
            double_bars: self.double_bars.clone(),
            arranger: self.arranger.clone(),
            rights: self.rights.clone(),
        })
    }

    /// Check well-formedness: the voicing is non-empty and every voice agrees
    /// with the top (reference) voice on phrase count and total duration. A
    /// pickup, when there is one, is longer than nothing and shorter than a bar.
    /// A double bar stands between two phrases. Returns every violation found; an empty vec means well-formed.
    pub fn check(&self) -> Vec<ArrangementViolation> {
        let mut violations = Vec::new();
        if let Some(pickup) = self.pickup
            && (pickup == Dur::zero() || self.time.bar().is_none_or(|bar| pickup >= bar))
        {
            violations.push(ArrangementViolation::PickupOutOfRange {
                pickup,
                time: self.time,
            });
        }
        let mut voices = self.voices.iter();
        let Some((ref_voice, reference)) = voices.next() else {
            violations.push(ArrangementViolation::EmptyVoicing);
            return violations;
        };
        let ref_phrases = reference.phrases.len();
        let is_outside = |after: &&usize| **after == 0 || **after >= ref_phrases;
        for &after in self.double_bars.iter().filter(is_outside) {
            violations.push(ArrangementViolation::DoubleBarOutOfRange {
                after,
                phrases: ref_phrases,
            });
        }
        let ref_dur = reference.duration();
        if ref_dur.is_none() {
            violations.push(ArrangementViolation::DurationOverflow { voice: ref_voice });
        }
        for (voice, melody) in voices {
            if melody.phrases.len() != ref_phrases {
                violations.push(ArrangementViolation::PhraseCountMismatch {
                    voice,
                    expected: ref_phrases,
                    found: melody.phrases.len(),
                });
            }
            match (melody.duration(), ref_dur) {
                (None, _) => {
                    violations.push(ArrangementViolation::DurationOverflow { voice });
                }
                (Some(found), Some(expected)) if found != expected => {
                    violations.push(ArrangementViolation::DurationMismatch {
                        voice,
                        expected,
                        found,
                    });
                }
                // Equal, or the reference itself overflowed (reported above).
                _ => {}
            }
        }
        violations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tune_id_wraps_slug_grammar() {
        assert_eq!(
            TuneId::new("winchester-old").unwrap().as_str(),
            "winchester-old"
        );
        assert_eq!(TuneId::new("NICAEA"), Err(SlugError::LeadingChar('N')));
    }

    #[test]
    fn tune_name_displays_verbatim() {
        assert_eq!(TuneName::new("WINCHESTER OLD").as_str(), "WINCHESTER OLD");
        assert_eq!(TuneName::new("NICAEA").to_string(), "NICAEA");
    }

    // --- Phase 3: aggregates ---

    #[test]
    fn azmon_capacity_is_cm() {
        // The tune's lyric capacity is Common Metre's stanza pattern, 8.6.8.6 —
        // the exact shape a CM text's `stanza_counts()` returns (EPIC-01), which
        // is what makes the EPIC-03 meter check a `Vec<u8>` comparison.
        let cm: crate::text::meter::Meter = "CM".parse().unwrap();
        let crate::text::meter::Meter::Measured(sig) = cm else {
            panic!("CM parses as a measured meter");
        };
        assert_eq!(Tune::azmon().lyric_capacity(), sig.stanza_counts());
        assert_eq!(Tune::azmon().lyric_capacity(), vec![8, 6, 8, 6]);
    }

    #[test]
    fn winchester_old_is_also_cm() {
        // The many-tunes side: a second, independent CM tune with the same
        // capacity, so both can carry the same CM text.
        assert_eq!(Tune::winchester_old().lyric_capacity(), vec![8, 6, 8, 6]);
    }

    #[test]
    fn well_formed_satb_passes_check() {
        assert_eq!(Arrangement::azmon_satb().check(), vec![]);
    }

    #[test]
    fn part_projects_tenor() {
        // The projection invariant: `part(Tenor)` yields exactly the tenor line.
        let arr = Arrangement::azmon_satb();
        let tenor = arr.part(Voice::Tenor).expect("tenor present");
        assert_eq!(tenor.lyric_capacity(), vec![8, 6, 8, 6]);
        // It is the tenor's melody, distinct from the soprano's.
        assert_ne!(Some(tenor), arr.part(Voice::Soprano));
        // A voice not in this setting projects to nothing.
        let unison = Arrangement {
            voices: Voicing::new().with(Voice::Soprano, Tune::azmon().melody),
            ..arr
        };
        assert_eq!(unison.part(Voice::Tenor), None);
    }

    #[test]
    fn transpose_arrangement_moves_all_voices() {
        // Up a major second: every voice's soprano-relative shape survives, the
        // key moves G -> A, and capacity (the EPIC-03 bridge) is unchanged.
        let arr = Arrangement::azmon_satb();
        let up = pitch::Interval {
            generic: 1,
            chroma: 2,
        };
        let moved = arr.transpose(up).unwrap();

        assert_eq!(moved.key.tonic.step, pitch::Step::A);
        assert_eq!(moved.key.tonic.alter, 0);
        assert_eq!(moved.key.mode, duration::Mode::Major);

        for voice in [Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass] {
            let before = arr.part(voice).unwrap();
            let after = moved.part(voice).unwrap();
            assert_ne!(before, after, "{voice} should move");
            assert_eq!(
                after,
                &before.transpose(up).unwrap(),
                "{voice} moves by the interval"
            );
        }
        // Still well-formed after transposition.
        assert_eq!(moved.check(), vec![]);
    }

    #[test]
    fn tune_arrangement_transpose_fails_when_the_key_cannot_be_spelled() {
        // G major up an augmented unison by three semitones would need G♯♯♯.
        let arr = Arrangement::azmon_satb();
        let out = arr.transpose(pitch::Interval {
            generic: 0,
            chroma: 3,
        });
        assert!(matches!(out, Err(TransposeError::AlterOutOfRange { .. })));
    }

    #[test]
    fn voices_duration_agreement_violation() {
        // Drop the tenor's last note: it now runs short, so `check()` reports a
        // DurationMismatch against the soprano reference.
        let mut arr = Arrangement::azmon_satb();
        let mut tenor = arr.part(Voice::Tenor).unwrap().clone();
        tenor.phrases.last_mut().unwrap().events.pop();
        arr.voices = arr.voices.with(Voice::Tenor, tenor);

        let violations = arr.check();
        assert!(
            violations.iter().any(|v| matches!(
                v,
                ArrangementViolation::DurationMismatch {
                    voice: Voice::Tenor,
                    ..
                }
            )),
            "expected a tenor DurationMismatch, got {violations:?}"
        );
    }

    #[test]
    fn tune_arrangement_check_reports_a_voice_whose_duration_does_not_fit() {
        // The tenor gains two rests on large primes: its total cannot be held
        // exactly, so check() must say so rather than compare a wrong number.
        let mut arr = Arrangement::azmon_satb();
        let mut tenor = arr.part(Voice::Tenor).unwrap().clone();
        let last = tenor.phrases.last_mut().unwrap();
        last.events.push(melody::Event::Rest {
            dur: Dur::new(1, 4_294_967_291).unwrap(),
        });
        last.events.push(melody::Event::Rest {
            dur: Dur::new(1, 4_294_967_279).unwrap(),
        });
        arr.voices = arr.voices.with(Voice::Tenor, tenor);

        assert_eq!(
            arr.check(),
            vec![ArrangementViolation::DurationOverflow {
                voice: Voice::Tenor
            }]
        );
    }

    #[test]
    fn phrase_count_mismatch_violation() {
        // Drop the bass's last whole phrase: fewer phrases than the reference.
        let mut arr = Arrangement::azmon_satb();
        let mut bass = arr.part(Voice::Bass).unwrap().clone();
        bass.phrases.pop();
        arr.voices = arr.voices.with(Voice::Bass, bass);

        let violations = arr.check();
        assert!(
            violations.iter().any(|v| matches!(
                v,
                ArrangementViolation::PhraseCountMismatch {
                    voice: Voice::Bass,
                    expected: 4,
                    found: 3
                }
            )),
            "expected a bass PhraseCountMismatch, got {violations:?}"
        );
    }

    #[test]
    fn empty_voicing_violation() {
        let arr = Arrangement {
            voices: Voicing::new(),
            ..Arrangement::azmon_satb()
        };
        assert_eq!(arr.check(), vec![ArrangementViolation::EmptyVoicing]);
    }

    #[test]
    fn tune_arrangement_check_accepts_a_pickup_shorter_than_a_bar() {
        let arr = Arrangement {
            pickup: Some(Dur::quarter()),
            ..Arrangement::azmon_satb()
        };
        assert_eq!(arr.check(), vec![]);
    }

    #[test]
    fn tune_arrangement_check_rejects_a_pickup_that_is_empty_or_a_full_bar() {
        for pickup in [Dur::zero(), Dur::whole()] {
            let arr = Arrangement {
                pickup: Some(pickup),
                ..Arrangement::azmon_satb()
            };
            assert_eq!(
                arr.check(),
                vec![ArrangementViolation::PickupOutOfRange {
                    pickup,
                    time: arr.time
                }]
            );
        }
    }

    #[test]
    fn tune_arrangement_check_wants_double_bars_between_phrases() {
        let check = |double_bars: Vec<usize>| {
            Arrangement {
                double_bars,
                ..Arrangement::azmon_satb()
            }
            .check()
        };
        assert_eq!(check(vec![1, 3]), []);
        for after in [0, 4] {
            assert_eq!(
                check(vec![2, after]),
                [ArrangementViolation::DoubleBarOutOfRange { after, phrases: 4 }]
            );
        }
    }

    #[test]
    fn tune_arrangement_transpose_keeps_the_double_bars() {
        let arr = Arrangement {
            double_bars: vec![2],
            ..Arrangement::azmon_satb()
        };
        let up = Interval {
            generic: 1,
            chroma: 2,
        };
        assert_eq!(arr.transpose(up).unwrap().double_bars, [2]);
    }

    #[test]
    fn tune_arrangement_transpose_keeps_the_pickup() {
        let arr = Arrangement {
            pickup: Some(Dur::quarter()),
            ..Arrangement::azmon_satb()
        };
        let up = pitch::Interval {
            generic: 1,
            chroma: 2,
        };
        assert_eq!(arr.transpose(up).unwrap().pickup, Some(Dur::quarter()));
    }

    #[test]
    fn voicing_keeps_score_order_regardless_of_insertion() {
        // Insert out of order; iteration is still S, A, T, B.
        let m = Tune::azmon().melody;
        let v = Voicing::new()
            .with(Voice::Bass, m.clone())
            .with(Voice::Soprano, m.clone())
            .with(Voice::Tenor, m.clone())
            .with(Voice::Alto, m);
        let order: Vec<Voice> = v.iter().map(|(voice, _)| voice).collect();
        assert_eq!(
            order,
            vec![Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass]
        );
    }
}
