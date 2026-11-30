//! The authoring **scalar grammar**: the small string tokens the corpus uses
//! for pitches (`"F#4"`), pitch classes (`"Bb"`), durations (`"4."`), time
//! signatures (`"4/4"`), and keys (`"G major"`). These live in the codec, not
//! the kernel, so the domain types carry no display opinions.
//!
//! Every parser returns a plain `String` message on failure; the codec wraps
//! those into `CodecError`. Every `(parse, display)` pair round-trips.

use crate::tune::duration::{Dur, Key, Mode, TimeSig};
use crate::tune::pitch::{Pitch, PitchClass, Step};

/// Namespace for the authoring token grammar the YAML codec uses.
///
/// Zero-sized. It groups the string ⇄ domain token conversions. It is not a
/// `FromStr`/`Display` on the domain types, because this grammar is the
/// codec's representation, not the canonical string form of a pitch or key.
pub struct Token;

impl Token {
    fn parse_step(c: char) -> Result<Step, String> {
        Ok(match c.to_ascii_uppercase() {
            'C' => Step::C,
            'D' => Step::D,
            'E' => Step::E,
            'F' => Step::F,
            'G' => Step::G,
            'A' => Step::A,
            'B' => Step::B,
            other => return Err(format!("'{other}' is not a note letter A–G")),
        })
    }

    fn step_letter(step: Step) -> char {
        match step {
            Step::C => 'C',
            Step::D => 'D',
            Step::E => 'E',
            Step::F => 'F',
            Step::G => 'G',
            Step::A => 'A',
            Step::B => 'B',
        }
    }

    fn accidentals(alter: i8) -> String {
        if alter >= 0 {
            "#".repeat(alter as usize)
        } else {
            "b".repeat((-alter) as usize)
        }
    }

    /// Parse a pitch class: a letter plus zero or more `#`/`b` accidentals, e.g.
    /// `"G"`, `"F#"`, `"Bb"`, `"Cx"` is *not* accepted (use `"C##"`).
    pub fn parse_pitch_class(s: &str) -> Result<PitchClass, String> {
        let mut chars = s.chars();
        let first = chars.next().ok_or_else(|| "empty pitch class".to_owned())?;
        let step = Self::parse_step(first)?;
        let mut alter: i8 = 0;
        for c in chars {
            match c {
                '#' => alter += 1,
                'b' => alter -= 1,
                other => return Err(format!("unexpected '{other}' in pitch class '{s}'")),
            }
        }
        if !(-2..=2).contains(&alter) {
            return Err(format!("alteration out of range (−2..=2) in '{s}'"));
        }
        Ok(PitchClass { step, alter })
    }

    /// Display a pitch class in scientific spelling: `"G"`, `"F#"`, `"Bb"`.
    pub fn display_pitch_class(pc: &PitchClass) -> String {
        let mut s = String::new();
        s.push(Self::step_letter(pc.step));
        s.push_str(&Self::accidentals(pc.alter));
        s
    }

    /// Parse a pitch in scientific notation: pitch class plus an octave integer,
    /// e.g. `"F#4"`, `"C5"`, `"Bb3"`, `"C-1"`.
    pub fn parse_pitch(s: &str) -> Result<Pitch, String> {
        let split = s
            .find(|c: char| c.is_ascii_digit() || c == '-')
            .ok_or_else(|| format!("pitch '{s}' has no octave"))?;
        let (pc_part, oct_part) = s.split_at(split);
        let pc = Self::parse_pitch_class(pc_part)?;
        let octave: i8 = oct_part
            .parse()
            .map_err(|_| format!("bad octave '{oct_part}' in pitch '{s}'"))?;
        Ok(Pitch {
            step: pc.step,
            alter: pc.alter,
            octave,
        })
    }

    /// Display a pitch in scientific notation: `"F#4"`, `"C5"`.
    pub fn display_pitch(p: &Pitch) -> String {
        format!(
            "{}{}{}",
            Self::step_letter(p.step),
            Self::accidentals(p.alter),
            p.octave
        )
    }

    /// Parse a duration token: a note-value denominator with optional trailing
    /// dots (`"4"` quarter, `"4."` dotted quarter, `"2.."` double-dotted half), or
    /// an explicit `"num/den"` fraction as an escape hatch.
    pub fn parse_dur(s: &str) -> Result<Dur, String> {
        if let Some((num, den)) = s.split_once('/') {
            let num: u32 = num
                .parse()
                .map_err(|_| format!("bad duration numerator in '{s}'"))?;
            let den: u32 = den
                .parse()
                .map_err(|_| format!("bad duration denominator in '{s}'"))?;
            return Dur::new(num, den).ok_or_else(|| format!("bad duration '{s}'"));
        }

        let dots = s.chars().rev().take_while(|&c| c == '.').count();
        if dots > 4 {
            return Err(format!("too many dots in duration '{s}'"));
        }
        let base = &s[..s.len() - dots];
        let denom: u32 = base.parse().map_err(|_| format!("bad duration '{s}'"))?;
        if denom == 0 {
            return Err(format!("duration denominator is zero in '{s}'"));
        }
        // A d-dotted 1/denom note equals (2^(d+1) − 1) / (denom · 2^d).
        let num = (1u32 << (dots + 1)) - 1;
        let den = denom
            .checked_mul(1u32 << dots)
            .ok_or_else(|| format!("duration '{s}' overflows"))?;
        Dur::new(num, den).ok_or_else(|| format!("bad duration '{s}'"))
    }

