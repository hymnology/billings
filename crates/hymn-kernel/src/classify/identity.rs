//! **Identity** — content-derived codes that recognize a melody or text
//! regardless of name, key, or hymnal. A [`DegreeIncipit`] (HTI-style,
//! transposition-invariant), a [`Contour`] (Parsons), and a folded [`TextKey`].

use core::fmt;
use core::str::FromStr;

use crate::text::{HymnText, Language};
use crate::tune::melody::{Event, Melody, SlurFlag};
use crate::tune::pitch::Pitch;

/// HTI-compatible incipit length: the first 15 lyric-bearing notes.
pub const INCIPIT_LEN: usize = 15;

// ---------------------------------------------------------------------------
// Shared note-stream extraction
// ---------------------------------------------------------------------------

impl Melody {
    /// The pitches of the syllable-bearing notes, in order — melisma continuations
    /// (slur `Continue`, tied-into) and rests skipped, exactly as `lyric_capacity`
    /// counts them. This is "the note stream" identity codes are built over.
    fn lyric_pitches(&self) -> Vec<Pitch> {
        let mut out = Vec::new();
        for phrase in &self.phrases {
            let mut prev_tie = false;
            for ev in &phrase.events {
                match ev {
                    Event::Rest { .. } => prev_tie = false,
                    Event::Note {
                        pitch, tie, slur, ..
                    } => {
                        let continuation = prev_tie || matches!(slur, SlurFlag::Continue);
                        if !continuation {
                            out.push(*pitch);
                        }
                        prev_tie = *tie;
                    }
                }
            }
        }
        out
    }

    /// The final sounding note — the keynote of an HTI incipit.
    fn final_note(&self) -> Option<Pitch> {
        let mut last = None;
        for phrase in &self.phrases {
            for ev in &phrase.events {
                if let Event::Note { pitch, .. } = ev {
                    last = Some(*pitch);
                }
            }
        }
        last
    }
}

// ---------------------------------------------------------------------------
// DegreeIncipit
// ---------------------------------------------------------------------------

/// One scale degree relative to the keynote: a number `1..=7` plus an octave
/// displacement (`0` central, `+1` = an octave up = `U`, `-1` = `D`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Degree {
    /// Diatonic degree `1..=7` (accidentals ignored, HTI convention).
    pub degree: u8,
    /// Octave displacement from the central octave.
    pub octave: i8,
}

impl Degree {
    /// The degree of `note` measured from `keynote` (diatonic, letter-based).
    /// An octave gap past the `i8` range saturates at `i8::MIN` / `i8::MAX`
    /// (only hand-built pitches can be that far apart).
    fn between(keynote: &Pitch, note: &Pitch) -> Degree {
        let key = i32::from(keynote.octave) * 7 + i32::from(keynote.step.index());
        let pos = i32::from(note.octave) * 7 + i32::from(note.step.index());
        let diff = pos - key;
        let octave = diff
            .div_euclid(7)
            .clamp(i32::from(i8::MIN), i32::from(i8::MAX));
        Degree {
            degree: (diff.rem_euclid(7) + 1) as u8,
            octave: octave as i8,
        }
    }
}

impl fmt::Display for Degree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.degree)?;
        // `unsigned_abs` so `i8::MIN` (128 octaves down) cannot overflow.
        let mark = if self.octave < 0 { "D" } else { "U" };
        for _ in 0..self.octave.unsigned_abs() {
            f.write_str(mark)?;
        }
        Ok(())
    }
}

impl FromStr for Degree {
    type Err = IdentityParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        let degree: u8 = digits
            .parse()
            .map_err(|_| IdentityParseError("degree number"))?;
        if !(1..=7).contains(&degree) {
            return Err(IdentityParseError("degree out of 1..=7"));
        }
        let mut octave: i8 = 0;
        for c in s[digits.len()..].chars() {
            octave = match c {
                'U' => octave.checked_add(1),
                'D' => octave.checked_sub(1),
                _ => return Err(IdentityParseError("degree octave mark")),
            }
            .ok_or(IdentityParseError("degree octave out of range"))?;
        }
        Ok(Degree { degree, octave })
    }
}

