//! `\lyricmode` emission, driven **exactly** by EPIC-03's [`Alignment`] — the
//! lyrics module never re-aligns. Continuation syllables become `--`; melismata
//! are handled by the slurs the score emits (LilyPond extends a slurred note's
//! syllable automatically). One `\lyricmode` variable per selected stanza.

use crate::hymn::Hymn;

use super::Lily;
use super::{EngraveOptions, StanzaSelection};

impl Lily {
    /// The LilyPond identifier for the n-th selected stanza: `verseA`, `verseB`, …
    /// (LilyPond variable names must be all-letters, so no `verse1`).
    fn verse_name(nth: usize) -> String {
        // 26 letters is far more than any hymn's stanza count; wrap defensively.
        let letter = (b'A' + (nth % 26) as u8) as char;
        format!("verse{letter}")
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
