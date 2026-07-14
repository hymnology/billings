//! # `text` — the Hymn Text domain (EPIC-01)
//!
//! The **words** side of hymnody, modeled with no reference to tunes, files,
//! or formats. A [`HymnText`] is a poem with explicit syllabification, a
//! declared meter, attribution, and reference metadata — addressable and
//! scannable entirely on its own. Pairing to tunes is EPIC-03's job.

pub mod meter;
pub mod scan;

#[cfg(test)]
pub mod fixtures;

use core::fmt;
use core::str::FromStr;

use meter::Meter;

// Provenance vocabulary lives in `common`; re-exported here so EPIC-01's public
// paths (`hymn_kernel::text::Rights`, etc.) keep working.
pub use crate::common::{Credit, CreditRole, PdBasis, Rights, SourceRef, YearRange};
use crate::common::{Slug, SlugError};

/// A human-meaningful, validated slug identifying a [`HymnText`],
/// e.g. `while-shepherds-watched`. See [`Slug`](crate::common::Slug) for the
/// grammar.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TextId(Slug);

/// Why a candidate string is not a valid [`TextId`] slug. Alias of
/// [`SlugError`](crate::common::SlugError).
pub type TextIdError = SlugError;

impl TextId {
    /// Validate `s` as a slug and construct a [`TextId`].
    pub fn new(s: &str) -> Result<Self, TextIdError> {
        Ok(TextId(Slug::new(s)?))
    }

    /// The slug as a string slice.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl FromStr for TextId {
    type Err = TextIdError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for TextId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

// ---------------------------------------------------------------------------
// Text structure (Phase 2a): the poem itself, as sung syllables.
// ---------------------------------------------------------------------------

/// One sung syllable. The corpus authors the break; the kernel trusts it —
/// hyphenation is a locale/dictionary concern, an adapter's job, never a total
/// function of a string (see EPIC-01 Context).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Syllable {
    /// The syllable's characters as sung/printed (no separators).
    pub text: String,
    /// Whether this syllable begins a new word. Governs spacing in display
    /// text and `--` joins in LilyPond lyric mode (EPIC-05).
    pub starts_word: bool,
}

impl Syllable {
    /// A word-initial syllable.
    pub fn word(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            starts_word: true,
        }
    }

    /// A syllable continuing the current word.
    pub fn cont(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            starts_word: false,
        }
    }
}

/// One sung line: a sequence of syllables. Storing syllables (not a string) is
/// deliberate — the syllable is the unit tune alignment (EPIC-03) and LilyPond
/// lyric mode (EPIC-05) consume. Display text is a pure fold; the reverse would
/// be dictionary-flavored guesswork.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Line {
    /// The line's syllables, in singing order.
    pub syllables: Vec<Syllable>,
}

impl Line {
    /// Reconstruct display text: syllables concatenated, a single space before
    /// each word-initial syllable except the first. A total, pure fold.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, syllable) in self.syllables.iter().enumerate() {
            if syllable.starts_word && i != 0 {
                out.push(' ');
            }
            out.push_str(&syllable.text);
        }
        out
    }

    /// Number of sung syllables — the unit metrical scanning counts.
    pub fn syllable_count(&self) -> usize {
        self.syllables.len()
    }
}

/// A stanza: an ordered group of lines.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Stanza {
    /// The stanza's lines, in order.
    pub lines: Vec<Line>,
}

/// A refrain: structurally its own thing, not a stanza that happens to repeat.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Refrain {
    /// The refrain's lines, in order.
    pub lines: Vec<Line>,
}

// ---------------------------------------------------------------------------
// Attribution, rights & reference metadata (Phase 2b).
// ---------------------------------------------------------------------------

/// A BCP-47-ish language tag, newtyped. No locale I/O — the kernel stores the
/// tag, it does not resolve it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Language(String);

impl Language {
    /// Wrap a language tag (e.g. `en`, `de`, `la`).
    pub fn new(tag: impl Into<String>) -> Self {
        Self(tag.into())
    }

