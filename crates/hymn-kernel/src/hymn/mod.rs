//! # `hymn` — pairing & validation (EPIC-03)
//!
//! Where the domain's central dynamic becomes executable: a [`Hymn`] is the
//! triple *text ⋈ tune @ arrangement* plus the syllable-to-note alignment that
//! makes it singable. A hymn is constructible only via [`Hymn::pair`], so an
//! incompatible one is unrepresentable downstream — the smart-constructor
//! pattern that makes this the kernel's trustworthy transition surface (the
//! seam EPIC-10's WIT world exposes).

use core::fmt;
use core::str::FromStr;

use crate::common::{Slug, SlugError};
use crate::text::HymnText;
use crate::text::meter::Meter;
use crate::tune::melody::Melody;
use crate::tune::{Arrangement, ArrangementId, Tune, TuneId, Voice};

pub mod alignment;
pub mod compat;
pub mod validate;

use alignment::{AlignError, Alignment, LineSplit};
use compat::MeterClash;

/// A validated slug identifying a [`Hymn`], e.g. `amazing-grace-azmon`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct HymnId(Slug);

impl HymnId {
    /// Validate `s` as a slug and construct.
    pub fn new(s: &str) -> Result<Self, SlugError> {
        Ok(HymnId(Slug::new(s)?))
    }
    /// The slug as a string slice.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl FromStr for HymnId {
    type Err = SlugError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for HymnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

/// How strictly [`Hymn::pair`] enforces compatibility. `Force` builds a hymn past the
/// meter gate (and past an alignment failure), recording *why*; the override is
/// then surfaced by [`Hymn::validate`], never hidden.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PairingPolicy {
    /// Reject any incompatibility.
    Strict,
    /// Build anyway, recording a justification (e.g. an irregular-meter carol
    /// whose counts nonetheless align, like STILLE NACHT with its text).
    Force {
        /// The recorded reason for overriding the gate.
        reason: String,
    },
}

/// The corpus form of a pairing: the id-triple plus policy, as authored in a
/// `corpus/pairings/*.yaml` file. It is *not* a [`Hymn`] — adapters
/// (EPIC-07/08) load the three referenced aggregates and call [`Hymn::pair`] to
/// realize one with its `splits`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PairingRecord {
    /// The hymn id this pairing will produce.
    pub id: HymnId,
    /// The text to pair, by id.
    pub text: crate::text::TextId,
    /// The tune to pair, by id.
    pub tune: TuneId,
    /// The arrangement to use, by id.
    pub arrangement: ArrangementId,
    /// How strictly to pair.
    pub policy: PairingPolicy,
    /// Authored note splits for lines that do not fit the tune mechanically.
    /// Empty for most pairings.
    pub splits: Vec<LineSplit>,
}

/// Why a [`Hymn::pair`] attempt failed. Incompatibility is a value, never a panic.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PairError {
    /// The text's meter and the tune's capacity do not fit.
    MeterMismatch {
        /// The text's declared meter.
        text: Meter,
        /// The tune's per-phrase capacity.
        capacity: Vec<u8>,
    },
    /// The arrangement sets a different tune than the one supplied.
    ArrangementNotOfTune {
        /// The arrangement's id.
        arrangement: ArrangementId,
        /// The tune it actually sets.
        arrangement_tune: TuneId,
        /// The tune supplied to `pair`.
        tune: TuneId,
    },
    /// The text has a refrain the tune does not carry.
    RefrainMismatch,
    /// A stanza cannot be aligned to the tune (under `Strict`).
    UnalignableStanza {
        /// Zero-based stanza index.
        stanza: usize,
        /// Why it failed.
        detail: AlignError,
    },
}

impl fmt::Display for PairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PairError::MeterMismatch { text, capacity } => {
                write!(
                    f,
                    "text meter {text} does not fit tune capacity {capacity:?}"
                )
            }
            PairError::ArrangementNotOfTune {
                arrangement,
                arrangement_tune,
                tune,
            } => write!(
                f,
                "arrangement {arrangement} sets tune {arrangement_tune}, not {tune}"
            ),
            PairError::RefrainMismatch => {
                f.write_str("the text has a refrain the tune does not carry")
            }
            PairError::UnalignableStanza { stanza, detail } => {
                write!(f, "stanza {stanza} cannot be aligned: {detail}")
            }
        }
    }
}

