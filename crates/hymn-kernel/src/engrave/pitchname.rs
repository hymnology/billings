//! The LilyPond note-token layer: spelled pitches to Dutch note names
//! (`fis'`, `bes,`), durations to `4.` tokens, and single-event rendering with
//! tie/slur/fermata syntax. Pure string building over the domain types.

use super::Lily;
use crate::tune::duration::{Dur, Key, Mode};
use crate::tune::melody::{Event, SlurFlag};
use crate::tune::pitch::{Pitch, PitchClass, Step};

impl Lily {
    fn letter(step: Step) -> char {
        match step {
            Step::C => 'c',
            Step::D => 'd',
            Step::E => 'e',
            Step::F => 'f',
            Step::G => 'g',
            Step::A => 'a',
            Step::B => 'b',
        }
    }

    /// Dutch accidental suffix: `is` per sharp, `es` per flat (so `fis`, `bes`,
    /// `eeses`).
    fn accidental_suffix(alter: i8) -> String {
        if alter >= 0 {
            "is".repeat(alter as usize)
        } else {
            "es".repeat((-alter) as usize)
        }
    }

    /// A pitch class as a LilyPond note name without octave: `g`, `fis`, `bes`.
    pub(crate) fn pitch_class(pc: &PitchClass) -> String {
        format!(
            "{}{}",
            Self::letter(pc.step),
            Self::accidental_suffix(pc.alter)
        )
    }

    /// LilyPond octave marks: `'` per octave above C3, `,` per octave below.
    /// (LilyPond's `c'` is middle C = octave 4, so the mark count is `octave − 3`.)
    fn octave_marks(octave: i8) -> String {
        let n = i32::from(octave) - 3;
        if n >= 0 {
            "'".repeat(n as usize)
        } else {
            ",".repeat((-n) as usize)
        }
    }

    /// A pitch as a LilyPond note name with octave: `fis'`, `c''`, `g,`.
    pub(crate) fn pitch(p: &Pitch) -> String {
        format!(
            "{}{}{}",
            Self::letter(p.step),
            Self::accidental_suffix(p.alter),
            Self::octave_marks(p.octave)
        )
    }

    /// A duration as a LilyPond token: `1`, `2`, `4`, `4.`, or a `4*2/3`-style
    /// fraction when it is not a dotted power of two (which hymnody never needs).
    pub(crate) fn duration(d: &Dur) -> String {
        let (num, den) = (d.num(), d.den());
        for dots in 0..=4u32 {
            let want_num = (1u32 << (dots + 1)) - 1;
            let pow = 1u32 << dots;
            if num == want_num && den % pow == 0 {
                return format!("{}{}", den / pow, ".".repeat(dots as usize));
            }
        }
        // Fallback: express as base note times a scaling factor (still valid ly).
        format!("1*{num}/{den}")
    }

    /// A key signature body: `g \major`, `ees \minor`.
    pub(crate) fn key(k: &Key) -> String {
        let mode = match k.mode {
            Mode::Major => "\\major",
            Mode::Minor => "\\minor",
        };
        format!("{} {}", Self::pitch_class(&k.tonic), mode)
    }

    /// Render one event as a LilyPond token, given whether it ends an open slur.
    /// `slur_closes_here` is supplied by the caller, which has the lookahead.
    pub(crate) fn event(e: &Event, slur_closes_here: bool) -> String {
        match e {
            Event::Note {
                pitch: p,
                dur,
                tie,
                slur,
                fermata,
            } => {
                let mut s = format!("{}{}", Self::pitch(p), Self::duration(dur));
                if *tie {
                    s.push('~');
                }
                if matches!(slur, SlurFlag::Start) {
                    s.push('(');
                }
                if slur_closes_here {
                    s.push(')');
                }
                if *fermata {
                    s.push_str("\\fermata");
                }
                s
            }
            Event::Rest { dur } => format!("r{}", Self::duration(dur)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn p(step: Step, alter: i8, octave: i8) -> Pitch {
            Pitch {
                step,
                alter,
                octave,
            }
        }
    }

    #[test]
    fn pitch_names_use_dutch_accidentals_and_octaves() {
        assert_eq!(Lily::pitch(&Fixture::p(Step::F, 1, 4)), "fis'"); // F#4
        assert_eq!(Lily::pitch(&Fixture::p(Step::B, -1, 3)), "bes"); // Bb3 = octave 3, no mark
        assert_eq!(Lily::pitch(&Fixture::p(Step::C, 0, 4)), "c'"); // middle C
        assert_eq!(Lily::pitch(&Fixture::p(Step::C, 0, 5)), "c''");
        assert_eq!(Lily::pitch(&Fixture::p(Step::G, 0, 2)), "g,");
        assert_eq!(Lily::pitch(&Fixture::p(Step::E, -2, 4)), "eeses'"); // E double-flat
    }

    #[test]
    fn durations_render_dotted_tokens() {
        assert_eq!(Lily::duration(&Dur::quarter()), "4");
        assert_eq!(Lily::duration(&Dur::new(1, 2).unwrap()), "2");
        assert_eq!(Lily::duration(&Dur::new(3, 8).unwrap()), "4."); // dotted quarter
        assert_eq!(Lily::duration(&Dur::whole()), "1");
    }

    #[test]
    fn note_carries_tie_slur_and_fermata_syntax() {
        let tied = Event::Note {
            pitch: Fixture::p(Step::C, 0, 4),
            dur: Dur::quarter(),
            tie: true,
            slur: SlurFlag::None,
            fermata: false,
        };
        assert_eq!(Lily::event(&tied, false), "c'4~");

        let slur_start = Event::Note {
            pitch: Fixture::p(Step::C, 0, 4),
            dur: Dur::quarter(),
            tie: false,
            slur: SlurFlag::Start,
            fermata: false,
        };
        assert_eq!(Lily::event(&slur_start, false), "c'4(");

        let slur_end = Event::Note {
            pitch: Fixture::p(Step::D, 0, 4),
            dur: Dur::new(1, 2).unwrap(),
            tie: false,
            slur: SlurFlag::Continue,
            fermata: true,
        };
        assert_eq!(Lily::event(&slur_end, true), "d'2)\\fermata");
    }

    #[test]
    fn rest_renders_with_r() {
        assert_eq!(
            Lily::event(
                &Event::Rest {
                    dur: Dur::quarter()
                },
                false
            ),
            "r4"
        );
    }

    #[test]
    fn key_signature_body() {
        assert_eq!(
            Lily::key(&Key {
                tonic: PitchClass {
                    step: Step::G,
                    alter: 0
                },
                mode: Mode::Major
            }),
            "g \\major"
        );
    }
}
