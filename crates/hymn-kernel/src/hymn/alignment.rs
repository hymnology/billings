//! Syllable-to-note alignment: which notes each syllable of each stanza
//! occupies. A melisma (a slurred/tied group) is one syllable over several
//! notes, so a syllable maps to a *range* of notes, not a single one.
//!
//! The mechanical path consumes a line's syllables in order against a phrase's
//! syllable-bearing note groups; per-stanza overrides let the corpus author a
//! different split for stanzas that need one.

use core::ops::Range;

use crate::text::HymnText;
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};

/// A reference to one authored syllable, by position in the text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SyllableRef {
    /// Zero-based stanza index.
    pub stanza: usize,
    /// Zero-based line index within the stanza.
    pub line: usize,
    /// Zero-based syllable index within the line.
    pub index: usize,
}

/// One syllable and the half-open range of note indices it is sung on. The
/// range spans more than one note for a melisma.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SyllableSpan {
    /// Which syllable.
    pub syllable: SyllableRef,
    /// The note indices (within the phrase, rests excluded) it occupies.
    pub notes: Range<u16>,
}

/// The alignment of one stanza's lines against the tune's phrases.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StanzaAlignment {
    /// One entry per sung line, each holding that line's syllable spans.
    pub phrases: Vec<Vec<SyllableSpan>>,
}

/// The alignment of a text's refrain against the tune's trailing phrases.
/// `phrases[line][index]` is the note range (within that refrain phrase, rests
/// excluded) that refrain syllable `index` of refrain line `line` is sung on.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RefrainAlignment {
    /// One entry per refrain line, each holding one note range per syllable.
    pub phrases: Vec<Vec<Range<u16>>>,
}

/// The alignment of a whole text against a tune.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Alignment {
    /// One entry per stanza.
    pub stanzas: Vec<StanzaAlignment>,
    /// The refrain's alignment, when the text has a refrain and the tune
    /// carries it (its phrase count is the stanza's lines plus the refrain's).
    /// `None` otherwise.
    pub refrain: Option<RefrainAlignment>,
}

/// Why a stanza cannot be aligned to a melody.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AlignError {
    /// The tune has no phrases to align against.
    NoPhrases,
    /// The stanza's line count is not a whole multiple of the phrase count, so
    /// lines cannot be laid over the (possibly repeated) tune.
    PhraseCountMismatch {
        /// Lines in the stanza.
        lines: usize,
        /// Phrases in the tune.
        phrases: usize,
    },
    /// A line has a different number of syllables than its phrase has
    /// syllable-bearing note groups.
    SyllableCountMismatch {
        /// Zero-based line index within the stanza.
        line: usize,
        /// Syllables the line has.
        syllables: usize,
        /// Syllable-bearing note groups the phrase offers.
        notes: usize,
    },
    /// A refrain line has a different number of syllables than its (trailing)
    /// phrase has syllable-bearing note groups.
    RefrainSyllableCountMismatch {
        /// Zero-based line index within the refrain.
        line: usize,
        /// Syllables the refrain line has.
        syllables: usize,
        /// Syllable-bearing note groups the phrase offers.
        notes: usize,
    },
}

impl core::fmt::Display for AlignError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            AlignError::NoPhrases => f.write_str("the tune has no phrases to align against"),
            AlignError::PhraseCountMismatch { lines, phrases } => write!(
                f,
                "stanza has {lines} lines, not a whole multiple of the tune's {phrases} phrases"
            ),
            AlignError::SyllableCountMismatch {
                line,
                syllables,
                notes,
            } => write!(
                f,
                "line {line} has {syllables} syllables but its phrase carries {notes}"
            ),
            AlignError::RefrainSyllableCountMismatch {
                line,
                syllables,
                notes,
            } => write!(
                f,
                "refrain line {line} has {syllables} syllables but its phrase carries {notes}"
            ),
        }
    }
}

impl core::error::Error for AlignError {}