impl core::error::Error for PairError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            PairError::UnalignableStanza { detail, .. } => Some(detail),
            _ => None,
        }
    }
}

/// The **Hymn** aggregate: *text ⋈ tune @ arrangement* plus alignment. Its
/// fields are private and there is no other public constructor, so every
/// `Hymn` value in existence came through [`Hymn::pair`] and is compatible by
/// construction (any *forced* pairing carries its reason for [`validate`]).
///
/// [`validate`]: Hymn::validate
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hymn {
    id: HymnId,
    text: HymnText,
    tune: Tune,
    arrangement: Arrangement,
    alignment: Alignment,
    policy: PairingPolicy,
    splits: Vec<LineSplit>,
}

impl Hymn {
    /// The hymn's identity.
    pub fn id(&self) -> &HymnId {
        &self.id
    }
    /// The paired text.
    pub fn text(&self) -> &HymnText {
        &self.text
    }
    /// The paired tune.
    pub fn tune(&self) -> &Tune {
        &self.tune
    }
    /// The paired arrangement.
    pub fn arrangement(&self) -> &Arrangement {
        &self.arrangement
    }
    /// The computed syllable-to-note alignment.
    pub fn alignment(&self) -> &Alignment {
        &self.alignment
    }
    /// The pairing policy (records a forced override, if any).
    pub fn policy(&self) -> &PairingPolicy {
        &self.policy
    }
    /// The authored note splits the alignment used.
    pub fn splits(&self) -> &[LineSplit] {
        &self.splits
    }

    /// One chorister's page: the melody a voice sings plus the syllables it
    /// carries — EPIC-02's projection composed with this EPIC's alignment.
    /// `None` if the arrangement has no such voice.
    pub fn part(&self, voice: Voice) -> Option<PartView<'_>> {
        let melody = self.arrangement.part(voice)?;
        Some(PartView {
            hymn: self,
            voice,
            melody,
        })
    }
}

/// A single voice's view of a hymn: its melody and the aligned syllables it
/// sings.
#[derive(Clone, Copy, Debug)]
pub struct PartView<'a> {
    hymn: &'a Hymn,
    voice: Voice,
    melody: &'a Melody,
}

impl<'a> PartView<'a> {
    /// Which voice this is.
    pub fn voice(&self) -> Voice {
        self.voice
    }

    /// This voice's melody.
    pub fn melody(&self) -> &'a Melody {
        self.melody
    }

    /// The syllables this part carries in a stanza, in singing order. Resolves
    /// the alignment's spans against the text; out-of-range refs are skipped
    /// (they cannot arise from a `pair`-built hymn).
    pub fn stanza_syllables(&self, stanza: usize) -> Vec<&'a crate::text::Syllable> {
        let Some(stanza_alignment) = self.hymn.alignment.stanzas.get(stanza) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for line_spans in &stanza_alignment.phrases {
            for span in line_spans {
                let r = span.syllable;
                if let Some(syllable) = self
                    .hymn
                    .text
                    .stanzas
                    .get(r.stanza)
                    .and_then(|s| s.lines.get(r.line))
                    .and_then(|l| l.syllables.get(r.index))
                {
                    out.push(syllable);
                }
            }
        }
        out
    }
}

impl Hymn {
    /// Construct a [`Hymn`] from a text, a tune, and one of the tune's
    /// arrangements. The only way to make a `Hymn`.
    ///
    /// The steps, in order: the arrangement must set this tune; the text's meter
    /// (plus any refrain) must fit the tune's capacity (unless `Force`); and every
    /// stanza must align (unless `Force`, which stores an empty alignment for
    /// [`validate`] to surface).
    ///
    /// [`validate`]: Hymn::validate
    pub fn pair(
        id: HymnId,
        text: HymnText,
        tune: Tune,
        arrangement: Arrangement,
        policy: PairingPolicy,
    ) -> Result<Hymn, PairError> {
        Self::pair_with_splits(id, text, tune, arrangement, policy, Vec::new())
    }

