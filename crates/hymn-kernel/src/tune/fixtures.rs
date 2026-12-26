//! `#[cfg(test)]` public-domain tune & arrangement fixtures — Rust
//! constructors, not files (files arrive with EPIC-04's codec). Mirrors
//! `text::fixtures`.
//!
//! The tunes are real, public-domain Common Metre (8.6.8.6) hymn tunes; the
//! note content is a representative singable setting sufficient to exercise the
//! kernel's invariants (lyric capacity, transposition spelling, part
//! extraction, voice agreement) — not a transcription of a specific edition.

use super::duration::{Dur, Key, Mode, TimeSig};
use super::melody::{Event, Melody, Phrase, SlurFlag};
use super::pitch::{Pitch, PitchClass, Step};
use super::*;

/// A note as `(letter, alteration, octave)`, all naturals unless a `±1` alter.
type N = (Step, i8, i8);

use Step::{A, B, C, D, E, F, G};

// --- Note tables (8.6.8.6 per voice; a representative G-major setting) -------

const AZMON_SOPRANO: [&[N]; 4] = [
    &[
        (D, 0, 5),
        (B, 0, 4),
        (A, 0, 4),
        (G, 0, 4),
        (B, 0, 4),
        (D, 0, 5),
        (C, 0, 5),
        (B, 0, 4),
    ],
    &[
        (A, 0, 4),
        (B, 0, 4),
        (C, 0, 5),
        (A, 0, 4),
        (A, 0, 4),
        (G, 0, 4),
    ],
    &[
        (B, 0, 4),
        (D, 0, 5),
        (D, 0, 5),
        (C, 0, 5),
        (B, 0, 4),
        (A, 0, 4),
        (B, 0, 4),
        (G, 0, 4),
    ],
    &[
        (A, 0, 4),
        (B, 0, 4),
        (A, 0, 4),
        (D, 0, 5),
        (D, 0, 4),
        (G, 0, 4),
    ],
];

const AZMON_ALTO: [&[N]; 4] = [
    &[
        (D, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
        (E, 0, 4),
        (D, 0, 4),
    ],
    &[
        (D, 0, 4),
        (D, 0, 4),
        (E, 0, 4),
        (F, 1, 4),
        (F, 1, 4),
        (D, 0, 4),
    ],
    &[
        (D, 0, 4),
        (D, 0, 4),
        (G, 0, 4),
        (G, 0, 4),
        (G, 0, 4),
        (F, 1, 4),
        (G, 0, 4),
        (D, 0, 4),
    ],
    &[
        (D, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
        (F, 1, 4),
        (G, 0, 4),
    ],
];

const AZMON_TENOR: [&[N]; 4] = [
    &[
        (B, 0, 3),
        (G, 0, 3),
        (A, 0, 3),
        (B, 0, 3),
        (D, 0, 4),
        (B, 0, 3),
        (A, 0, 3),
        (G, 0, 3),
    ],
    &[
        (D, 0, 4),
        (D, 0, 4),
        (C, 0, 4),
        (C, 0, 4),
        (D, 0, 4),
        (B, 0, 3),
    ],
    &[
        (G, 0, 3),
        (B, 0, 3),
        (B, 0, 3),
        (A, 0, 3),
        (G, 0, 3),
        (D, 0, 4),
        (D, 0, 4),
        (B, 0, 3),
    ],
    &[
        (A, 0, 3),
        (G, 0, 3),
        (A, 0, 3),
        (D, 0, 4),
        (D, 0, 4),
        (B, 0, 3),
    ],
];

const AZMON_BASS: [&[N]; 4] = [
    &[
        (G, 0, 3),
        (D, 0, 3),
        (D, 0, 3),
        (G, 0, 2),
        (G, 0, 3),
        (D, 0, 3),
        (A, 0, 2),
        (D, 0, 3),
    ],
    &[
        (D, 0, 3),
        (G, 0, 2),
        (A, 0, 2),
        (D, 0, 3),
        (D, 0, 3),
        (G, 0, 2),
    ],
    &[
        (G, 0, 3),
        (G, 0, 3),
        (D, 0, 3),
        (A, 0, 2),
        (B, 0, 2),
        (D, 0, 3),
        (G, 0, 2),
        (D, 0, 3),
    ],
    &[
        (D, 0, 3),
        (D, 0, 3),
        (D, 0, 3),
        (A, 0, 2),
        (D, 0, 3),
        (G, 0, 2),
    ],
];

const WINCHESTER_OLD_SOPRANO: [&[N]; 4] = [
    &[
        (D, 0, 4),
        (D, 0, 4),
        (G, 0, 4),
        (G, 0, 4),
        (A, 0, 4),
        (B, 0, 4),
        (A, 0, 4),
        (G, 0, 4),
    ],
    &[
        (B, 0, 4),
        (A, 0, 4),
        (G, 0, 4),
        (E, 0, 4),
        (D, 0, 4),
        (D, 0, 4),
    ],
    &[
        (D, 0, 4),
        (G, 0, 4),
        (G, 0, 4),
        (A, 0, 4),
        (B, 0, 4),
        (C, 0, 5),
        (B, 0, 4),
        (A, 0, 4),
    ],
    &[
        (G, 0, 4),
        (A, 0, 4),
        (B, 0, 4),
        (A, 0, 4),
        (G, 0, 4),
        (G, 0, 4),
    ],
];

/// Note-spec builders for these fixtures.
struct Notes;

impl Notes {
    /// Build a phrase from note specs: every note a quarter except the last, a
    /// half — a plausible hymn phrase ending applied uniformly so homophonic SATB
    /// voices share one rhythm (and hence agree on total duration).
    fn phrase(notes: &[N]) -> Phrase {
        let last = notes.len().saturating_sub(1);
        Phrase::new(
            notes
                .iter()
                .enumerate()
                .map(|(i, &(step, alter, octave))| Event::Note {
                    pitch: Pitch {
                        step,
                        alter,
                        octave,
                    },
                    dur: if i == last {
                        Dur::new(1, 2).unwrap()
                    } else {
                        Dur::quarter()
                    },
                    tie: false,
                    slur: SlurFlag::None,
                    fermata: false,
                })
                .collect(),
        )
    }

    fn melody(phrases: &[&[N]]) -> Melody {
        Melody::new(phrases.iter().map(|p| Self::phrase(p)).collect())
    }

    fn g_major() -> Key {
        Key {
            tonic: PitchClass {
                step: Step::G,
                alter: 0,
            },
            mode: Mode::Major,
        }
    }
}

impl Tune {
    /// AZMON — Carl G. Gläser (1784–1829), arr. Lowell Mason (1792–1872). Public
    /// domain, Common Metre (8.6.8.6). Carries "O for a Thousand Tongues to Sing".
    /// The soprano (canonical) line, in G major.
    pub fn azmon() -> Tune {
        Tune {
            id: TuneId::new("azmon").unwrap(),
            name: TuneName::new("AZMON"),
            melody: Notes::melody(&AZMON_SOPRANO),
            composer: vec![Credit {
                name: "Carl G. Gl\u{e4}ser".to_owned(),
                years: Some(YearRange {
                    start: 1784,
                    end: Some(1829),
                }),
                role: CreditRole::Composer,
            }],
            origin: vec![SourceRef {
                collection: "Modern Psalmist".to_owned(),
                year: Some(1839),
                page: None,
            }],
            rights: Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928),
            },
        }
    }

    /// WINCHESTER OLD — from Este's *The Whole Booke of Psalmes* (1592), anonymous.
    /// Public domain, Common Metre (8.6.8.6). The many-tunes side of the EPIC-03
    /// story: another CM tune that can carry the same CM texts as AZMON (e.g.
    /// "While Shepherds Watched Their Flocks").
    pub fn winchester_old() -> Tune {
        Tune {
            id: TuneId::new("winchester-old").unwrap(),
            name: TuneName::new("WINCHESTER OLD"),
            melody: Notes::melody(&WINCHESTER_OLD_SOPRANO),
            composer: vec![],
            origin: vec![SourceRef {
                collection: "The Whole Booke of Psalmes (Este)".to_owned(),
                year: Some(1592),
                page: None,
            }],
            rights: Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928),
            },
        }
    }
}

