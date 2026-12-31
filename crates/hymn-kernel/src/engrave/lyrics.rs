//! `\lyricmode` emission, driven **exactly** by EPIC-03's [`Alignment`] — the
//! lyrics module never re-aligns, and neither does LilyPond: the score sets
//! `ignoreMelismata`, so LilyPond gives every note (slurred or tied) a lyric
//! token, and this module writes one token per note. A syllable sung on
//! several notes is followed by a blank `_` for each further note, so a melisma
//! a split makes (with no slur in the music) aligns as surely as a slurred
//! one. Continuation syllables are joined by `--`; a word-final melisma gets
//! an extender `__`. Syllables that share one note (an empty span) join the
//! syllable before them in a single token. One `\lyricmode` variable per
//! selected stanza.
//! The verses under the notes are `\lyricmode` variables; the others, when there
//! are more, print as text after the music.
//! A refrain the tune carries is sung once, after the first selected stanza,
//! as most hymnals print it.

use core::ops::Range;

use crate::hymn::Hymn;
use crate::text::Syllable;

use super::Lily;
use super::{EngraveOptions, LyricPlacement, StanzaSelection};

/// The stanzas to print, by index: the ones under the notes and the ones after
/// the music.
pub(super) struct Verses {
    /// The settled placement, never [`LyricPlacement::OnePage`].
    pub(super) placement: LyricPlacement,
    under_notes: Vec<usize>,
    after: Vec<usize>,
}

impl Verses {
    /// The stanzas under the notes, from the top.
    pub(super) fn under_notes(&self) -> &[usize] {
        &self.under_notes
    }

    /// Whether the `nth` verse under the notes prints bold.
    pub(super) fn is_bold(&self, nth: usize) -> bool {
        self.under_notes.len() >= Lily::MANY_VERSES && nth % 2 == 1
    }
}

impl Lily {
    /// From this many verses under the notes on, every second one is bold, so
    /// that the eye keeps to its line.
    const MANY_VERSES: usize = 5;

    /// Spreadsheet-column letters for `i`, starting at `first` (`b'A'` or
    /// `b'a'`): 0 → `A`, 25 → `Z`, 26 → `AA`, 27 → `AB`, … Every index gets a
    /// distinct, all-letter name, as LilyPond variable names require.
    pub(super) fn letters(mut i: usize, first: u8) -> String {
        let mut s = String::new();
        loop {
            s.insert(0, (first + (i % 26) as u8) as char);
            if i < 26 {
                break;
            }
            i = i / 26 - 1;
        }
        s
    }

    /// The LilyPond identifier for the n-th selected stanza: `verseA` … `verseZ`,
    /// then `verseAA`, … (LilyPond variable names must be all-letters, so no
    /// `verse1`). Upper case keeps it apart from a book's lower-case suffix.
    fn verse_name(nth: usize) -> String {
        format!("verse{}", Self::letters(nth, b'A'))
    }

    /// The stanza indices to engrave, in order.
    pub(super) fn selected(hymn: &Hymn, opts: &EngraveOptions) -> Vec<usize> {
        let count = hymn.text().stanzas.len();
        match &opts.stanzas {
            StanzaSelection::All => (0..count).collect(),
            StanzaSelection::Only(indices) => {
                indices.iter().copied().filter(|&i| i < count).collect()
            }
        }
    }

    /// Settle where each selected stanza prints.
    pub(super) fn verses(hymn: &Hymn, opts: &EngraveOptions) -> Verses {
        let (placement, count) = Self::placement(hymn, opts);
        let mut under_notes = Self::selected(hymn, opts);
        let after = under_notes.split_off(count.min(under_notes.len()));
        Verses {
            placement,
            under_notes,
            after,
        }
    }