    /// Like [`Hymn::pair`], but the lines `splits` names take the authored
    /// note split instead of the mechanical one (see [`LineSplit`]). A bad
    /// split is an alignment failure: an error under `Strict`, surfaced by
    /// [`validate`] under `Force`.
    ///
    /// [`validate`]: Hymn::validate
    pub fn pair_with_splits(
        id: HymnId,
        text: HymnText,
        tune: Tune,
        arrangement: Arrangement,
        policy: PairingPolicy,
        splits: Vec<LineSplit>,
    ) -> Result<Hymn, PairError> {
        if arrangement.tune != tune.id {
            return Err(PairError::ArrangementNotOfTune {
                arrangement: arrangement.id.clone(),
                arrangement_tune: arrangement.tune.clone(),
                tune: tune.id.clone(),
            });
        }

        let capacity = tune.melody.lyric_capacity();
        let refrain = text.refrain_counts();
        if let Err(clash) = text.meter.fit(&refrain, &capacity) {
            match policy {
                PairingPolicy::Force { .. } => {} // bypass the gate; surfaced by validate
                PairingPolicy::Strict => {
                    return Err(match clash {
                        MeterClash::RefrainUncarried { .. } => PairError::RefrainMismatch,
                        MeterClash::CountMismatch { capacity, .. } => PairError::MeterMismatch {
                            text: text.meter.clone(),
                            capacity,
                        },
                        MeterClash::IrregularNeedsForce => PairError::MeterMismatch {
                            text: text.meter.clone(),
                            capacity,
                        },
                    });
                }
            }
        }

        let alignment = match Alignment::of_with_splits(&text, &tune.melody, &splits) {
            Ok(alignment) => alignment,
            Err((stanza, detail)) => match policy {
                // Force means "build anyway"; the unalignable stanza is surfaced by
                // validate rather than blocking construction.
                PairingPolicy::Force { .. } => Alignment::default(),
                PairingPolicy::Strict => {
                    return Err(PairError::UnalignableStanza { stanza, detail });
                }
            },
        };

        Ok(Hymn {
            id,
            text,
            tune,
            arrangement,
            alignment,
            policy,
            splits,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::validate::Violation;
    use super::*;
    use crate::text::scan::ScanViolation;
    use crate::tune::{ArrangementViolation, Voice};

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn hid(s: &str) -> HymnId {
            HymnId::new(s).unwrap()
        }

        fn well_formed() -> Hymn {
            Hymn::pair(
                Self::hid("amazing-grace-azmon"),
                HymnText::amazing_grace(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }
    }

    // --- Phase 3a: pair() and the 2x2 fixture matrix ---

    #[test]
    fn hymn_hymn_pair_with_splits_pairs_strict_and_validates_clean() {
        // Line 0 loses a syllable; the split gives syllable 3 two notes, so
        // alignment holds. The scan still flags the short line.
        let mut text = HymnText::amazing_grace();
        text.stanzas[0].lines[0].syllables.pop();
        let split = alignment::LineSplit {
            stanza: 0,
            line: 0,
            notes: vec![1, 1, 2, 1, 1, 1, 1],
        };
        assert!(
            Hymn::pair(
                Fixture::hid("short-line"),
                text.clone(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .is_err()
        );
        let hymn = Hymn::pair_with_splits(
            Fixture::hid("short-line"),
            text,
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
            vec![split],
        )
        .unwrap();
        assert_eq!(hymn.alignment().stanzas[0].phrases[0].len(), 7);
        assert!(
            !hymn
                .validate()
                .iter()
                .any(|v| matches!(v, Violation::Alignment { .. }))
        );
    }

    #[test]
    fn strict_pair_accepts_text_whose_refrain_the_tune_carries() {
        // Tune capacity 8.6.8.6.8.6 = CM stanza + an 8.6 refrain: the meter
        // check says Exact, so Strict pairing must succeed too (the
        // `TextTexture::fits` ⇔ `pair(Strict).is_ok()` invariant).
        let mut text = HymnText::amazing_grace();
        let refrain_lines = text.stanzas[0].lines[..2].to_vec();
        text.refrain = Some(crate::text::Refrain {
            lines: refrain_lines,
        });
        let mut tune = Tune::azmon();
        let extra = tune.melody.phrases[..2].to_vec();
        tune.melody.phrases.extend(extra);

        let hymn = Hymn::pair(
            Fixture::hid("amazing-grace-refrain"),
            text,
            tune,
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
        );

        assert!(hymn.is_ok(), "{hymn:?}");
    }

    #[test]
    fn amazing_grace_to_azmon_pairs() {
        let hymn = Hymn::pair(
            Fixture::hid("amazing-grace-azmon"),
            HymnText::amazing_grace(),
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
        );
        assert!(hymn.is_ok());
    }

    #[test]
    fn while_shepherds_to_azmon_pairs() {
        // The many-texts-one-tune case: a second CM text sings to AZMON too.
        let hymn = Hymn::pair(
            Fixture::hid("while-shepherds-azmon"),
            HymnText::while_shepherds_watched(),
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
        );
        assert!(hymn.is_ok());
    }

    #[test]
    fn full_two_by_two_matrix_all_pair() {
        // 2 texts x 2 tunes, every CM-vs-CM cell compatible: the many-to-many
        // dynamic under test. Each tune is paired with an arrangement of itself.
        type TextCell = (&'static str, fn() -> crate::text::HymnText);
        type TuneCell = (
            &'static str,
            fn() -> crate::tune::Tune,
            fn() -> crate::tune::Arrangement,
        );
        let texts: [TextCell; 2] = [
            ("amazing-grace", HymnText::amazing_grace),
            ("while-shepherds", HymnText::while_shepherds_watched),
        ];
        let tunes: [TuneCell; 2] = [
            ("azmon", Tune::azmon, Arrangement::azmon_satb),
            (
                "winchester-old",
                Tune::winchester_old,
                Arrangement::winchester_old_unison,
            ),
        ];

        for (t_slug, text) in texts {
            for (u_slug, tune, arr) in tunes {
                let hymn = Hymn::pair(
                    Fixture::hid(&format!("{t_slug}-{u_slug}")),
                    text(),
                    tune(),
                    arr(),
                    PairingPolicy::Strict,
                );
                assert!(hymn.is_ok(), "{t_slug} x {u_slug} should pair: {hymn:?}");
            }
        }
    }

    #[test]
    fn arrangement_not_of_tune_is_error() {
        // Pair AZMON the tune with WINCHESTER OLD's arrangement.
        let err = Hymn::pair(
            Fixture::hid("mismatched"),
            HymnText::amazing_grace(),
            Tune::azmon(),
            Arrangement::winchester_old_unison(),
            PairingPolicy::Strict,
        )
        .unwrap_err();
        assert!(matches!(err, PairError::ArrangementNotOfTune { .. }));
    }

    #[test]
    fn mismatch_is_error_not_panic() {
        // A CM text declared as LM cannot fit an AZMON (CM) tune.
        let mut ag = HymnText::amazing_grace();
        ag.meter = "LM".parse().unwrap();
        let err = Hymn::pair(
            Fixture::hid("bad-meter"),
            ag,
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
        )
        .unwrap_err();
        assert!(matches!(
            err,
            PairError::MeterMismatch {
                capacity,
                ..
            } if capacity == vec![8, 6, 8, 6]
        ));
    }

    #[test]
    fn force_records_reason() {
        // An irregular-meter text whose counts nonetheless align: Strict rejects
        // it, Force builds it and records why.
        let mut carol = HymnText::amazing_grace();
        carol.meter = crate::text::meter::Meter::Irregular;

        assert!(matches!(
            Hymn::pair(
                Fixture::hid("forced"),
                carol.clone(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            ),
            Err(PairError::MeterMismatch { .. })
        ));

        let hymn = Hymn::pair(
            Fixture::hid("forced"),
            carol,
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Force {
                reason: "carol sung to AZMON by long custom".to_owned(),
            },
        )
        .unwrap();
        assert!(matches!(hymn.policy(), PairingPolicy::Force { .. }));
    }

    // --- Phase 3b: validate() taxonomy, every variant mutation-tested ---

    #[test]
    fn well_formed_hymn_validates_clean() {
        assert_eq!(Fixture::well_formed().validate(), vec![]);
    }

    #[test]
    fn validate_surfaces_text_scan_and_forced_pairing() {
        // A forced irregular pairing: validate surfaces both the vacuous scan
        // (Text) and the forced override.
        let mut carol = HymnText::amazing_grace();
        carol.meter = crate::text::meter::Meter::Irregular;
        let hymn = Hymn::pair(
            Fixture::hid("forced"),
            carol,
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Force {
                reason: "custom".to_owned(),
            },
        )
        .unwrap();
        let violations = hymn.validate();
        assert!(violations.contains(&Violation::Text(ScanViolation::IrregularUnchecked)));
        assert!(violations.iter().any(|v| matches!(
            v,
            Violation::ForcedPairing { reason } if reason == "custom"
        )));
    }

    #[test]
    fn validate_surfaces_arrangement_violation() {
        // Break the arrangement (drop a bass phrase) before pairing; pair still
        // succeeds (it checks text-vs-tune), and validate catches the arrangement.
        let mut broken = Arrangement::azmon_satb();
        let mut bass = broken.part(Voice::Bass).unwrap().clone();
        bass.phrases.pop();
        broken.voices = broken.voices.with(Voice::Bass, bass);

        let hymn = Hymn::pair(
            Fixture::hid("h"),
            HymnText::amazing_grace(),
            Tune::azmon(),
            broken,
            PairingPolicy::Strict,
        )
        .unwrap();
        assert!(hymn.validate().iter().any(|v| matches!(
            v,
            Violation::Arrangement(ArrangementViolation::PhraseCountMismatch { .. })
        )));
    }

    #[test]
    fn validate_surfaces_alignment_violation() {
        // Force a text with a surplus syllable: pair stores an empty alignment,
        // and validate re-runs the alignment and reports the failure.
        let mut ag = HymnText::amazing_grace();
        ag.stanzas[0].lines[0]
            .syllables
            .push(crate::text::Syllable::word("extra"));
        let hymn = Hymn::pair(
            Fixture::hid("h"),
            ag,
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Force {
                reason: "test".to_owned(),
            },
        )
        .unwrap();
        assert!(hymn.validate().iter().any(|v| matches!(
            v,
            Violation::Alignment {
                stanza: 0,
                detail: AlignError::SyllableCountMismatch { .. }
            }
        )));
    }

    #[test]
    fn validate_surfaces_rights_incoherence() {
        // A public-domain text and tune under a copyrighted arrangement.
        let mut arr = Arrangement::azmon_satb();
        arr.rights = crate::common::Rights::Copyrighted {
            holder: "Hope Publishing".to_owned(),
        };
        let hymn = Hymn::pair(
            Fixture::hid("h"),
            HymnText::amazing_grace(),
            Tune::azmon(),
            arr,
            PairingPolicy::Strict,
        )
        .unwrap();
        assert!(hymn.validate().contains(&Violation::RightsIncoherent));
    }

    // --- Phase 3c: part() composes projection + alignment ---

    #[test]
    fn alto_part_carries_stanza_one_syllables_exactly() {
        let hymn = Fixture::well_formed();
        let alto = hymn.part(Voice::Alto).expect("alto present");
        let carried: Vec<&str> = alto
            .stanza_syllables(0)
            .iter()
            .map(|s| s.text.as_str())
            .collect();

        // Exactly the syllables of Amazing Grace stanza 1, in order.
        let ag = HymnText::amazing_grace();
        let expected: Vec<&str> = ag.stanzas[0]
            .lines
            .iter()
            .flat_map(|l| l.syllables.iter())
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(carried, expected);
        assert_eq!(carried.len(), 28); // 8 + 6 + 8 + 6
    }

    #[test]
    fn part_projects_the_requested_voice() {
        let hymn = Fixture::well_formed();
        let tenor = hymn.part(Voice::Tenor).unwrap();
        assert_eq!(tenor.voice(), Voice::Tenor);
        assert_eq!(Some(tenor.melody()), hymn.arrangement().part(Voice::Tenor));
    }

    #[test]
    fn pair_error_displays_and_chains_to_align_error() {
        let e = PairError::UnalignableStanza {
            stanza: 2,
            detail: AlignError::NoPhrases,
        };
        assert_eq!(
            e.to_string(),
            "stanza 2 cannot be aligned: the tune has no phrases to align against"
        );
        // The std::error::Error chain reaches the inner AlignError.
        let source = core::error::Error::source(&e).expect("has a source");
        assert_eq!(
            source.to_string(),
            "the tune has no phrases to align against"
        );
    }

    #[test]
    fn unison_arrangement_has_no_inner_voices() {
        let hymn = Hymn::pair(
            Fixture::hid("ws-winchester"),
            HymnText::while_shepherds_watched(),
            Tune::winchester_old(),
            Arrangement::winchester_old_unison(),
            PairingPolicy::Strict,
        )
        .unwrap();
        assert!(hymn.part(Voice::Soprano).is_some());
        assert!(hymn.part(Voice::Tenor).is_none());
    }
}
