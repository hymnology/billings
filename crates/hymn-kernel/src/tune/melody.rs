//! The melody event model: notes and rests, grouped into phrases, grouped into
//! a melody. The one operation that reaches across to the text domain is
//! [`Melody::lyric_capacity`] — the syllable-bearing note count per phrase,
//! whose shape matches `MeterSignature::stanza_counts` (EPIC-01) so EPIC-03 can
//! check meter compatibility by `Vec<u8>` comparison.

use super::duration::Dur;
use super::pitch::{Interval, Pitch, TransposeError};

/// How a note relates to a melisma slur — a slur binds several notes to one
/// syllable.
///
/// Only the [`SlurFlag::Continue`] notes are syllable continuations; both
/// [`SlurFlag::None`] and [`SlurFlag::Start`] begin a fresh syllable. (There is
/// no distinct "end" — the last `Continue` of a run is the end of the slur.)
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SlurFlag {
    /// A standalone note; it carries its own syllable.
    None,
    /// The first note under a slur; it carries the syllable for the melisma.
    Start,
    /// A note sung on the same syllable as the slur it continues.
    Continue,
}

/// A single melodic event: a pitched note or a rest, each with a duration.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Event {
    /// A sounded note.
    Note {
        /// The spelled pitch.
        pitch: Pitch,
        /// How long it sounds.
        dur: Dur,
        /// `true` when this note is tied *into the next note* (same pitch,
        /// sounded as one); the tied-into note bears no new syllable.
        tie: bool,
        /// This note's role in a melisma slur.
        slur: SlurFlag,
        /// A fermata (pause) sits over this note.
        fermata: bool,
    },
    /// A silence.
    Rest {
        /// How long the silence lasts.
        dur: Dur,
    },
}

impl Event {
    /// The event's duration, note or rest.
    pub fn dur(&self) -> Dur {
        match self {
            Event::Note { dur, .. } | Event::Rest { dur } => *dur,
        }
    }

    /// Transpose a note by a spelled interval; rests pass through unchanged.
    ///
    /// # Errors
    ///
    /// The note's [`TransposeError`] when its pitch cannot be spelled.
    pub fn transpose(&self, by: Interval) -> Result<Event, TransposeError> {
        Ok(match self {
            Event::Note {
                pitch,
                dur,
                tie,
                slur,
                fermata,
            } => Event::Note {
                pitch: pitch.transpose(by)?,
                dur: *dur,
                tie: *tie,
                slur: *slur,
                fermata: *fermata,
            },
            Event::Rest { dur } => Event::Rest { dur: *dur },
        })
    }
}

/// One musical phrase — a line of the tune, the unit that carries one line of
/// the stanza's text.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Phrase {
    /// The events, in order.
    pub events: Vec<Event>,
}

impl Phrase {
    /// Build a phrase from events.
    pub fn new(events: Vec<Event>) -> Phrase {
        Phrase { events }
    }

    /// The number of syllable-bearing notes: notes that are neither slur
    /// continuations nor tied-into continuations. Rests never count.
    ///
    /// Saturates at [`u8::MAX`] — hymn phrases are short, and the return type
    /// mirrors [`MeterSignature::stanza_counts`](crate::text::meter::MeterSignature::stanza_counts).
    pub fn lyric_capacity(&self) -> u8 {
        let mut count: u16 = 0;
        // Whether the *previous* note tied into this one.
        let mut prev_tie = false;
        for ev in &self.events {
            match ev {
                Event::Rest { .. } => prev_tie = false,
                Event::Note { tie, slur, .. } => {
                    let continuation = prev_tie || matches!(slur, SlurFlag::Continue);
                    if !continuation {
                        count = count.saturating_add(1);
                    }
                    prev_tie = *tie;
                }
            }
        }
        u8::try_from(count).unwrap_or(u8::MAX)
    }

    /// The total sounding length of the phrase (notes and rests summed), or
    /// `None` when the exact total does not fit in a [`Dur`].
    pub fn duration(&self) -> Option<Dur> {
        self.events
            .iter()
            .try_fold(Dur::zero(), |acc, ev| acc.checked_add(ev.dur()))
    }