impl Alignment {
    /// The note ranges each syllable-bearing group in a phrase occupies. Length
    /// equals the phrase's `lyric_capacity`; a melisma group spans several notes.
    fn note_groups(phrase: &Phrase) -> Vec<Range<u16>> {
        let mut groups: Vec<Range<u16>> = Vec::new();
        let mut note_idx: u16 = 0;
        let mut prev_tie = false;
        let mut start: Option<u16> = None;
        for ev in &phrase.events {
            match ev {
                Event::Rest { .. } => prev_tie = false,
                Event::Note { tie, slur, .. } => {
                    let continuation = prev_tie || matches!(slur, SlurFlag::Continue);
                    if !continuation {
                        if let Some(s) = start {
                            groups.push(s..note_idx);
                        }
                        start = Some(note_idx);
                    }
                    note_idx = note_idx.saturating_add(1);
                    prev_tie = *tie;
                }
            }
        }
        if let Some(s) = start {
            groups.push(s..note_idx);
        }
        groups
    }

    /// Align one stanza (index `s`) against a melody's phrases, mechanically.
    ///
    /// When the tune carries the text's refrain — its phrase count is exactly
    /// the stanza's lines plus `refrain_lines` — the stanza aligns to the
    /// leading phrases only and the trailing refrain phrases are skipped. This
    /// keeps alignment in step with [`Meter::fit`](crate::text::meter::Meter::fit),
    /// which calls that shape `Exact`. [`Alignment::align_refrain`] aligns the
    /// refrain to those trailing phrases.
    fn align_stanza(
        s: usize,
        stanza: &crate::text::Stanza,
        melody: &Melody,
        refrain_lines: usize,
    ) -> Result<StanzaAlignment, AlignError> {
        let mut phrase_count = melody.phrases.len();
        if refrain_lines > 0 && phrase_count == stanza.lines.len() + refrain_lines {
            phrase_count = stanza.lines.len();
        }
        if phrase_count == 0 {
            return Err(AlignError::NoPhrases);
        }
        if !stanza.lines.len().is_multiple_of(phrase_count) {
            return Err(AlignError::PhraseCountMismatch {
                lines: stanza.lines.len(),
                phrases: phrase_count,
            });
        }

        let mut phrases = Vec::with_capacity(stanza.lines.len());
        for (li, line) in stanza.lines.iter().enumerate() {
            let groups = Self::note_groups(&melody.phrases[li % phrase_count]);
            if line.syllable_count() != groups.len() {
                return Err(AlignError::SyllableCountMismatch {
                    line: li,
                    syllables: line.syllable_count(),
                    notes: groups.len(),
                });
            }
            let spans = groups
                .into_iter()
                .enumerate()
                .map(|(i, notes)| SyllableSpan {
                    syllable: SyllableRef {
                        stanza: s,
                        line: li,
                        index: i,
                    },
                    notes,
                })
                .collect();
            phrases.push(spans);
        }
        Ok(StanzaAlignment { phrases })
    }

    /// Align the text's refrain against the melody's trailing phrases, when the
    /// tune carries it: its phrase count is the first stanza's lines plus the
    /// refrain's lines (the shape `align_stanza` skips). `Ok(None)` when there
    /// is no refrain or the tune does not carry it.
    fn align_refrain(
        text: &HymnText,
        melody: &Melody,
    ) -> Result<Option<RefrainAlignment>, AlignError> {
        let (Some(refrain), Some(first)) = (&text.refrain, text.stanzas.first()) else {
            return Ok(None);
        };
        let stanza_lines = first.lines.len();
        if refrain.lines.is_empty() || melody.phrases.len() != stanza_lines + refrain.lines.len() {
            return Ok(None);
        }
        let mut phrases = Vec::with_capacity(refrain.lines.len());
        for (li, line) in refrain.lines.iter().enumerate() {
            let groups = Self::note_groups(&melody.phrases[stanza_lines + li]);
            if line.syllable_count() != groups.len() {
                return Err(AlignError::RefrainSyllableCountMismatch {
                    line: li,
                    syllables: line.syllable_count(),
                    notes: groups.len(),
                });
            }
            phrases.push(groups);
        }
        Ok(Some(RefrainAlignment { phrases }))
    }

    /// Mechanically align every stanza of `text` against `melody`. The first stanza
    /// that cannot be aligned is reported (with its index), and never a panic.
    pub fn of(text: &HymnText, melody: &Melody) -> Result<Alignment, (usize, AlignError)> {
        Self::of_with_overrides(text, melody, &[])
    }

