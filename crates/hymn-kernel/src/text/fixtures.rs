//! `#[cfg(test)]` public-domain fixtures — Rust constructors, not files. Files
//! arrive with EPIC-04's codec; until then the corpus is code, which keeps this
//! EPIC file-free (see EPIC-01 › Reuse). Shared so scanning tests (Phase 3) and
//! later EPICs exercise the same canonical texts.

use super::*;

/// Word-spec builders for these fixtures.
struct Words;

impl Words {
    /// Split a hyphen-delimited word spec (`"A-maz-ing"`) into syllables: the first
    /// begins the word, each remaining part continues it.
    fn syllabify(word: &str) -> Vec<Syllable> {
        let mut parts = word.split('-');
        let mut out = Vec::new();
        if let Some(first) = parts.next() {
            out.push(Syllable::word(first));
        }
        for part in parts {
            out.push(Syllable::cont(part));
        }
        out
    }

    /// Build a line from word specs, where `-` marks an intra-word syllable break.
    fn line(words: &[&str]) -> Line {
        Line {
            syllables: words.iter().flat_map(|w| Self::syllabify(w)).collect(),
        }
    }
}

impl HymnText {
    /// "Amazing Grace" v1 — public domain, Common Metre (8.6.8.6). Scans clean.
    pub fn amazing_grace() -> HymnText {
        HymnText {
            id: TextId::new("amazing-grace").unwrap(),
            incipit: "Amazing grace how sweet the sound".to_owned(),
            title: Some("Amazing Grace".to_owned()),
            language: Language::new("en"),
            meter: "CM".parse().unwrap(),
            stanzas: vec![Stanza {
                lines: vec![
                    Words::line(&["A-maz-ing", "grace", "how", "sweet", "the", "sound"]),
                    Words::line(&["That", "saved", "a", "wretch", "like", "me"]),
                    Words::line(&["I", "once", "was", "lost", "but", "now", "am", "found"]),
                    Words::line(&["Was", "blind", "but", "now", "I", "see"]),
                ],
            }],
            refrain: None,
            attribution: TextAttribution {
                credits: vec![Credit {
                    name: "John Newton".to_owned(),
                    years: Some(YearRange {
                        start: 1725,
                        end: Some(1807),
                    }),
                    role: CreditRole::Author,
                }],
            },
            origin: vec![SourceRef {
                collection: "Olney Hymns".to_owned(),
                year: Some(1779),
                page: None,
            }],
            topics: vec![Topic("Grace".to_owned())],
            scripture: vec![ScriptureRef {
                book: "1 Chronicles".to_owned(),
                verses: "17:16-17".to_owned(),
            }],
            rights: Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928),
            },
        }
    }

    /// "While Shepherds Watched Their Flocks" v1 — Nahum Tate, public domain,
    /// Common Metre (8.6.8.6). Scans clean. Feeds EPIC-03's one-text-many-tunes
    /// story (WINCHESTER OLD, CRANBROOK, and others all carry this CM text).
    pub fn while_shepherds_watched() -> HymnText {
        HymnText {
            id: TextId::new("while-shepherds-watched").unwrap(),
            incipit: "While shepherds watched their flocks by night".to_owned(),
            title: None,
            language: Language::new("en"),
            meter: "CM".parse().unwrap(),
            stanzas: vec![Stanza {
                lines: vec![
                    Words::line(&[
                        "While",
                        "shep-herds",
                        "watched",
                        "their",
                        "flocks",
                        "by",
                        "night",
                    ]),
                    Words::line(&["All", "seat-ed", "on", "the", "ground"]),
                    Words::line(&["The", "an-gel", "of", "the", "Lord", "came", "down"]),
                    Words::line(&["And", "glo-ry", "shone", "a-round"]),
                ],
            }],
            refrain: None,
            attribution: TextAttribution {
                credits: vec![Credit {
                    name: "Nahum Tate".to_owned(),
                    years: Some(YearRange {
                        start: 1652,
                        end: Some(1715),
                    }),
                    role: CreditRole::Author,
                }],
            },
            origin: vec![SourceRef {
                collection: "A Supplement to the New Version".to_owned(),
                year: Some(1700),
                page: None,
            }],
            topics: vec![Topic("Christmas".to_owned()), Topic("Nativity".to_owned())],
            scripture: vec![ScriptureRef {
                book: "Luke".to_owned(),
                verses: "2:8-14".to_owned(),
            }],
            rights: Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928),
            },
        }
    }
}
