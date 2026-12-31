//! Whether the words under the notes have room for a wider gap between them.
//!
//! The kernel fixes the line breaks (see [`Lily::printed_lines`]), so LilyPond
//! cannot move a bar to the next line when the words grow: a full line runs past
//! the right margin instead, without a warning. The estimate here finds such
//! lines first; hymn-render's `one_page` test holds it to LilyPond's output.

use core::ops::Range;

use crate::hymn::Hymn;
use crate::tune::melody::Event;

use super::lyrics::Verses;
use super::{EngraveOptions, Lily, Paper};

// Widths in tenths of a staff space (the gap between two staff lines).
/// The wider gap between two words. LilyPond's own is 4.5.
const WORD_GAP: u32 = 10;
/// The least space between two syllables of one word.
const SYLLABLE_GAP: u32 = 3;
/// The least space from one note to the next.
const NOTE: u32 = 15;
/// Clef, key and time before the first note.
const PREFIX: u32 = 80;
/// How much wider bold letters are, in percent.
const BOLD: u32 = 109;

/// LilyPond's default left and right margins together, in micrometers.
const MARGINS_UM: u32 = 30_000;
/// A tenth of a staff space, in micrometers, per point of staff size.
const TENTH_SPACE_UM: f32 = 8.79;

impl Paper {
    fn width_um(self) -> u32 {
        match self {
            Paper::A4 => 210_000,
            Paper::Letter => 215_900,
        }
    }
}

/// The words on one note: their width, and whether they start a word.
struct Token {
    note: usize,
    width: u32,
    starts_word: bool,
}

impl Token {
    /// The width of `text` in the lyric font, from its letter classes.
    fn width(text: &str, bold: bool) -> u32 {
        let permille: u32 = text
            .chars()
            .map(|c| match c {
                'i' | 'j' | 'l' | ' ' | '\'' | '’' | ',' | '.' | ';' | ':' | '!' | '-' => 300,
                'c' | 'f' | 'r' | 's' | 't' => 430,
                'm' | 'w' => 830,
                c if c.is_uppercase() => 720,
                _ => 560,
            })
            .fold(0, u32::saturating_add);
        // The letters are 2.47 staff spaces high (one em).
        let regular = permille.saturating_mul(247) / 10_000;
        if bold {
            regular.saturating_mul(BOLD) / 100
        } else {
            regular
        }
    }
}

