//! Beams and slurs, set by syllable as hymnals print vocal music: the short
//! notes of one syllable share a beam, and a beam never joins two syllables.
//! A beam already shows that its notes belong together, so a slur prints only
//! where no single beam covers it.

use crate::tune::Arrangement;
use crate::tune::duration::{Dur, TimeSig};
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};

use super::Lily;

/// The slur and beam signs one note carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Marks {
    pub(super) slur_opens: bool,
    pub(super) slur_closes: bool,
    pub(super) beam_opens: bool,
    pub(super) beam_closes: bool,
}

impl Marks {
    /// The slurs of a phrase as its notes give them, and no beams. A `Continue`
    /// note closes the slur when the next event is not another `Continue`.
    fn slurs(phrase: &Phrase) -> Vec<Marks> {
        let goes_on = |event: Option<&Event>| {
            matches!(
                event,
                Some(Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                })
            )
        };
        let events = &phrase.events;
        (0..events.len())
            .map(|i| Marks {
                slur_opens: matches!(
                    events[i],
                    Event::Note {
                        slur: SlurFlag::Start,
                        ..
                    }
                ),
                slur_closes: goes_on(events.get(i)) && !goes_on(events.get(i + 1)),
                ..Marks::default()
            })
            .collect()
    }
}

/// Where the syllables and the beats of a setting begin: all that decides
/// which notes share a beam.
pub(super) struct Beams {
    /// The start of each syllable in the highest voice, which carries the words.
    /// `None`: only a voice's own slurs and ties hold a syllable.
    syllables: Option<Vec<Dur>>,
    pickup: Dur,
    /// The longest stretch one beam may cover, `None` for no limit.
    stretch: Option<Dur>,
}

impl Beams {
    /// The beams a page was read with, for the proof sheet: they show what the
    /// recognizer saw, so neither the tune nor the bar decides.
    pub(super) fn as_read() -> Beams {
        Beams {
            syllables: None,
            pickup: Dur::zero(),
            stretch: None,
        }
    }

    pub(super) fn new(arr: &Arrangement) -> Beams {
        let carrier = super::score::VOICES.iter().find_map(|(v, _)| arr.part(*v));
        let mut syllables = Vec::new();
        for (phrase, starts) in carrier.into_iter().flat_map(Self::timed) {
            for (i, at) in starts.iter().enumerate() {
                let is_note = matches!(phrase.events[i], Event::Note { .. });
                if is_note && !Self::is_held(phrase, i) {
                    syllables.push(*at);
                }
            }
        }
        Beams {
            syllables: Some(syllables),
            pickup: arr.pickup.unwrap_or_else(Dur::zero),
            stretch: Self::stretch(arr.time),
        }
    }

    /// One beat of a compound time such as 6/8, half a whole note where the bar
    /// divides into halves, else the bar.
    fn stretch(time: TimeSig) -> Option<Dur> {
        let bar = time.bar()?;
        if time.unit >= 8 && time.beats.is_multiple_of(3) {
            Dur::new(3, u32::from(time.unit))
        } else if (bar.num() * 2).is_multiple_of(bar.den()) {
            Dur::new(1, 2)
        } else {
            Some(bar)
        }
        .filter(|d| d.num() > 0)
    }

    /// Each phrase with the time its events start, from the start of the music.
    fn timed(melody: &Melody) -> Vec<(&Phrase, Vec<Dur>)> {
        let mut now = Dur::zero();
        let mut start = |event: &Event| {
            let at = now;
            // A sum too long to count stands still: only the beams suffer.
            now = now.checked_add(event.dur()).unwrap_or(now);
            at
        };
        melody
            .phrases
            .iter()
            .map(|phrase| (phrase, phrase.events.iter().map(&mut start).collect()))
            .collect()
    }

