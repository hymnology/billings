//! # `hymnal` — composition & indices (EPIC-09)
//!
//! The project's stated end is *hymnals* — curated, numbered, **indexed** books,
//! including custom ones a user assembles. [`Hymnal::compose`] is a total function from
//! a [`HymnalPlan`] and a set of realized [`Hymn`]s to a [`Hymnal`] value whose
//! indices are computed once, at compose time, and are part of the value: a
//! hymnal without its indices is not a hymnal.

use core::fmt;

use crate::hymn::{Hymn, HymnId};

pub mod indices;

pub use indices::{IndexRow, Indices, MelodicRow, MelodicTune, MetricalRow};

/// A hymn's book-local number (what a hymnal prints beside the entry).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct HymnNumber(pub u16);

impl fmt::Display for HymnNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

// ---------------------------------------------------------------------------
// The plan (input)
// ---------------------------------------------------------------------------

/// One section of a plan: a name and the hymns it holds, in order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SectionPlan {
    /// The section's display name (e.g. "Advent").
    pub name: String,
    /// The hymns in this section, by id, in printing order.
    pub hymns: Vec<HymnId>,
}

/// How numbers are assigned to entries.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NumberingPlan {
    /// One running sequence across the whole book from `start`.
    Sequential {
        /// The first number.
        start: u16,
    },
    /// Each section starts a fresh block at `starts[i]` (e.g. 1, 100, 200).
    SectionBlocks {
        /// The starting number for each section, in section order.
        starts: Vec<u16>,
    },
    /// Numbers are taken from each hymn's provenance (its source hymnal's
    /// number, stored as the first source's numeric page/locator) — for a
    /// facsimile-style re-issue.
    PreserveSource,
}

/// Whether indices cross-reference every occurrence of a shared tune.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum XrefPolicy {
    /// A shared tune's index row lists only its first occurrence.
    #[default]
    Omit,
    /// A shared tune's index row lists every hymn that uses it.
    CrossReference,
}

/// A hymnal plan: title, ordered sections, numbering, and cross-reference
/// policy. The input to [`Hymnal::compose`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HymnalPlan {
    /// The book title.
    pub title: String,
    /// The sections, in order.
    pub sections: Vec<SectionPlan>,
    /// How to number entries.
    pub numbering: NumberingPlan,
    /// Cross-reference policy for shared tunes.
    pub cross_reference: XrefPolicy,
    /// Print the melodic-incipit index page in the book. The index data is
    /// always built.
    pub print_melodic_index: bool,
}

// ---------------------------------------------------------------------------
// The composed book (output)
// ---------------------------------------------------------------------------

/// One composed entry: a realized hymn plus its book-local number and an
/// optional display-title override.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// The entry's number.
    pub number: HymnNumber,
    /// The realized hymn.
    pub hymn: Hymn,
    /// A display title to print instead of the text's own, if set.
    pub title_override: Option<String>,
}

impl Entry {
    /// The title to print: the override if present, else the text's title, else
    /// its incipit.
    pub fn display_title(&self) -> &str {
        self.title_override
            .as_deref()
            .or(self.hymn.text().title.as_deref())
            .unwrap_or(&self.hymn.text().incipit)
    }
}

/// A composed section: a name and its numbered entries.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Section {
    /// The section name.
    pub name: String,
    /// The entries, in order.
    pub entries: Vec<Entry>,
}

/// A composed hymnal: title, sections, and the computed indices.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hymnal {
    /// The book title.
    pub title: String,
    /// The sections, in order.
    pub sections: Vec<Section>,
    /// The six classic indices.
    pub indices: Indices,
    /// Print the melodic-incipit index page (copied from the plan).
    pub print_melodic_index: bool,
}

impl Hymnal {
    /// Every entry, across all sections, in printing order.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.sections.iter().flat_map(|s| &s.entries)
    }
}

/// Why a [`Hymnal::compose`] attempt failed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ComposeError {
    /// A plan referenced a hymn id not present in the supplied hymns.
    UnknownHymn(HymnId),
    /// Two entries were assigned the same number.
    DuplicateNumber(HymnNumber),
    /// A section had no hymns.
    SectionEmpty(String),
    /// `PreserveSource` numbering, but a hymn had no numeric source number.
    SourceNumberMissing(HymnId),
}

impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComposeError::UnknownHymn(id) => write!(f, "plan references unknown hymn {id}"),
            ComposeError::DuplicateNumber(n) => write!(f, "number {n} assigned twice"),
            ComposeError::SectionEmpty(name) => write!(f, "section {name:?} has no hymns"),
            ComposeError::SourceNumberMissing(id) => {
                write!(f, "hymn {id} has no source number for PreserveSource")
            }
        }
    }
}

impl core::error::Error for ComposeError {}

impl Hymnal {
    /// The provenance number of a hymn: its first source's page/locator, if numeric.
    fn source_number(hymn: &Hymn) -> Option<u16> {
        hymn.text()
            .origin
            .first()
            .and_then(|s| s.page.as_ref())
            .and_then(|p| p.parse().ok())
    }

    /// Compose a numbered, indexed [`Hymnal`] from a plan and realized hymns. Total
    /// and pure: every failure is a [`ComposeError`] value.
    pub fn compose(plan: &HymnalPlan, hymns: Vec<Hymn>) -> Result<Hymnal, ComposeError> {
        // Index the supplied hymns by id (each may be used once).
        let mut by_id: Vec<(HymnId, Hymn)> =
            hymns.into_iter().map(|h| (h.id().clone(), h)).collect();
        let mut take = |id: &HymnId| -> Option<Hymn> {
            by_id
                .iter()
                .position(|(hid, _)| hid == id)
                .map(|i| by_id.remove(i).1)
        };

        let mut sections: Vec<Section> = Vec::with_capacity(plan.sections.len());
        let mut running = match &plan.numbering {
            NumberingPlan::Sequential { start } => *start,
            _ => 0,
        };
        let mut used: Vec<HymnNumber> = Vec::new();

        for (s_idx, section_plan) in plan.sections.iter().enumerate() {
            if section_plan.hymns.is_empty() {
                return Err(ComposeError::SectionEmpty(section_plan.name.clone()));
            }
            // Reset the running counter for a fresh block.
            if let NumberingPlan::SectionBlocks { starts } = &plan.numbering {
                running = starts.get(s_idx).copied().unwrap_or(running);
            }

            let mut entries = Vec::with_capacity(section_plan.hymns.len());
            for id in &section_plan.hymns {
                let hymn = take(id).ok_or_else(|| ComposeError::UnknownHymn(id.clone()))?;
                let number = match &plan.numbering {
                    NumberingPlan::Sequential { .. } | NumberingPlan::SectionBlocks { .. } => {
                        let n = HymnNumber(running);
                        running = running.saturating_add(1);
                        n
                    }
                    NumberingPlan::PreserveSource => HymnNumber(
                        Self::source_number(&hymn)
                            .ok_or_else(|| ComposeError::SourceNumberMissing(id.clone()))?,
                    ),
                };
                if used.contains(&number) {
                    return Err(ComposeError::DuplicateNumber(number));
                }
                used.push(number);
                entries.push(Entry {
                    number,
                    hymn,
                    title_override: None,
                });
            }
            sections.push(Section {
                name: section_plan.name.clone(),
                entries,
            });
        }

        let indices = Indices::build(&sections, plan.cross_reference);
        Ok(Hymnal {
            title: plan.title.clone(),
            sections,
            indices,
            print_melodic_index: plan.print_melodic_index,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::PairingPolicy;
    use crate::text::HymnText;
    use crate::tune::Arrangement;
    use crate::tune::Tune;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn ag_hymn(id: &str) -> Hymn {
            Hymn::pair(
                HymnId::new(id).unwrap(),
                HymnText::amazing_grace(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn ws_hymn(id: &str) -> Hymn {
            Hymn::pair(
                HymnId::new(id).unwrap(),
                HymnText::while_shepherds_watched(),
                Tune::winchester_old(),
                Arrangement::winchester_old_unison(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn two_section_plan(numbering: NumberingPlan) -> HymnalPlan {
            HymnalPlan {
                title: "Test Booklet".to_owned(),
                sections: vec![
                    SectionPlan {
                        name: "Grace".to_owned(),
                        hymns: vec![HymnId::new("ag").unwrap()],
                    },
                    SectionPlan {
                        name: "Christmas".to_owned(),
                        hymns: vec![HymnId::new("ws").unwrap()],
                    },
                ],
                numbering,
                cross_reference: XrefPolicy::Omit,
                print_melodic_index: false,
            }
        }
    }

    #[test]
    fn hymnal_compose_copies_print_melodic_index() {
        let hymns = || vec![Fixture::ag_hymn("ag"), Fixture::ws_hymn("ws")];
        let mut plan = Fixture::two_section_plan(NumberingPlan::Sequential { start: 1 });
        plan.print_melodic_index = true;
        assert!(Hymnal::compose(&plan, hymns()).unwrap().print_melodic_index);
        plan.print_melodic_index = false;
        assert!(!Hymnal::compose(&plan, hymns()).unwrap().print_melodic_index);
    }

    #[test]
    fn sequential_numbering_runs_across_sections() {
        let plan = Fixture::two_section_plan(NumberingPlan::Sequential { start: 1 });
        let book =
            Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag"), Fixture::ws_hymn("ws")]).unwrap();
        let nums: Vec<u16> = book.entries().map(|e| e.number.0).collect();
        assert_eq!(nums, vec![1, 2]);
    }

    #[test]
    fn section_blocks_restart_each_section() {
        let plan = Fixture::two_section_plan(NumberingPlan::SectionBlocks {
            starts: vec![1, 100],
        });
        let book =
            Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag"), Fixture::ws_hymn("ws")]).unwrap();
        let nums: Vec<u16> = book.entries().map(|e| e.number.0).collect();
        assert_eq!(nums, vec![1, 100]);
    }

    #[test]
    fn preserve_source_reads_provenance_numbers() {
        // Give each text a numeric source page to preserve.
        let mut ag_text = HymnText::amazing_grace();
        ag_text.origin[0].page = Some("42".to_owned());
        let ag = Hymn::pair(
            HymnId::new("ag").unwrap(),
            ag_text,
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
        )
        .unwrap();
        let plan = HymnalPlan {
            title: "Facsimile".to_owned(),
            sections: vec![SectionPlan {
                name: "All".to_owned(),
                hymns: vec![HymnId::new("ag").unwrap()],
            }],
            numbering: NumberingPlan::PreserveSource,
            cross_reference: XrefPolicy::Omit,
            print_melodic_index: false,
        };
        let book = Hymnal::compose(&plan, vec![ag]).unwrap();
        assert_eq!(book.sections[0].entries[0].number, HymnNumber(42));
    }

    #[test]
    fn compose_is_deterministic() {
        let plan = Fixture::two_section_plan(NumberingPlan::Sequential { start: 1 });
        let a =
            Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag"), Fixture::ws_hymn("ws")]).unwrap();
        // Same plan, hymns supplied in a different order -> same book.
        let b =
            Hymnal::compose(&plan, vec![Fixture::ws_hymn("ws"), Fixture::ag_hymn("ag")]).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn unknown_hymn_is_an_error() {
        let plan = Fixture::two_section_plan(NumberingPlan::Sequential { start: 1 });
        let err = Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag")]).unwrap_err(); // missing "ws"
        assert_eq!(err, ComposeError::UnknownHymn(HymnId::new("ws").unwrap()));
    }

    #[test]
    fn empty_section_is_an_error() {
        let mut plan = Fixture::two_section_plan(NumberingPlan::Sequential { start: 1 });
        plan.sections[1].hymns.clear();
        let err = Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag"), Fixture::ws_hymn("ws")])
            .unwrap_err();
        assert_eq!(err, ComposeError::SectionEmpty("Christmas".to_owned()));
    }

    #[test]
    fn duplicate_number_is_an_error() {
        // Two section blocks that collide on number 1.
        let plan = Fixture::two_section_plan(NumberingPlan::SectionBlocks { starts: vec![1, 1] });
        let err = Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag"), Fixture::ws_hymn("ws")])
            .unwrap_err();
        assert_eq!(err, ComposeError::DuplicateNumber(HymnNumber(1)));
    }

    #[test]
    fn missing_source_number_is_an_error() {
        // amazing_grace fixture has page: None -> PreserveSource fails.
        let plan = HymnalPlan {
            title: "x".to_owned(),
            sections: vec![SectionPlan {
                name: "All".to_owned(),
                hymns: vec![HymnId::new("ag").unwrap()],
            }],
            numbering: NumberingPlan::PreserveSource,
            cross_reference: XrefPolicy::Omit,
            print_melodic_index: false,
        };
        let err = Hymnal::compose(&plan, vec![Fixture::ag_hymn("ag")]).unwrap_err();
        assert_eq!(
            err,
            ComposeError::SourceNumberMissing(HymnId::new("ag").unwrap())
        );
    }
}