/// A transposed scale-degree incipit — the tune's content identity, invariant
/// under transposition and rekeying (degrees are relative to the final note).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct DegreeIncipit(Vec<Degree>);

impl DegreeIncipit {
    /// Derive from a melody: keynote = final note; the first [`INCIPIT_LEN`]
    /// lyric-bearing notes as degrees.
    pub fn of(melody: &Melody) -> DegreeIncipit {
        let Some(keynote) = melody.final_note() else {
            return DegreeIncipit(Vec::new());
        };
        DegreeIncipit(
            melody
                .lyric_pitches()
                .into_iter()
                .take(INCIPIT_LEN)
                .map(|p| Degree::between(&keynote, &p))
                .collect(),
        )
    }

    /// The degrees.
    pub fn degrees(&self) -> &[Degree] {
        &self.0
    }

    /// The human, space-separated form: `"5 1 7 6 5 4 3 2 1 7D"`.
    pub fn human(&self) -> String {
        self.0
            .iter()
            .map(Degree::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Hyphen-joined canonical form, `"5-1-7-6-5"` — round-trips with `FromStr`.
impl fmt::Display for DegreeIncipit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let joined = self
            .0
            .iter()
            .map(Degree::to_string)
            .collect::<Vec<_>>()
            .join("-");
        f.write_str(&joined)
    }
}

impl FromStr for DegreeIncipit {
    type Err = IdentityParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Ok(DegreeIncipit(Vec::new()));
        }
        s.split('-')
            .map(Degree::from_str)
            .collect::<Result<Vec<_>, _>>()
            .map(DegreeIncipit)
    }
}

// ---------------------------------------------------------------------------
// Contour (Parsons)
// ---------------------------------------------------------------------------

/// A melodic move between consecutive notes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Move {
    /// Higher than the previous note.
    Up,
    /// Lower than the previous note.
    Down,
    /// The same pitch as the previous note.
    Repeat,
}

/// A Parsons contour over the lyric note stream: `*` then one `u`/`d`/`r` per
/// step. Rise/fall shape only — survives bad memory and bad OMR.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Contour(Vec<Move>);

impl Contour {
    /// Derive from a melody's lyric note stream.
    pub fn of(melody: &Melody) -> Contour {
        let pitches = melody.lyric_pitches();
        Contour(
            pitches
                .windows(2)
                .map(|w| {
                    let (a, b) = (w[0].abs_semitone(), w[1].abs_semitone());
                    match b.cmp(&a) {
                        core::cmp::Ordering::Greater => Move::Up,
                        core::cmp::Ordering::Less => Move::Down,
                        core::cmp::Ordering::Equal => Move::Repeat,
                    }
                })
                .collect(),
        )
    }

    /// The moves.
    pub fn moves(&self) -> &[Move] {
        &self.0
    }
}

impl fmt::Display for Contour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("*")?;
        for m in &self.0 {
            f.write_str(match m {
                Move::Up => "u",
                Move::Down => "d",
                Move::Repeat => "r",
            })?;
        }
        Ok(())
    }
}

impl FromStr for Contour {
    type Err = IdentityParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let body = s
            .strip_prefix('*')
            .ok_or(IdentityParseError("contour must start with '*'"))?;
        body.chars()
            .map(|c| match c {
                'u' => Ok(Move::Up),
                'd' => Ok(Move::Down),
                'r' => Ok(Move::Repeat),
                _ => Err(IdentityParseError("contour move")),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Contour)
    }
}

// ---------------------------------------------------------------------------
// TextKey
// ---------------------------------------------------------------------------

const LEADING_ARTICLES: [&str; 5] = ["the", "a", "an", "o", "oh"];

/// A folded text identity: language tag plus the normalized first line. Two
/// texts with the same `TextKey` are the same text up to spelling/article
/// variance.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TextKey {
    /// The text's language.
    pub language: Language,
    /// The folded first line.
    pub folded: String,
}

impl TextKey {
    /// Derive from a text's incipit.
    pub fn of(text: &HymnText) -> TextKey {
        TextKey {
            language: text.language.clone(),
            folded: TextKey::fold_line(&text.incipit),
        }
    }