    /// The verses that follow the music, as a `\\markup` in two columns: each
    /// with its number, "Chorus" where the chorus is sung again, and an empty
    /// line after it. Empty
    /// when every verse is under the notes.
    pub(super) fn verses_after(hymn: &Hymn, verses: &Verses) -> String {
        if verses.after.is_empty() {
            return String::new();
        }
        let refrain = hymn.alignment().refrain.is_some();
        let mut out = String::from("\n\\markup \\fill-line {\n  \"\"\n");
        for column in verses.after.chunks(verses.after.len().div_ceil(2)) {
            // The padding keeps long lines of the two columns apart.
            out.push_str("  \\pad-x #2 \\column {\n    \\vspace #1\n");
            for &stanza in column {
                let Some(lines) = hymn.text().stanzas.get(stanza).map(|s| &s.lines) else {
                    continue;
                };
                out.push_str(&format!(
                    "    \\line {{ \\bold \"{}.\" \\column {{\n",
                    stanza + 1
                ));
                for line in lines {
                    out.push_str(&format!("      {}\n", Self::quoted(&line.text())));
                }
                if refrain {
                    out.push_str("      \\italic \"Chorus\"\n");
                }
                // 1.5 is the height of one empty line.
                out.push_str("    } }\n    \\vspace #1.5\n");
            }
            out.push_str("  }\n");
        }
        out.push_str("  \"\"\n}\n");
        out
    }

    /// Append aligned syllables to a lyric line, one token per note: each
    /// syllable on its first note, then a blank `_` for each further note of
    /// its span. A `--` follows a syllable whose word goes on; otherwise an
    /// extender `__` follows a syllable sung on several notes, so the lyric
    /// visibly spans them. A syllable with an empty span shares the note before
    /// it, so it joins that token: after a space if it starts a word.
    fn push_syllables(line: &mut String, sung: &[(&Syllable, Range<u16>)]) {
        let mut rest = sung.iter().peekable();
        while let Some((syllable, notes)) = rest.next() {
            if !line.is_empty() {
                line.push(' ');
            }
            let mut token = syllable.text.clone();
            while let Some((shared, _)) = rest.next_if(|(_, span)| span.is_empty()) {
                if shared.starts_word {
                    token.push(' ');
                }
                token.push_str(&shared.text);
            }
            line.push_str(&Self::lyric_syllable(&token));
            let extra = notes.end.saturating_sub(notes.start).saturating_sub(1);
            if rest.peek().is_some_and(|(next, _)| !next.starts_word) {
                line.push_str(" --");
            } else if extra > 0 {
                line.push_str(" __");
            }
            for _ in 0..extra {
                line.push_str(" _");
            }
        }
    }

    /// The syllables a verse sings on one phrase of the tune, each with its notes.
    /// `chorus` is the phrase that opens the chorus, which only the first verse
    /// has under the notes.
    pub(super) fn sung(
        hymn: &Hymn,
        stanza: usize,
        first: bool,
        chorus: Option<usize>,
        phrase: usize,
    ) -> Vec<(&Syllable, Range<u16>)> {
        let text = hymn.text();
        if let Some(line) = chorus.and_then(|chorus| phrase.checked_sub(chorus)) {
            let words = text.refrain.as_ref().and_then(|r| r.lines.get(line));
            let notes = hymn.alignment().refrain.as_ref();
            return match (words, notes.and_then(|r| r.phrases.get(line))) {
                (Some(words), Some(notes)) if first => {
                    words.syllables.iter().zip(notes.iter().cloned()).collect()
                }
                _ => Vec::new(),
            };
        }
        let spans = hymn.alignment().stanzas.get(stanza);
        spans
            .and_then(|s| s.phrases.get(phrase))
            .into_iter()
            .flatten()
            .filter_map(|span| {
                let r = span.syllable;
                let line = text.stanzas.get(r.stanza)?.lines.get(r.line)?;
                Some((line.syllables.get(r.index)?, span.notes.clone()))
            })
            .collect()
    }

    /// One stanza's lyric line, built by walking its alignment spans in order and
    /// resolving each to its authored syllable.
    fn stanza_lyrics(hymn: &Hymn, stanza: usize) -> String {
        let text = hymn.text();
        let Some(stanza_alignment) = hymn.alignment().stanzas.get(stanza) else {
            return String::new();
        };
        let sung: Vec<(&Syllable, Range<u16>)> = stanza_alignment
            .phrases
            .iter()
            .flatten()
            .filter_map(|span| {
                let r = span.syllable;
                text.stanzas
                    .get(r.stanza)
                    .and_then(|s| s.lines.get(r.line))
                    .and_then(|l| l.syllables.get(r.index))
                    .map(|syllable| (syllable, span.notes.clone()))
            })
            .collect();
        let mut line = String::new();
        Self::push_syllables(&mut line, &sung);
        line
    }