    /// Transpose every note in the phrase by a spelled interval.
    ///
    /// # Errors
    ///
    /// The first note's [`TransposeError`] that cannot be spelled.
    pub fn transpose(&self, by: Interval) -> Result<Phrase, TransposeError> {
        Ok(Phrase {
            events: self
                .events
                .iter()
                .map(|e| e.transpose(by))
                .collect::<Result<_, _>>()?,
        })
    }
}

/// A whole melodic line: an ordered list of phrases.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Melody {
    /// The phrases, in order.
    pub phrases: Vec<Phrase>,
}

impl Melody {
    /// Build a melody from phrases.
    pub fn new(phrases: Vec<Phrase>) -> Melody {
        Melody { phrases }
    }

    /// Syllable-bearing note count per phrase — the bridge to the text domain.
    /// Matches the shape of `MeterSignature::stanza_counts` (EPIC-01).
    pub fn lyric_capacity(&self) -> Vec<u8> {
        self.phrases.iter().map(Phrase::lyric_capacity).collect()
    }

    /// The total length of the whole melody, or `None` when the exact total
    /// does not fit in a [`Dur`].
    pub fn duration(&self) -> Option<Dur> {
        self.phrases
            .iter()
            .try_fold(Dur::zero(), |acc, p| acc.checked_add(p.duration()?))
    }