    /// Like [`Alignment::of`], but stanzas whose index appears in `overrides` take the
    /// supplied [`StanzaAlignment`] verbatim; every other stanza is aligned
    /// mechanically. The refrain is always aligned mechanically; a refrain
    /// error is reported against stanza 0, the stanza it first follows.
    pub fn of_with_overrides(
        text: &HymnText,
        melody: &Melody,
        overrides: &[(usize, StanzaAlignment)],
    ) -> Result<Alignment, (usize, AlignError)> {
        let refrain_lines = text.refrain.as_ref().map_or(0, |r| r.lines.len());
        let mut stanzas = Vec::with_capacity(text.stanzas.len());
        for (s, stanza) in text.stanzas.iter().enumerate() {
            if let Some((_, override_alignment)) = overrides.iter().find(|(idx, _)| *idx == s) {
                stanzas.push(override_alignment.clone());
            } else {
                stanzas.push(
                    Self::align_stanza(s, stanza, melody, refrain_lines).map_err(|e| (s, e))?,
                );
            }
        }
        let refrain = Self::align_refrain(text, melody).map_err(|e| (0, e))?;
        Ok(Alignment { stanzas, refrain })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::Tune;
    use crate::tune::melody::{Phrase, SlurFlag};

    #[test]
    fn exact_cm_fit_maps_every_syllable_to_one_note() {
        let ag = HymnText::amazing_grace();
        let azmon = Tune::azmon();
        let alignment = Alignment::of(&ag, &azmon.melody).unwrap();

        assert_eq!(alignment.stanzas.len(), 1);
        let stanza0 = &alignment.stanzas[0];
        // Four lines, matching the four phrases.
        assert_eq!(stanza0.phrases.len(), 4);
        // Line 0 (8 syllables) -> 8 single-note spans.
        assert_eq!(stanza0.phrases[0].len(), 8);
        for (i, span) in stanza0.phrases[0].iter().enumerate() {
            assert_eq!(span.notes, i as u16..i as u16 + 1);
        }
    }

    #[test]
    fn carried_refrain_aligns_stanza_to_leading_phrases() {
        // CM text + a two-line refrain (8.6) against a tune whose capacity is
        // stanza-plus-refrain (8.6.8.6.8.6): the meter check calls this Exact,
        // so the stanza must align to the first four phrases and skip the
        // trailing refrain phrases.
        let mut text = HymnText::amazing_grace();
        let refrain_lines = text.stanzas[0].lines[..2].to_vec();
        text.refrain = Some(crate::text::Refrain {
            lines: refrain_lines,
        });
        let mut tune = Tune::azmon();
        let extra = tune.melody.phrases[..2].to_vec();
        tune.melody.phrases.extend(extra);

        let alignment = Alignment::of(&text, &tune.melody).unwrap();

        assert_eq!(alignment.stanzas.len(), 1);
        assert_eq!(alignment.stanzas[0].phrases.len(), 4);
        assert_eq!(alignment.stanzas[0].phrases[0].len(), 8);
        assert_eq!(alignment.stanzas[0].phrases[3].len(), 6);
    }

    #[test]
    fn hymn_alignment_alignment_of_aligns_carried_refrain_to_trailing_phrases() {
        // CM stanza + an 8.6 refrain against 8.6.8.6.8.6: the refrain's two
        // lines take the tune's last two phrases, one note per syllable.
        let mut text = HymnText::amazing_grace();
        let refrain_lines = text.stanzas[0].lines[..2].to_vec();
        text.refrain = Some(crate::text::Refrain {
            lines: refrain_lines,
        });
        let mut tune = Tune::azmon();
        let extra = tune.melody.phrases[..2].to_vec();
        tune.melody.phrases.extend(extra);

        let alignment = Alignment::of(&text, &tune.melody).unwrap();

        let refrain = alignment.refrain.expect("the carried refrain is aligned");
        assert_eq!(refrain.phrases.len(), 2);
        assert_eq!(refrain.phrases[0].len(), 8);
        assert_eq!(refrain.phrases[1].len(), 6);
        assert_eq!(refrain.phrases[1][5], 5..6);
    }

    #[test]
    fn hymn_alignment_alignment_of_has_no_refrain_without_one() {
        let alignment = Alignment::of(&HymnText::amazing_grace(), &Tune::azmon().melody).unwrap();
        assert_eq!(alignment.refrain, None);
    }

    #[test]
    fn hymn_alignment_alignment_of_reports_refrain_syllable_mismatch() {
        // The refrain's first line has 9 syllables; its phrase carries 8.
        let mut text = HymnText::amazing_grace();
        let mut refrain_lines = text.stanzas[0].lines[..2].to_vec();
        refrain_lines[0]
            .syllables
            .push(crate::text::Syllable::word("extra"));
        text.refrain = Some(crate::text::Refrain {
            lines: refrain_lines,
        });
        let mut tune = Tune::azmon();
        let extra = tune.melody.phrases[..2].to_vec();
        tune.melody.phrases.extend(extra);

        assert_eq!(
            Alignment::of(&text, &tune.melody),
            Err((
                0,
                AlignError::RefrainSyllableCountMismatch {
                    line: 0,
                    syllables: 9,
                    notes: 8,
                }
            ))
        );
    }

    #[test]
    fn melisma_span_covers_more_than_one_note() {
        use crate::tune::melody::{Event, Melody};
        use crate::tune::pitch::{Pitch, Step};
        // A single-line, single-phrase text/tune where the phrase's one syllable
        // is a two-note melisma.
        let note = |step, slur| Event::Note {
            pitch: Pitch {
                step,
                alter: 0,
                octave: 4,
            },
            dur: crate::tune::duration::Dur::quarter(),
            tie: false,
            slur,
            fermata: false,
        };
        let melody = Melody::new(vec![Phrase::new(vec![
            note(Step::C, SlurFlag::Start),
            note(Step::D, SlurFlag::Continue),
        ])]);

        // One-syllable, one-line text.
        let mut text = HymnText::amazing_grace();
        text.meter = "1".parse().unwrap();
        text.stanzas = vec![crate::text::Stanza {
            lines: vec![crate::text::Line {
                syllables: vec![crate::text::Syllable::word("A")],
            }],
        }];

        let alignment = Alignment::of(&text, &melody).unwrap();
        let span = &alignment.stanzas[0].phrases[0][0];
        assert_eq!(span.notes, 0..2, "melisma covers both notes");
    }

    #[test]
    fn syllable_surplus_is_unalignable() {
        let mut ag = HymnText::amazing_grace();
        // Add a ninth syllable to line 0 (AZMON phrase 0 has 8).
        ag.stanzas[0].lines[0]
            .syllables
            .push(crate::text::Syllable::word("extra"));
        let azmon = Tune::azmon();
        assert_eq!(
            Alignment::of(&ag, &azmon.melody),
            Err((
                0,
                AlignError::SyllableCountMismatch {
                    line: 0,
                    syllables: 9,
                    notes: 8,
                }
            ))
        );
    }

    #[test]
    fn syllable_deficit_is_unalignable() {
        let mut ag = HymnText::amazing_grace();
        ag.stanzas[0].lines[0].syllables.pop(); // 7 where AZMON wants 8
        let azmon = Tune::azmon();
        assert!(matches!(
            Alignment::of(&ag, &azmon.melody),
            Err((0, AlignError::SyllableCountMismatch { line: 0, .. }))
        ));
    }

    #[test]
    fn override_is_consumed_and_mechanical_elsewhere() {
        // Two-stanza text; stanza 0 overridden, stanza 1 aligned mechanically.
        let mut ag = HymnText::amazing_grace();
        ag.stanzas.push(ag.stanzas[0].clone());
        let azmon = Tune::azmon();

        // A distinctive override the mechanical path would never produce.
        let sentinel = StanzaAlignment {
            phrases: vec![vec![SyllableSpan {
                syllable: SyllableRef {
                    stanza: 0,
                    line: 0,
                    index: 0,
                },
                notes: 0..99,
            }]],
        };
        let alignment =
            Alignment::of_with_overrides(&ag, &azmon.melody, &[(0, sentinel.clone())]).unwrap();

        assert_eq!(alignment.stanzas[0], sentinel, "override taken verbatim");
        // Stanza 1 got the real mechanical alignment (four full phrases).
        assert_eq!(alignment.stanzas[1].phrases.len(), 4);
        assert_eq!(alignment.stanzas[1].phrases[0].len(), 8);
    }
}