    /// The tag as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Everyone credited on a text. A single role-tagged list rather than parallel
/// vecs, so a versifier (common in hymnody) has a home alongside authors and
/// translators.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct TextAttribution {
    /// All credited people, in corpus order.
    pub credits: Vec<Credit>,
}

impl TextAttribution {
    /// Credits filtered to a single role.
    pub fn by_role(&self, role: CreditRole) -> impl Iterator<Item = &Credit> {
        self.credits.iter().filter(move |c| c.role == role)
    }

    /// The authors.
    pub fn authors(&self) -> impl Iterator<Item = &Credit> {
        self.by_role(CreditRole::Author)
    }

    /// The translators.
    pub fn translators(&self) -> impl Iterator<Item = &Credit> {
        self.by_role(CreditRole::Translator)
    }

    /// The versifiers.
    pub fn versifiers(&self) -> impl Iterator<Item = &Credit> {
        self.by_role(CreditRole::Versifier)
    }
}

/// A subject tag, newtyped.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Topic(
    /// The tag text.
    pub String,
);

impl fmt::Display for Topic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A scripture citation the text draws on.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ScriptureRef {
    /// The book (e.g. `Luke`).
    pub book: String,
    /// The chapter/verse locator (e.g. `2:8-14`).
    pub verses: String,
}

// ---------------------------------------------------------------------------
// The aggregate.
// ---------------------------------------------------------------------------