impl Arrangement {
    /// A four-part (SATB) setting of AZMON in G major — the harmonization a choir
    /// opens. Every voice is note-against-note with the tune, so the four lines
    /// agree on phrase count and total duration ([`Arrangement::check`] passes).
    pub fn azmon_satb() -> Arrangement {
        let voices = Voicing::new()
            .with(Voice::Soprano, Notes::melody(&AZMON_SOPRANO))
            .with(Voice::Alto, Notes::melody(&AZMON_ALTO))
            .with(Voice::Tenor, Notes::melody(&AZMON_TENOR))
            .with(Voice::Bass, Notes::melody(&AZMON_BASS));
        Arrangement {
            id: ArrangementId::new("azmon-satb").unwrap(),
            tune: TuneId::new("azmon").unwrap(),
            key: Notes::g_major(),
            time: TimeSig { beats: 4, unit: 4 },
            pickup: None,
            voices,
            double_bars: vec![],
            arranger: vec![Credit {
                name: "Lowell Mason".to_owned(),
                years: Some(YearRange {
                    start: 1792,
                    end: Some(1872),
                }),
                role: CreditRole::Arranger,
            }],
            rights: Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928),
            },
        }
    }

    /// A unison (single-voice) setting of WINCHESTER OLD — the minimum arrangement
    /// needed to pair the tune and to exercise the many-tunes matrix in EPIC-03.
    pub fn winchester_old_unison() -> Arrangement {
        Arrangement {
            id: ArrangementId::new("winchester-old-unison").unwrap(),
            tune: TuneId::new("winchester-old").unwrap(),
            key: Notes::g_major(),
            time: TimeSig { beats: 4, unit: 4 },
            pickup: None,
            voices: Voicing::new().with(Voice::Soprano, Notes::melody(&WINCHESTER_OLD_SOPRANO)),
            double_bars: vec![],
            arranger: vec![],
            rights: Rights::PublicDomain {
                basis: PdBasis::PublishedBefore(1928),
            },
        }
    }
}