    /// Display a duration as the shortest dotted token, or a `"num/den"` fraction
    /// when it is not a dotted power-of-two (which hymnody never needs).
    pub fn display_dur(d: &Dur) -> String {
        let (num, den) = (d.num(), d.den());
        for dots in 0..=4u32 {
            let want_num = (1u32 << (dots + 1)) - 1;
            let pow = 1u32 << dots;
            if num == want_num && den % pow == 0 {
                return format!("{}{}", den / pow, ".".repeat(dots as usize));
            }
        }
        format!("{num}/{den}")
    }

    /// Parse a time signature `"beats/unit"`, e.g. `"4/4"`, `"6/8"`.
    pub fn parse_time_sig(s: &str) -> Result<TimeSig, String> {
        let (beats, unit) = s
            .split_once('/')
            .ok_or_else(|| format!("time signature '{s}' needs 'beats/unit'"))?;
        Ok(TimeSig {
            beats: beats
                .trim()
                .parse()
                .map_err(|_| format!("bad beats in time signature '{s}'"))?,
            unit: unit
                .trim()
                .parse()
                .map_err(|_| format!("bad unit in time signature '{s}'"))?,
        })
    }

    /// Display a time signature as `"beats/unit"`.
    pub fn display_time_sig(t: &TimeSig) -> String {
        format!("{}/{}", t.beats, t.unit)
    }

    /// Parse a key `"<tonic> [major|minor]"` (major if the mode is omitted), e.g.
    /// `"G major"`, `"Eb minor"`, `"G"`.
    pub fn parse_key(s: &str) -> Result<Key, String> {
        let mut parts = s.split_whitespace();
        let tonic =
            Self::parse_pitch_class(parts.next().ok_or_else(|| format!("empty key '{s}'"))?)?;
        let mode = match parts.next() {
            None => Mode::Major,
            Some(m) if m.eq_ignore_ascii_case("major") => Mode::Major,
            Some(m) if m.eq_ignore_ascii_case("minor") => Mode::Minor,
            Some(other) => return Err(format!("unknown mode '{other}' in key '{s}'")),
        };
        if parts.next().is_some() {
            return Err(format!("trailing text in key '{s}'"));
        }
        Ok(Key { tonic, mode })
    }

    /// Display a key as `"<tonic> major"` / `"<tonic> minor"`.
    pub fn display_key(k: &Key) -> String {
        let mode = match k.mode {
            Mode::Major => "major",
            Mode::Minor => "minor",
        };
        format!("{} {}", Self::display_pitch_class(&k.tonic), mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_tokens_roundtrip() {
        for s in ["F#4", "C5", "Bb3", "G4", "C-1", "F##4", "Ebb2"] {
            assert_eq!(Token::display_pitch(&Token::parse_pitch(s).unwrap()), s);
        }
    }

    #[test]
    fn pitch_spelling_is_preserved_not_normalized() {
        // G#4 and Ab4 are distinct tokens for distinct spellings.
        assert_eq!(
            Token::parse_pitch("G#4").unwrap(),
            Pitch {
                step: Step::G,
                alter: 1,
                octave: 4
            }
        );
        assert_eq!(
            Token::parse_pitch("Ab4").unwrap(),
            Pitch {
                step: Step::A,
                alter: -1,
                octave: 4
            }
        );
    }

    #[test]
    fn bad_pitch_reports_message() {
        assert!(Token::parse_pitch("H4").is_err());
        assert!(Token::parse_pitch("C").is_err()); // no octave
    }

    #[test]
    fn duration_tokens_roundtrip() {
        for s in ["1", "2", "4", "8", "16", "4.", "2.", "8.."] {
            assert_eq!(
                Token::display_dur(&Token::parse_dur(s).unwrap()),
                s,
                "token {s}"
            );
        }
    }

    #[test]
    fn dotted_quarter_is_three_eighths() {
        let d = Token::parse_dur("4.").unwrap();
        assert_eq!((d.num(), d.den()), (3, 8));
    }

    #[test]
    fn time_sig_and_key_roundtrip() {
        assert_eq!(
            Token::display_time_sig(&Token::parse_time_sig("6/8").unwrap()),
            "6/8"
        );
        assert_eq!(
            Token::display_key(&Token::parse_key("Eb minor").unwrap()),
            "Eb minor"
        );
        // Mode defaults to major when omitted.
        assert_eq!(
            Token::display_key(&Token::parse_key("G").unwrap()),
            "G major"
        );
    }
}