    /// Whether the note's own slur or tie holds the syllable before it.
    fn is_held(phrase: &Phrase, i: usize) -> bool {
        let is_tied = i > 0 && matches!(phrase.events[i - 1], Event::Note { tie: true, .. });
        is_tied
            || matches!(
                phrase.events[i],
                Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                }
            )
    }

    /// Whether event `i`, which starts `at`, is sung on the syllable before it.
    /// A lower voice without a slur goes on until the tune has a new syllable.
    fn goes_on(&self, phrase: &Phrase, i: usize, at: Dur) -> bool {
        match phrase.events[i] {
            Event::Rest { .. } => false,
            Event::Note { slur, .. } => {
                Self::is_held(phrase, i)
                    || (slur == SlurFlag::None
                        && self
                            .syllables
                            .as_ref()
                            .is_some_and(|starts| starts.binary_search(&at).is_err()))
            }
        }
    }

    /// The number of the stretch that holds the time `at`, counted from the
    /// first full bar.
    fn stretch_at(&self, at: Dur) -> i128 {
        let Some(stretch) = self.stretch else {
            return 0;
        };
        let wide = |d: Dur| (i128::from(d.num()), i128::from(d.den()));
        let ((an, ad), (pn, pd), (sn, sd)) = (wide(at), wide(self.pickup), wide(stretch));
        ((an * pd - pn * ad) * sd).div_euclid(ad * pd * sn)
    }

    /// The marks of every phrase: beams by syllable, and the slurs that no
    /// single beam covers.
    pub(super) fn marks(&self, melody: &Melody) -> Vec<Vec<Marks>> {
        Self::timed(melody)
            .into_iter()
            .map(|(phrase, starts)| {
                let mut marks = Marks::slurs(phrase);
                let is_short = |i: usize| {
                    matches!(&phrase.events[i], Event::Note { dur, .. } if Lily::has_flag(dur))
                };
                let mut first = 0;
                for i in 1..=marks.len() {
                    let joins = i < marks.len()
                        && is_short(i - 1)
                        && is_short(i)
                        && self.goes_on(phrase, i, starts[i])
                        && self.stretch_at(starts[i - 1]) == self.stretch_at(starts[i]);
                    if joins {
                        continue;
                    }
                    if i - first > 1 {
                        Self::join(&mut marks[first..i]);
                    }
                    first = i;
                }
                marks
            })
            .collect()
    }

    /// Put one beam over these notes and drop a slur that lies wholly under it.
    fn join(notes: &mut [Marks]) {
        let last = notes.len() - 1;
        notes[0].beam_opens = true;
        notes[last].beam_closes = true;
        let mut opened = None;
        for i in 0..notes.len() {
            if notes[i].slur_opens {
                opened = Some(i);
            }
            if notes[i].slur_closes
                && let Some(start) = opened.take()
            {
                notes[start].slur_opens = false;
                notes[i].slur_closes = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engrave::Lily;
    use crate::tune::duration::{Dur, TimeSig};
    use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
    use crate::tune::pitch::{Pitch, Step};
    use crate::tune::{Arrangement, Voice, Voicing};

    struct Fixture;

    impl Fixture {
        /// One phrase of `c'` notes: `8` is a plain eighth, `8(` opens a slur,
        /// `8)` goes on under it, `8~` is tied to the next note, `r8` is a rest.
        fn melody(notes: &str) -> Melody {
            let event = |token: &str| {
                let digits: String = token.chars().filter(char::is_ascii_digit).collect();
                let den: u32 = digits.parse().unwrap();
                let dur = if token.contains('.') {
                    Dur::new(3, den * 2).unwrap()
                } else {
                    Dur::new(1, den).unwrap()
                };
                if token.starts_with('r') {
                    return Event::Rest { dur };
                }
                Event::Note {
                    pitch: Pitch {
                        step: Step::C,
                        alter: 0,
                        octave: 4,
                    },
                    dur,
                    tie: token.contains('~'),
                    slur: match token.chars().last() {
                        Some('(') => SlurFlag::Start,
                        Some(')') => SlurFlag::Continue,
                        _ => SlurFlag::None,
                    },
                    fermata: false,
                }
            };
            Melody::new(vec![Phrase::new(
                notes.split_whitespace().map(event).collect(),
            )])
        }

        /// The notes as they print, without the pitch, one string per voice.
        fn printed(time: (u8, u8), pickup: Option<Dur>, voices: &[(Voice, &str)]) -> Vec<String> {
            let mut arr = Arrangement::azmon_satb();
            arr.time = TimeSig {
                beats: time.0,
                unit: time.1,
            };
            arr.pickup = pickup;
            arr.voices = voices.iter().fold(Voicing::new(), |all, (voice, notes)| {
                all.with(*voice, Self::melody(notes))
            });
            Lily::voice_definitions(&arr, None, "")
                .lines()
                .filter(|line| line.contains("c'"))
                .map(|line| line.trim().replace("c'", ""))
                .collect()
        }

        fn soprano(time: (u8, u8), notes: &str) -> String {
            Self::printed(time, None, &[(Voice::Soprano, notes)]).remove(0)
        }
    }

    #[test]
    fn engrave_beams_break_between_syllables_and_replace_the_slur() {
        assert_eq!(
            Fixture::soprano((4, 4), "8( 8) 8( 8) 4 4"),
            "8[ 8] 8[ 8] 4 4"
        );
    }

    #[test]
    fn engrave_beams_leave_a_syllable_on_one_short_note_unbeamed() {
        assert_eq!(Fixture::soprano((4, 4), "4. 8 8 8 4"), "4. 8 8 8 4");
    }

    #[test]
    fn engrave_beams_keep_a_slur_that_no_beam_covers() {
        assert_eq!(
            Fixture::soprano((4, 4), "4( 4) 4.( 8) 8( 8) 4) 2"),
            "4( 4) 4.( 8) 8[( 8] 4) 2"
        );
    }

    #[test]
    fn engrave_beams_join_a_tied_note() {
        assert_eq!(Fixture::soprano((2, 4), "8~ 8 4"), "8~[ 8] 4");
    }

    #[test]
    fn engrave_beams_stop_at_a_rest() {
        assert_eq!(
            Fixture::printed(
                (4, 4),
                None,
                &[(Voice::Soprano, "1"), (Voice::Alto, "8 r8 8 8 2")]
            )[1],
            "8 r8 8[ 8] 2"
        );
    }

    #[test]
    fn engrave_beams_stop_at_the_bar_line_and_at_the_beat() {
        // Six eighths on one syllable are two beats of 6/8; the slur stays.
        assert_eq!(
            Fixture::soprano((6, 8), "8( 8) 8) 8) 8) 8)"),
            "8[( 8 8] 8[ 8 8])"
        );
        // The upbeat of one eighth moves the bar line.
        assert_eq!(
            Fixture::printed(
                (3, 4),
                Dur::new(1, 8),
                &[(Voice::Soprano, "8( 8) 8) 4. 8( 8)")]
            )[0],
            "8( 8[ 8]) 4. 8( 8)"
        );
    }

    #[test]
    fn engrave_beams_of_a_lower_voice_follow_the_syllables_of_the_tune() {
        // The alto's file has no slurs. Its first pair is one syllable, its
        // second pair two.
        assert_eq!(
            Fixture::printed(
                (4, 4),
                None,
                &[(Voice::Soprano, "4 8 8 2"), (Voice::Alto, "8 8 8 8 2")]
            )[1],
            "8[ 8] 8 8 2"
        );
    }

    #[test]
    fn engrave_beams_leave_out_notes_that_print_without_a_flag() {
        // Three quarters of a triplet are each shorter than a quarter.
        let mut arr = Arrangement::azmon_satb();
        let mut melody = Fixture::melody("4( 4) 4)");
        for event in &mut melody.phrases[0].events {
            if let Event::Note { dur, .. } = event {
                *dur = Dur::new(1, 6).unwrap();
            }
        }
        arr.voices = Voicing::new().with(Voice::Soprano, melody);
        let source = Lily::voice_definitions(&arr, None, "");
        assert!(source.contains("c'4*2/3( c'4*2/3 c'4*2/3)"), "{source}");
    }

    #[test]
    fn engrave_beams_are_never_left_to_lilypond() {
        let global = Lily::global_definition(&Arrangement::azmon_satb(), "");
        assert!(
            global.contains("\\set Score.autoBeaming = ##f\n"),
            "{global}"
        );
    }
}