    /// Transpose the whole melody by a spelled interval.
    ///
    /// # Errors
    ///
    /// The first note's [`TransposeError`] that cannot be spelled.
    pub fn transpose(&self, by: Interval) -> Result<Melody, TransposeError> {
        Ok(Melody {
            phrases: self
                .phrases
                .iter()
                .map(|p| p.transpose(by))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::pitch::Step;
    use super::*;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn note(step: Step, slur: SlurFlag, tie: bool) -> Event {
            Event::Note {
                pitch: Pitch {
                    step,
                    alter: 0,
                    octave: 4,
                },
                dur: Dur::quarter(),
                tie,
                slur,
                fermata: false,
            }
        }

        fn rest() -> Event {
            Event::Rest {
                dur: Dur::quarter(),
            }
        }

        // Phase 2b: lyric_capacity is invariant under transposition. This is the
        // EPIC-03 bridge — meter compatibility must not depend on key — so pin it
        // over arbitrary melodies (any spelling of note/rest, slur, and tie).
        fn arb_event() -> impl proptest::strategy::Strategy<Value = Event> {
            use proptest::prelude::*;
            prop_oneof![
                // notes: any pitch, any slur/tie flags
                (0i8..7, -2i8..=2, 2i8..=6, any::<bool>(), 0u8..3).prop_map(
                    |(step, alter, octave, tie, slur)| Event::Note {
                        pitch: Pitch {
                            step: Step::from_index(step),
                            alter,
                            octave,
                        },
                        dur: Dur::quarter(),
                        tie,
                        slur: match slur {
                            0 => SlurFlag::None,
                            1 => SlurFlag::Start,
                            _ => SlurFlag::Continue,
                        },
                        fermata: false,
                    }
                ),
                Just(Event::Rest {
                    dur: Dur::quarter()
                }),
            ]
        }
    }

    #[test]
    fn capacity_counts_notes_not_rests() {
        // three notes with a rest interleaved -> three syllables.
        let p = Phrase::new(vec![
            Fixture::note(Step::C, SlurFlag::None, false),
            Fixture::rest(),
            Fixture::note(Step::D, SlurFlag::None, false),
            Fixture::note(Step::E, SlurFlag::None, false),
        ]);
        assert_eq!(p.lyric_capacity(), 3);
    }

    #[test]
    fn melisma_two_notes_one_syllable() {
        // a slurred pair carries a single syllable.
        let p = Phrase::new(vec![
            Fixture::note(Step::C, SlurFlag::Start, false),
            Fixture::note(Step::D, SlurFlag::Continue, false),
        ]);
        assert_eq!(p.lyric_capacity(), 1);
    }

    #[test]
    fn tied_note_is_continuation() {
        // first note ties into the second; they share one syllable.
        let p = Phrase::new(vec![
            Fixture::note(Step::C, SlurFlag::None, true),
            Fixture::note(Step::C, SlurFlag::None, false),
        ]);
        assert_eq!(p.lyric_capacity(), 1);
    }

    #[test]
    fn three_note_melisma_is_one_syllable() {
        let p = Phrase::new(vec![
            Fixture::note(Step::C, SlurFlag::Start, false),
            Fixture::note(Step::D, SlurFlag::Continue, false),
            Fixture::note(Step::E, SlurFlag::Continue, false),
        ]);
        assert_eq!(p.lyric_capacity(), 1);
    }

    #[test]
    fn empty_phrase_has_zero_capacity() {
        assert_eq!(Phrase::default().lyric_capacity(), 0);
    }

    #[test]
    fn melody_capacity_is_per_phrase_vec() {
        let cm = Melody::new(vec![
            Phrase::new(vec![
                Fixture::note(Step::C, SlurFlag::None, false),
                Fixture::note(Step::D, SlurFlag::None, false),
            ]),
            Phrase::new(vec![Fixture::note(Step::E, SlurFlag::None, false)]),
        ]);
        assert_eq!(cm.lyric_capacity(), vec![2, 1]);
    }

    #[test]
    fn transpose_moves_pitches_but_not_durations() {
        let m = Melody::new(vec![Phrase::new(vec![Fixture::note(
            Step::D,
            SlurFlag::None,
            false,
        )])]);
        let out = m
            .transpose(Interval {
                generic: 2,
                chroma: 3,
            })
            .unwrap();
        // D4 up a minor third is F4; duration is untouched.
        match out.phrases[0].events[0] {
            Event::Note { pitch, dur, .. } => {
                assert_eq!(
                    pitch,
                    Pitch {
                        step: Step::F,
                        alter: 0,
                        octave: 4
                    }
                );
                assert_eq!(dur, Dur::quarter());
            }
            Event::Rest { .. } => panic!("expected a note"),
        }
    }

    #[test]
    fn tune_melody_melody_transpose_fails_when_any_note_cannot_be_spelled() {
        // C4 is fine, but F𝄪4 up an augmented unison would be F♯♯♯4.
        let double_sharp = Event::Note {
            pitch: Pitch {
                step: Step::F,
                alter: 2,
                octave: 4,
            },
            dur: Dur::quarter(),
            tie: false,
            slur: SlurFlag::None,
            fermata: false,
        };
        let m = Melody::new(vec![Phrase::new(vec![
            Fixture::note(Step::C, SlurFlag::None, false),
            double_sharp,
        ])]);
        let out = m.transpose(Interval {
            generic: 0,
            chroma: 1,
        });
        assert_eq!(
            out,
            Err(TransposeError::AlterOutOfRange {
                step: Step::F,
                alter: 3
            })
        );
    }

    #[test]
    fn tune_melody_phrase_transpose_passes_rests_through() {
        // A rest has no pitch, so no interval can fail it.
        let p = Phrase::new(vec![Fixture::rest()]);
        let out = p.transpose(Interval {
            generic: 0,
            chroma: 12,
        });
        assert_eq!(out, Ok(p));
    }

    #[test]
    fn duration_sums_notes_and_rests() {
        let p = Phrase::new(vec![
            Fixture::note(Step::C, SlurFlag::None, false),
            Fixture::rest(),
        ]);
        // two quarters = one half.
        assert_eq!(p.duration(), Dur::new(1, 2));
    }

    #[test]
    fn tune_melody_phrase_duration_is_none_when_the_total_does_not_fit() {
        // Two rests on large primes: the exact total needs a denominator past u32.
        let p = Phrase::new(vec![
            Event::Rest {
                dur: Dur::new(1, 4_294_967_291).unwrap(),
            },
            Event::Rest {
                dur: Dur::new(1, 4_294_967_279).unwrap(),
            },
        ]);
        assert_eq!(p.duration(), None);
        assert_eq!(Melody::new(vec![p]).duration(), None);
    }

    use proptest::strategy::Strategy as _;

    proptest::proptest! {
        #[test]
        fn transpose_preserves_lyric_capacity(
            phrases in proptest::collection::vec(
                proptest::collection::vec(Fixture::arb_event(), 0..8usize).prop_map(Phrase::new),
                1..5usize,
            ),
            generic in -7i8..=7,
            chroma in -12i8..=12,
        ) {
            let m = Melody::new(phrases);
            // Some interval/spelling pairs cannot be spelled; those are refused.
            // Every one that can be spelled keeps the capacity.
            if let Ok(out) = m.transpose(Interval { generic, chroma }) {
                proptest::prop_assert_eq!(out.lyric_capacity(), m.lyric_capacity());
            }
        }
    }
}
