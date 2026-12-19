//! `\lyricmode` emission, driven **exactly** by EPIC-03's [`Alignment`] — the
//! lyrics module never re-aligns. Continuation syllables become `--`; melismata
//! are handled by the slurs the score emits (LilyPond extends a slurred note's
//! syllable automatically). One `\lyricmode` variable per selected stanza.

use crate::hymn::Hymn;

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

    /// One stanza's lyric line, built by walking its alignment spans in order and
    /// resolving each to its authored syllable.
    fn stanza_lyrics(hymn: &Hymn, stanza: usize) -> String {
        let text = hymn.text();
        let Some(stanza_alignment) = hymn.alignment().stanzas.get(stanza) else {
            return String::new();
        };
        let mut line = String::new();
        let mut first = true;
        for phrase_spans in &stanza_alignment.phrases {
            for span in phrase_spans {
                let r = span.syllable;
                let Some(syllable) = text
                    .stanzas
                    .get(r.stanza)
                    .and_then(|s| s.lines.get(r.line))
                    .and_then(|l| l.syllables.get(r.index))
                else {
                    continue;
                };
                let token = Self::lyric_syllable(&syllable.text);
                if syllable.starts_word {
                    if !first {
                        line.push(' ');
                    }
                    line.push_str(&token);
                } else {
                    line.push_str(" -- ");
                    line.push_str(&token);
                }
                // A syllable sung over more than one note (a melisma) gets an
                // extender line so the lyric visibly spans the slur.
                if span.notes.end.saturating_sub(span.notes.start) > 1 {
                    line.push_str(" __");
                }
                first = false;
            }
        }
        line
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
            defs.push_str(&format!(
                "{name} = \\lyricmode {{ {} }}\n",
                Self::stanza_lyrics(hymn, stanza)
            ));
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