    /// Append the refrain's syllables to `line`, walking the refrain alignment.
    /// Nothing when the hymn has no aligned refrain.
    fn push_refrain(line: &mut String, hymn: &Hymn) {
        let (Some(refrain), Some(alignment)) = (&hymn.text().refrain, &hymn.alignment().refrain)
        else {
            return;
        };
        let sung: Vec<(&Syllable, Range<u16>)> = refrain
            .lines
            .iter()
            .zip(&alignment.phrases)
            .flat_map(|(text_line, notes_line)| {
                text_line.syllables.iter().zip(notes_line.iter().cloned())
            })
            .collect();
        Self::push_syllables(line, &sung);
    }

    /// The `verseX = \lyricmode { … }` definitions and the variable names to
    /// reference from the score, in stanza order. `suffix` namespaces the variable
    /// names for a book (empty for a standalone hymn).
    pub(super) fn lyric_definitions(
        hymn: &Hymn,
        verses: &Verses,
        suffix: &str,
    ) -> (String, Vec<String>) {
        let mut defs = String::new();
        let mut names = Vec::new();
        for (nth, stanza) in verses.under_notes.iter().copied().enumerate() {
            let name = format!("{}{suffix}", Self::verse_name(nth));
            let mut line = Self::stanza_lyrics(hymn, stanza);
            if nth == 0 {
                Self::push_refrain(&mut line, hymn);
            }
            if !verses.after.is_empty() {
                line.insert_str(0, &format!("\\set stanza = \"{}.\" ", stanza + 1));
            }
            if verses.is_bold(nth) {
                line.insert_str(0, "\\override LyricText.font-series = #'bold ");
            }
            defs.push_str(&format!("{name} = \\lyricmode {{ {line} }}\n"));
            names.push(name);
        }
        if !defs.is_empty() {
            defs.push('\n');
        }
        (defs, names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engrave_lyrics_lily_verse_name_counts_past_z() {
        assert_eq!(Lily::verse_name(0), "verseA");
        assert_eq!(Lily::verse_name(25), "verseZ");
        assert_eq!(Lily::verse_name(26), "verseAA");
        assert_eq!(Lily::verse_name(27), "verseAB");
        assert_eq!(Lily::verse_name(701), "verseZZ");
        assert_eq!(Lily::verse_name(702), "verseAAA");
    }

    #[test]
    fn engrave_lyrics_lily_push_syllables_writes_one_token_per_note() {
        let jew = Syllable {
            text: "Jew".to_owned(),
            starts_word: true,
        };
        let ry = Syllable {
            text: "ry".to_owned(),
            starts_word: false,
        };
        let joy = Syllable::word("joy");
        let mut line = String::new();
        Lily::push_syllables(&mut line, &[(&jew, 0..2), (&ry, 2..3), (&joy, 3..6)]);
        // Word-internal melisma: hyphen, then a blank for the second note.
        // Word-final melisma: extender, then a blank per further note.
        assert_eq!(line, "Jew -- _ ry joy __ _ _");
    }

    #[test]
    fn engrave_lyrics_lily_push_syllables_joins_syllables_that_share_a_note() {
        let on = Syllable::word("on");
        let this = Syllable::word("this");
        let won = Syllable::word("won");
        let der = Syllable {
            text: "der".to_owned(),
            starts_word: false,
        };
        let ful = Syllable {
            text: "ful".to_owned(),
            starts_word: false,
        };
        let sung = [
            (&on, 0..1),
            (&this, 1..1),
            (&won, 1..2),
            (&der, 2..2),
            (&ful, 2..3),
        ];
        let mut line = String::new();
        Lily::push_syllables(&mut line, &sung);
        // One token per note: two words keep their space, one word closes up.
        assert_eq!(line, "\"on this\" wonder -- ful");
    }

    #[test]
    fn engrave_lyrics_lily_verse_name_is_unique_and_all_letters() {
        let names: std::collections::HashSet<String> = (0..2000).map(Lily::verse_name).collect();
        assert_eq!(names.len(), 2000);
        assert!(
            names
                .iter()
                .all(|n| n.chars().all(|c| c.is_ascii_alphabetic()))
        );
    }
}