impl Lily {
    /// The `\context` line that widens the gap between words, or nothing when a
    /// printed line has no room for it. `opts` has the settled staff size.
    pub(super) fn word_gap(hymn: &Hymn, opts: &EngraveOptions, verses: &Verses) -> &'static str {
        let line_width = (opts.paper.width_um() - MARGINS_UM) as f32
            / (TENTH_SPACE_UM * f32::from(opts.staff_size));
        // Without fixed line breaks LilyPond makes its own room.
        let fits = Self::printed_lines(hymn.arrangement()).is_none_or(|lines| {
            lines
                .into_iter()
                .all(|line| Self::words_width(hymn, verses, line) as f32 <= line_width)
        });
        if fits {
            "    \\context { \\Lyrics \\override LyricSpace.minimum-distance = #1.0 }\n"
        } else {
            ""
        }
    }

    /// The least width of one printed line with the wider gap. Every verse holds
    /// its own words apart, and all verses share the notes.
    fn words_width(hymn: &Hymn, verses: &Verses, line: Range<usize>) -> u32 {
        let (notes, rows) = Self::tokens(hymn, verses, line);
        let mut rows: Vec<_> = rows.iter().map(|row| row.iter().peekable()).collect();
        // For each verse, the right edge of its last word.
        let mut edges: Vec<Option<u32>> = vec![None; rows.len()];
        let mut at = 0_u32;
        for note in 0..notes {
            let here: Vec<Option<&Token>> = rows
                .iter_mut()
                .map(|row| row.next_if(|token| token.note == note))
                .collect();
            let mut next = if note == 0 {
                0
            } else {
                at.saturating_add(NOTE)
            };
            for (token, edge) in here.iter().zip(&edges) {
                if let (Some(token), Some(edge)) = (token, edge) {
                    let gap = if token.starts_word {
                        WORD_GAP
                    } else {
                        SYLLABLE_GAP
                    };
                    next = next.max(edge.saturating_add(gap).saturating_add(token.width / 2));
                }
            }
            at = next;
            for (token, edge) in here.iter().zip(&mut edges) {
                if let Some(token) = token {
                    *edge = Some(at.saturating_add(token.width / 2));
                }
            }
        }
        let right = edges.into_iter().flatten().fold(at, u32::max);
        right.saturating_add(PREFIX)
    }

    /// The number of notes on a printed line, and the words of each verse there,
    /// with the notes counted from the start of the line.
    fn tokens(hymn: &Hymn, verses: &Verses, line: Range<usize>) -> (usize, Vec<Vec<Token>>) {
        let phrases = &hymn.tune().melody.phrases;
        let chorus = Self::chorus_start(hymn);
        let mut rows: Vec<Vec<Token>> = Vec::new();
        let mut notes = 0;
        for (nth, stanza) in verses.under_notes().iter().enumerate() {
            let bold = verses.is_bold(nth);
            let mut row: Vec<Token> = Vec::new();
            notes = 0;
            for phrase in line.clone() {
                let mut words: Vec<(String, bool, usize)> = Vec::new();
                for (syllable, span) in Self::sung(hymn, *stanza, nth == 0, chorus, phrase) {
                    match words.last_mut() {
                        // It shares the note of the syllable before it.
                        Some((text, _, _)) if span.is_empty() => {
                            if syllable.starts_word {
                                text.push(' ');
                            }
                            text.push_str(&syllable.text);
                        }
                        _ => words.push((
                            syllable.text.clone(),
                            syllable.starts_word,
                            notes + usize::from(span.start),
                        )),
                    }
                }
                row.extend(words.into_iter().map(|(text, starts_word, note)| Token {
                    note,
                    width: Token::width(&text, bold),
                    starts_word,
                }));
                notes += phrases.get(phrase).map_or(0, |p| {
                    p.events
                        .iter()
                        .filter(|ev| matches!(ev, Event::Note { .. }))
                        .count()
                });
            }
            rows.push(row);
        }
        (notes, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::{HymnId, PairingPolicy};
    use crate::text::HymnText;
    use crate::tune::{Arrangement, Tune};

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        /// Amazing Grace, each syllable of the first stanza's lines as `edit`
        /// leaves it.
        fn hymn(edit: fn(&mut String)) -> Hymn {
            let mut text = HymnText::amazing_grace();
            for line in &mut text.stanzas[0].lines {
                line.syllables.iter_mut().for_each(|s| edit(&mut s.text));
            }
            Hymn::pair(
                HymnId::new("amazing-grace-azmon").unwrap(),
                text,
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn word_gap(hymn: &Hymn) -> &'static str {
            let opts = EngraveOptions::default();
            Lily::word_gap(hymn, &opts, &Lily::verses(hymn, &opts))
        }
    }

    #[test]
    fn engrave_width_lily_word_gap_is_wider_when_every_line_has_room() {
        assert!(Fixture::word_gap(&Fixture::hymn(|_| {})).contains("minimum-distance = #1.0"));
    }

    #[test]
    fn engrave_width_lily_word_gap_stays_when_a_line_is_full() {
        let long = Fixture::hymn(|s| s.push_str("mmmmmm"));
        assert_eq!(Fixture::word_gap(&long), "");
    }

    #[test]
    fn engrave_width_token_width_counts_letter_classes_and_bold() {
        assert!(Token::width("mm", false) > Token::width("ii", false));
        assert!(Token::width("mercy", true) > Token::width("mercy", false));
        assert_eq!(Token::width("", true), 0);
    }
}
