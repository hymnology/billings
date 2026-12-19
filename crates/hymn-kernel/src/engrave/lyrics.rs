//! `\lyricmode` emission, driven **exactly** by EPIC-03's [`Alignment`] — the
//! lyrics module never re-aligns. Continuation syllables become `--`; melismata
//! are handled by the slurs the score emits (LilyPond extends a slurred note's
//! syllable automatically). One `\lyricmode` variable per selected stanza.
//! A refrain the tune carries is sung once, after the first selected stanza,
//! as most hymnals print it.

use core::ops::Range;

use crate::hymn::Hymn;
use crate::text::Syllable;

use super::Lily;
use super::{EngraveOptions, StanzaSelection};

impl Lily {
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
    fn selected(hymn: &Hymn, opts: &EngraveOptions) -> Vec<usize> {
        let count = hymn.text().stanzas.len();
        match &opts.stanzas {
            StanzaSelection::All => (0..count).collect(),
            StanzaSelection::Only(indices) => {
                indices.iter().copied().filter(|&i| i < count).collect()
            }
        }
    }

    /// Append one aligned syllable to a lyric line: a space before a word
    /// start, ` -- ` before a continuation, and an extender ` __` when it is
    /// sung over more than one note (a melisma), so the lyric visibly spans the
    /// slur.
    fn push_syllable(line: &mut String, syllable: &Syllable, notes: &Range<u16>) {
        let token = Self::lyric_syllable(&syllable.text);
        if !syllable.starts_word {
            line.push_str(" -- ");
        } else if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&token);
        if notes.end.saturating_sub(notes.start) > 1 {
            line.push_str(" __");
        }
    }

    /// One stanza's lyric line, built by walking its alignment spans in order and
    /// resolving each to its authored syllable.
    fn stanza_lyrics(hymn: &Hymn, stanza: usize) -> String {
        let text = hymn.text();
        let Some(stanza_alignment) = hymn.alignment().stanzas.get(stanza) else {
            return String::new();
        };
        let mut line = String::new();
        for span in stanza_alignment.phrases.iter().flatten() {
            let r = span.syllable;
            if let Some(syllable) = text
                .stanzas
                .get(r.stanza)
                .and_then(|s| s.lines.get(r.line))
                .and_then(|l| l.syllables.get(r.index))
            {
                Self::push_syllable(&mut line, syllable, &span.notes);
            }
        }
        line
    }

    /// Append the refrain's syllables to `line`, walking the refrain alignment.
    /// Nothing when the hymn has no aligned refrain.
    fn push_refrain(line: &mut String, hymn: &Hymn) {
        let (Some(refrain), Some(alignment)) = (&hymn.text().refrain, &hymn.alignment().refrain)
        else {
            return;
        };
        for (text_line, notes_line) in refrain.lines.iter().zip(&alignment.phrases) {
            for (syllable, notes) in text_line.syllables.iter().zip(notes_line) {
                Self::push_syllable(line, syllable, notes);
            }
        }
    }

    /// The `verseX = \lyricmode { … }` definitions and the variable names to
    /// reference from the score, in stanza order. `suffix` namespaces the variable
    /// names for a book (empty for a standalone hymn).
    pub(crate) fn lyric_definitions(
        hymn: &Hymn,
        opts: &EngraveOptions,
        suffix: &str,
    ) -> (String, Vec<String>) {
        let mut defs = String::new();
        let mut names = Vec::new();
        for (nth, stanza) in Self::selected(hymn, opts).into_iter().enumerate() {
            let name = format!("{}{suffix}", Self::verse_name(nth));
            let mut line = Self::stanza_lyrics(hymn, stanza);
            if nth == 0 {
                Self::push_refrain(&mut line, hymn);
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