/// The **HymnText** aggregate: a poem with explicit syllabification, a declared
/// meter, attribution, and reference metadata — independent of any tune.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HymnText {
    /// Stable slug identity.
    pub id: TextId,
    /// The first line — the hymnal's primary human-facing key.
    pub incipit: String,
    /// A title, when distinct from the incipit.
    pub title: Option<String>,
    /// The text's language.
    pub language: Language,
    /// The declared meter.
    pub meter: Meter,
    /// The stanzas, in order (non-empty in a well-formed text).
    pub stanzas: Vec<Stanza>,
    /// A structural refrain, if the text has one.
    pub refrain: Option<Refrain>,
    /// Who is credited.
    pub attribution: TextAttribution,
    /// Where the text was found.
    pub origin: Vec<SourceRef>,
    /// Subject tags.
    pub topics: Vec<Topic>,
    /// Scripture the text draws on.
    pub scripture: Vec<ScriptureRef>,
    /// Rights state.
    pub rights: Rights,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_kebab_slug() {
        let id = TextId::new("while-shepherds-watched").unwrap();
        assert_eq!(id.as_str(), "while-shepherds-watched");
    }

    #[test]
    fn accepts_slug_with_interior_digits() {
        assert!(TextId::new("psalm-23").is_ok());
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(TextId::new(""), Err(TextIdError::Empty));
    }

    #[test]
    fn rejects_leading_digit() {
        assert_eq!(TextId::new("1st-noel"), Err(TextIdError::LeadingChar('1')));
    }

    #[test]
    fn rejects_leading_hyphen() {
        assert_eq!(TextId::new("-nope"), Err(TextIdError::LeadingChar('-')));
    }

    #[test]
    fn rejects_uppercase() {
        assert_eq!(
            TextId::new("Amazing-Grace"),
            Err(TextIdError::LeadingChar('A'))
        );
    }

    #[test]
    fn rejects_interior_uppercase() {
        assert_eq!(
            TextId::new("amazing-Grace"),
            Err(TextIdError::InvalidChar('G'))
        );
    }

    #[test]
    fn rejects_trailing_hyphen() {
        assert_eq!(TextId::new("nope-"), Err(TextIdError::TrailingHyphen));
    }

    #[test]
    fn rejects_double_hyphen() {
        assert_eq!(TextId::new("a--b"), Err(TextIdError::DoubleHyphen));
    }

    #[test]
    fn rejects_spaces_and_underscores() {
        assert_eq!(TextId::new("a b"), Err(TextIdError::InvalidChar(' ')));
        assert_eq!(TextId::new("a_b"), Err(TextIdError::InvalidChar('_')));
    }

    #[test]
    fn accepts_very_long_slug() {
        // The grammar has no length cap by design; a pathologically long but
        // otherwise valid slug is accepted.
        let long = "a".repeat(1000);
        assert!(TextId::new(&long).is_ok());
    }

    #[test]
    fn rejects_multibyte_leading_char() {
        // A multi-byte codepoint as the first char fails the leading-char rule,
        // reported as the whole `char` (not a byte).
        assert_eq!(TextId::new("élan"), Err(TextIdError::LeadingChar('é')));
    }

    #[test]
    fn rejects_multibyte_interior_char() {
        // ...and an interior multi-byte codepoint is an InvalidChar, not a panic.
        assert_eq!(TextId::new("café"), Err(TextIdError::InvalidChar('é')));
    }

    #[test]
    fn parses_via_fromstr_and_displays_roundtrip() {
        let id: TextId = "amazing-grace".parse().unwrap();
        assert_eq!(id.to_string(), "amazing-grace");
    }

    // --- Phase 2a: text structure ---

    #[test]
    fn line_text_folds_syllables_into_display_text() {
        let line = Line {
            syllables: vec![
                Syllable::word("A"),
                Syllable::cont("maz"),
                Syllable::cont("ing"),
                Syllable::word("grace"),
            ],
        };
        assert_eq!(line.text(), "Amazing grace");
        assert_eq!(line.syllable_count(), 4);
    }

    #[test]
    fn amazing_grace_is_a_four_line_cm_stanza() {
        let ag = fixtures::amazing_grace();
        assert_eq!(ag.stanzas.len(), 1);
        assert_eq!(ag.stanzas[0].lines.len(), 4);
        assert_eq!(ag.meter, "CM".parse().unwrap());
    }

    #[test]
    fn amazing_grace_line_syllable_counts_are_8_6_8_6() {
        let ag = fixtures::amazing_grace();
        let counts: Vec<usize> = ag.stanzas[0]
            .lines
            .iter()
            .map(Line::syllable_count)
            .collect();
        assert_eq!(counts, vec![8, 6, 8, 6]);
    }

    #[test]
    fn amazing_grace_first_line_reads_as_incipit() {
        let ag = fixtures::amazing_grace();
        assert_eq!(ag.stanzas[0].lines[0].text(), ag.incipit);
    }

    // --- Phase 2b: attribution, rights, metadata ---

    #[test]
    fn year_range_displays_open_and_closed_spans() {
        assert_eq!(
            YearRange {
                start: 1725,
                end: Some(1807)
            }
            .to_string(),
            "1725\u{2013}1807"
        );
        assert_eq!(
            YearRange {
                start: 1954,
                end: None
            }
            .to_string(),
            "1954\u{2013}"
        );
    }

    #[test]
    fn credit_displays_name_with_years() {
        let ag = fixtures::amazing_grace();
        let newton = ag.attribution.authors().next().unwrap();
        assert_eq!(newton.to_string(), "John Newton (1725\u{2013}1807)");
    }

    #[test]
    fn attribution_filters_by_role() {
        let attribution = TextAttribution {
            credits: vec![
                Credit {
                    name: "Ambrose of Milan".to_owned(),
                    years: None,
                    role: CreditRole::Author,
                },
                Credit {
                    name: "John Mason Neale".to_owned(),
                    years: Some(YearRange {
                        start: 1818,
                        end: Some(1866),
                    }),
                    role: CreditRole::Translator,
                },
            ],
        };
        assert_eq!(attribution.authors().count(), 1);
        assert_eq!(
            attribution.translators().next().unwrap().name,
            "John Mason Neale"
        );
        assert_eq!(attribution.versifiers().count(), 0);
    }

    #[test]
    fn rights_display_forms() {
        assert_eq!(
            Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928)
            }
            .to_string(),
            "Public Domain (published before 1928)"
        );
        assert_eq!(
            Rights::Copyrighted {
                holder: "Hope Publishing".to_owned()
            }
            .to_string(),
            "\u{00a9} Hope Publishing"
        );
    }
}