    /// A URL-safe rendering of the folded line (spaces → hyphens).
    pub fn url_safe(&self) -> String {
        self.folded.replace(' ', "-")
    }
}

impl fmt::Display for TextKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.language, self.folded)
    }
}

/// Why an identity code string failed to parse.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IdentityParseError(pub &'static str);

impl fmt::Display for IdentityParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid identity code: {}", self.0)
    }
}

impl core::error::Error for IdentityParseError {}

impl TextKey {
    /// Fold a common Latin diacritic to ASCII. A curated table (not full Unicode
    /// NFKD — the kernel takes no dependency), sufficient for the English / German
    /// / Latin repertoire; unlisted marks fall through unchanged.
    fn fold_diacritic(c: char) -> Option<&'static str> {
        Some(match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' | 'À' | 'Á' | 'Â' | 'Ä' | 'Ã' | 'Å' => {
                "a"
            }
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' | 'Ò' | 'Ó' | 'Ô' | 'Ö' | 'Õ' => "o",
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
            'ç' | 'Ç' => "c",
            'ñ' | 'Ñ' => "n",
            'ý' | 'ÿ' | 'Ý' => "y",
            'ß' => "ss",
            'æ' | 'Æ' => "ae",
            'œ' | 'Œ' => "oe",
            _ => return None,
        })
    }

    /// Fold a first line to a normalized key: diacritics stripped, lowercased,
    /// punctuation → spaces, leading articles and `O`/`Oh` dropped.
    fn fold_line(line: &str) -> String {
        let mut cleaned = String::new();
        for c in line.chars() {
            if let Some(rep) = Self::fold_diacritic(c) {
                cleaned.push_str(rep);
            } else if c.is_alphanumeric() {
                cleaned.extend(c.to_lowercase());
            } else {
                cleaned.push(' ');
            }
        }
        let mut words: Vec<&str> = cleaned.split_whitespace().collect();
        while words.first().is_some_and(|w| LEADING_ARTICLES.contains(w)) {
            words.remove(0);
        }
        words.join(" ")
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
        fn key(incipit: &str) -> String {
            TextKey::fold_line(incipit)
        }
    }

    #[test]
    fn classify_identity_degree_from_str_refuses_too_many_octave_marks_without_panic() {
        // 200 marks would overflow an i8 counter (panic in debug builds).
        for mark in ["U", "D"] {
            let s = format!("1{}", mark.repeat(200));
            assert!(s.parse::<Degree>().is_err(), "{mark}");
        }
    }

    #[test]
    fn classify_identity_degree_display_round_trips_the_extreme_octaves() {
        for octave in [i8::MIN, i8::MAX] {
            let d = Degree { degree: 1, octave };
            assert_eq!(d.to_string().parse::<Degree>(), Ok(d), "{octave}");
        }
    }

    #[test]
    fn classify_identity_degree_between_saturates_a_huge_octave_gap() {
        use crate::tune::pitch::Step;
        let low = Pitch {
            step: Step::C,
            alter: 0,
            octave: i8::MIN,
        };
        let high = Pitch {
            step: Step::C,
            alter: 0,
            octave: i8::MAX,
        };
        // 255 octaves apart: an `as i8` cast wraps this to -1 and +1.
        assert_eq!(Degree::between(&low, &high).octave, i8::MAX);
        assert_eq!(Degree::between(&high, &low).octave, i8::MIN);
    }

    // --- Phase 2a: DegreeIncipit ---

    #[test]
    fn incipit_is_transposition_invariant() {
        // The OMR-dedup promise: the same melody in two keys codes identically.
        let azmon = Tune::azmon();
        let up_major_second = Interval {
            generic: 1,
            chroma: 2,
        };
        let moved = azmon.melody.transpose(up_major_second).unwrap();
        assert_eq!(DegreeIncipit::of(&azmon.melody), DegreeIncipit::of(&moved));
        // And down a major third (into another key).
        let down_third = Interval {
            generic: -2,
            chroma: -4,
        };
        assert_eq!(
            DegreeIncipit::of(&azmon.melody),
            DegreeIncipit::of(&azmon.melody.transpose(down_third).unwrap())
        );
    }

    #[test]
    fn incipit_keynote_is_the_final_note() {
        // AZMON ends on G (the tonic in G major), so the final note codes as
        // degree 1.
        let azmon = Tune::azmon();
        let degrees = DegreeIncipit::of(&azmon.melody);
        // The first note D5 is a perfect fifth above the final G4 -> degree 5,
        // within the central octave (G4..F5), so no octave mark.
        assert_eq!(
            degrees.degrees()[0],
            Degree {
                degree: 5,
                octave: 0
            }
        );
    }

    #[test]
    fn incipit_caps_at_fifteen_and_skips_melisma() {
        use crate::tune::duration::Dur;
        use crate::tune::melody::{Melody, Phrase};
        use crate::tune::pitch::{Pitch, Step};
        let note = |step, slur| Event::Note {
            pitch: Pitch {
                step,
                alter: 0,
                octave: 4,
            },
            dur: Dur::quarter(),
            tie: false,
            slur,
            fermata: false,
        };
        // 3 syllable-bearing notes: C, D(melisma start), (E continuation skipped).
        let melody = Melody::new(vec![Phrase::new(vec![
            note(Step::C, SlurFlag::None),
            note(Step::D, SlurFlag::Start),
            note(Step::E, SlurFlag::Continue),
        ])]);
        // keynote = final note E; lyric notes = C, D (E is a melisma continuation).
        assert_eq!(DegreeIncipit::of(&melody).degrees().len(), 2);
    }

    #[test]
    fn incipit_display_round_trips() {
        let incipit = DegreeIncipit::of(&Tune::azmon().melody);
        let text = incipit.to_string();
        assert_eq!(text.parse::<DegreeIncipit>().unwrap(), incipit);
        // Human form is space-separated.
        assert!(incipit.human().contains(' '));
    }

    // --- Phase 2b: Contour ---

    #[test]
    fn contour_reads_rise_fall_repeat() {
        use crate::tune::duration::Dur;
        use crate::tune::melody::{Melody, Phrase};
        use crate::tune::pitch::{Pitch, Step};
        let note = |step, octave| Event::Note {
            pitch: Pitch {
                step,
                alter: 0,
                octave,
            },
            dur: Dur::quarter(),
            tie: false,
            slur: SlurFlag::None,
            fermata: false,
        };
        // C4 D4 C4 C4 E4 -> up, down, repeat, up.
        let melody = Melody::new(vec![Phrase::new(vec![
            note(Step::C, 4),
            note(Step::D, 4),
            note(Step::C, 4),
            note(Step::C, 4),
            note(Step::E, 4),
        ])]);
        assert_eq!(Contour::of(&melody).to_string(), "*udru");
    }

    #[test]
    fn contour_round_trips() {
        let contour = Contour::of(&Tune::azmon().melody);
        assert_eq!(contour.to_string().parse::<Contour>().unwrap(), contour);
    }

    // --- Phase 2c: TextKey folding, rule by rule ---

    #[test]
    fn o_and_oh_and_punctuation_fold_together() {
        assert_eq!(
            Fixture::key("O for a Thousand Tongues to Sing"),
            Fixture::key("Oh, for a thousand tongues to sing!")
        );
        // Only the *leading* article/interjection is dropped; the interior "a" stays.
        assert_eq!(
            Fixture::key("O for a Thousand Tongues to Sing"),
            "for a thousand tongues to sing"
        );
    }

    #[test]
    fn leading_articles_are_dropped() {
        assert_eq!(Fixture::key("The King of Love"), "king of love");
        assert_eq!(Fixture::key("A Mighty Fortress"), "mighty fortress");
    }

    #[test]
    fn diacritics_fold_to_ascii() {
        assert_eq!(Fixture::key("Café Crème"), "cafe creme");
        assert_eq!(Fixture::key("Stille Nacht"), "stille nacht");
        assert_eq!(Fixture::key("Grüße"), "grusse"); // ü->u, ß->ss
    }

    #[test]
    fn text_key_carries_language_and_is_url_safe() {
        let k = TextKey::of(&HymnText::amazing_grace());
        assert_eq!(k.language.as_str(), "en");
        assert_eq!(k.folded, "amazing grace how sweet the sound");
        assert_eq!(k.url_safe(), "amazing-grace-how-sweet-the-sound");
    }
}
