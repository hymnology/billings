//! The LilyPond note-token layer: spelled pitches to Dutch note names
//! (`fis'`, `bes,`), durations to `4.` tokens, and single-event rendering with
//! tie/slur/fermata syntax. Pure string building over the domain types.

use super::Lily;
use super::beams::Marks;
use crate::tune::duration::{Dur, Key, Mode};
use crate::tune::melody::Event;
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
        // `unsigned_abs` (not `-alter`): `i8::MIN` must not overflow.
        let n = usize::from(alter.unsigned_abs());
        if alter >= 0 {
            "is".repeat(n)
        } else {
            "es".repeat(n)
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

    /// A duration as a LilyPond token: `1`, `2`, `4`, `4.`, or the next longer
    /// note times a fraction (`4*2/3`) when no plain or dotted note is as long.
    pub(crate) fn duration(d: &Dur) -> String {
        let (num, den) = (d.num(), d.den());
        for dots in 0..=4u32 {
            let want_num = (1u32 << (dots + 1)) - 1;
            let pow = 1u32 << dots;
            if num == want_num && den % pow == 0 && (den / pow).is_power_of_two() {
                return format!("{}{}", den / pow, ".".repeat(dots as usize));
            }
        }
        // The smallest plain note that is at least as long.
        let base = (0..=7)
            .rev()
            .map(|i| 1u32 << i)
            .find(|base| u64::from(num) * u64::from(*base) <= u64::from(den));
        let (name, scaled) = match base {
            Some(base) => (base.to_string(), Dur::new(num.saturating_mul(base), den)),
            None => ("\\breve".to_owned(), Dur::new(num, den.saturating_mul(2))),
        };
        // `num * base` is at most `den`, so only a giant `den` could not double.
        let scale = scaled.unwrap_or(*d);
        format!("{name}*{}/{}", scale.num(), scale.den())
    }

    /// A key signature body: `g \major`, `ees \minor`.
    pub(crate) fn key(k: &Key) -> String {
        let mode = match k.mode {
            Mode::Major => "\\major",
            Mode::Minor => "\\minor",
        };
        format!("{} {}", Self::pitch_class(&k.tonic), mode)
    }

    /// Whether a note this long prints with a flag or beam: an eighth or shorter.
    pub(super) fn has_flag(d: &Dur) -> bool {
        let token = Self::duration(d);
        let name = token.split(['.', '*']).next().unwrap_or_default();
        name.parse::<u32>().is_ok_and(|base| base >= 8)
    }

    /// Render one event as a LilyPond token with the slur and beam signs the
    /// caller, which sees the notes around it, has settled.
    pub(super) fn event(e: &Event, marks: Marks) -> String {
        match e {
            Event::Note {
                pitch: p,
                dur,
                tie,
                fermata,
                ..
            } => {
                let mut s = format!("{}{}", Self::pitch(p), Self::duration(dur));
                if *tie {
                    s.push('~');
                }
                for (is_on, sign) in [
                    (marks.beam_opens, '['),
                    (marks.beam_closes, ']'),
                    (marks.slur_opens, '('),
                    (marks.slur_closes, ')'),
                ] {
                    if is_on {
                        s.push(sign);
                    }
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
    use crate::tune::melody::SlurFlag;

    #[test]
    fn engrave_pitchname_accidental_suffix_handles_extreme_alterations() {
        assert_eq!(Lily::accidental_suffix(-2), "eses");
        assert_eq!(Lily::accidental_suffix(2), "isis");
        // `-i8::MIN` overflowed; must not panic.
        assert_eq!(Lily::accidental_suffix(i8::MIN), "es".repeat(128));
    }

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
    fn engrave_pitchname_lily_duration_scales_the_next_longer_note() {
        // A note of a triplet looks like a plain note and is two thirds as long.
        for ((num, den), expected) in [
            ((1, 6), "4*2/3"),
            ((1, 3), "2*2/3"),
            ((1, 12), "8*2/3"),
            ((3, 10), "2*3/5"),
            ((5, 8), "1*5/8"),
            ((5, 4), "\\breve*5/8"),
            ((9, 4), "\\breve*9/8"),
        ] {
            assert_eq!(
                Lily::duration(&Dur::new(num, den).unwrap()),
                expected,
                "{num}/{den}"
            );
        }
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
        assert_eq!(Lily::event(&tied, Marks::default()), "c'4~");

        let slur_start = Event::Note {
            pitch: Fixture::p(Step::C, 0, 4),
            dur: Dur::quarter(),
            tie: false,
            slur: SlurFlag::Start,
            fermata: false,
        };
        let opens = Marks {
            slur_opens: true,
            ..Marks::default()
        };
        assert_eq!(Lily::event(&slur_start, opens), "c'4(");

        let slur_end = Event::Note {
            pitch: Fixture::p(Step::D, 0, 4),
            dur: Dur::new(1, 2).unwrap(),
            tie: false,
            slur: SlurFlag::Continue,
            fermata: true,
        };
        let closes = Marks {
            slur_closes: true,
            ..Marks::default()
        };
        assert_eq!(Lily::event(&slur_end, closes), "d'2)\\fermata");
    }

    #[test]
    fn rest_renders_with_r() {
        assert_eq!(
            Lily::event(
                &Event::Rest {
                    dur: Dur::quarter()
                },
                Marks::default()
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
