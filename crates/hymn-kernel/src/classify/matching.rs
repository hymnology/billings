//! **Matching** — the ingestion dedup hook. Ranks a candidate melody against a
//! caller-supplied list of known tunes by exact-then-fuzzy identity tiers.
//! Deliberately naive in v1 (exact, incipit-prefix, contour) — no edit
//! distance, no alignment; EPIC-07's triage metric decides if more is warranted.

use crate::tune::TuneId;
use crate::tune::melody::Melody;

use super::identity::{Contour, DegreeIncipit};

/// Minimum shared incipit length to count as a prefix match.
pub const MIN_PREFIX: usize = 4;

/// How well a candidate matches a known tune.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Match {
    /// Identical degree incipit.
    Exact,
    /// A shared incipit prefix of this length (`>= MIN_PREFIX`).
    IncipitPrefix(u8),
    /// Incipits differ, but the Parsons contour is identical.
    ContourOnly,
}

impl Match {
    /// A sortable strength: higher is a better match.
    fn strength(self) -> (u8, u8) {
        match self {
            Match::Exact => (3, 0),
            Match::IncipitPrefix(n) => (2, n),
            Match::ContourOnly => (1, 0),
        }
    }
}

impl Match {
    fn common_prefix_len<T: PartialEq>(a: &[T], b: &[T]) -> usize {
        a.iter().zip(b).take_while(|(x, y)| x == y).count()
    }

    /// Rank `candidate` against `known` (each `(id, incipit, contour)`), returning
    /// only the tunes that match at some tier, best match first. The candidate list
    /// is the caller's to assemble (the store/ingest layer owns retrieval).
    ///
    /// A melody with no notes matches nothing, and no known tune with an empty
    /// incipit is matched. A contour match needs at least one move, so two
    /// one-note melodies do not match on contour alone.
    pub fn rank(
        candidate: &Melody,
        known: &[(TuneId, DegreeIncipit, Contour)],
    ) -> Vec<(TuneId, Match)> {
        let cand_incipit = DegreeIncipit::of(candidate);
        let cand_contour = Contour::of(candidate);
        if cand_incipit.degrees().is_empty() {
            return Vec::new();
        }

        let mut out: Vec<(TuneId, Match)> = known
            .iter()
            .filter(|(_, incipit, _)| !incipit.degrees().is_empty())
            .filter_map(|(id, incipit, contour)| {
                let m = if *incipit == cand_incipit {
                    Some(Match::Exact)
                } else {
                    let prefix = Self::common_prefix_len(cand_incipit.degrees(), incipit.degrees());
                    if prefix >= MIN_PREFIX {
                        Some(Match::IncipitPrefix(prefix.min(usize::from(u8::MAX)) as u8))
                    } else if !cand_contour.moves().is_empty() && *contour == cand_contour {
                        Some(Match::ContourOnly)
                    } else {
                        None
                    }
                };
                m.map(|m| (id.clone(), m))
            })
            .collect();

        out.sort_by_key(|(_, m)| core::cmp::Reverse(m.strength()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::Tune;
    use crate::tune::pitch::Interval;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn known_of(tune: &Tune) -> (TuneId, DegreeIncipit, Contour) {
            (
                tune.id.clone(),
                DegreeIncipit::of(&tune.melody),
                Contour::of(&tune.melody),
            )
        }
    }

    #[test]
    fn exact_match_wins_even_across_transposition() {
        let azmon = Tune::azmon();
        let winchester = Tune::winchester_old();
        let known = [Fixture::known_of(&azmon), Fixture::known_of(&winchester)];

        // A rekeyed AZMON still matches AZMON exactly (incipit is invariant).
        let rekeyed = azmon
            .melody
            .transpose(Interval {
                generic: 1,
                chroma: 2,
            })
            .unwrap();
        let ranked = Match::rank(&rekeyed, &known);
        assert_eq!(ranked.first().unwrap().0.as_str(), "azmon");
        assert_eq!(ranked.first().unwrap().1, Match::Exact);
    }

    #[test]
    fn unrelated_melody_may_not_match_at_all() {
        use crate::tune::duration::Dur;
        use crate::tune::melody::{Event, Melody, Phrase};
        use crate::tune::pitch::{Pitch, Step};
        let single = Melody::new(vec![Phrase::new(vec![Event::Note {
            pitch: Pitch {
                step: Step::C,
                alter: 0,
                octave: 4,
            },
            dur: Dur::quarter(),
            tie: false,
            slur: crate::tune::melody::SlurFlag::None,
            fermata: false,
        }])]);
        let known = [Fixture::known_of(&Tune::azmon())];
        // One-note candidate: no 4-degree prefix, contour empty vs AZMON's — no match.
        assert!(Match::rank(&single, &known).is_empty());
    }

    #[test]
    fn classify_matching_match_rank_never_matches_an_empty_candidate() {
        // A failed OMR read can give a melody with no notes. Its incipit and
        // contour are empty, and it must not match a known empty tune.
        let empty = Melody::new(Vec::new());
        let id = TuneId::new("empty").unwrap();
        let known = [(id, DegreeIncipit::of(&empty), Contour::of(&empty))];
        assert!(Match::rank(&empty, &known).is_empty());
    }

    #[test]
    fn classify_matching_match_rank_needs_a_move_for_a_contour_match() {
        // Two one-note melodies on different degrees have equal (empty)
        // contours. That is no evidence of a match.
        use crate::tune::duration::Dur;
        use crate::tune::melody::{Event, Phrase, SlurFlag};
        use crate::tune::pitch::{Pitch, Step};
        let one = |step| {
            Melody::new(vec![Phrase::new(vec![Event::Note {
                pitch: Pitch {
                    step,
                    alter: 0,
                    octave: 4,
                },
                dur: Dur::quarter(),
                tie: false,
                slur: SlurFlag::None,
                fermata: false,
            }])])
        };
        // Each one-note melody codes as degree 1 of itself, so give the known
        // entry a different hand-built incipit with an empty contour.
        let known = [(
            TuneId::new("other").unwrap(),
            "5".parse::<DegreeIncipit>().unwrap(),
            Contour::of(&one(Step::G)),
        )];
        assert!(Match::rank(&one(Step::C), &known).is_empty());
    }
}
