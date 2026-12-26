//! The Segment stage: find out which scan pages belong to which hymn.
//!
//! A hymnal prints a hymn's number and title at the top of the page where the
//! hymn starts. OCR of that strip is enough to find every start; a hymn then
//! runs up to the page before the next one. What OCR gets wrong is corrected by
//! hand in `hymnals/<slug>/segments.yaml`, which always wins.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::IngestError;

/// The number and title printed at the top of a hymn's first page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PageHead {
    /// The hymn's number in the book. `None` when the line looks like a title
    /// but OCR could not read the number.
    pub number: Option<u32>,
    /// The title, as OCR read it.
    pub title: String,
}

/// What Segment needs to know about one page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PageLook {
    /// The page of the scan, counted from 1.
    pub page: u32,
    /// Its head, if its first line looks like one.
    pub head: Option<PageHead>,
    /// How many of its lines, in thousandths, read like plain sentences. OCR
    /// makes noise out of music, so a page of verses scores high and the first
    /// page of a hymn scores low.
    pub prose: u32,
}

impl PageHead {
    /// How many words of three letters or more a line has.
    pub(crate) fn real_words(line: &str) -> usize {
        line.split(|c: char| !c.is_alphabetic())
            .filter(|w| w.chars().count() >= 3)
            .count()
    }

    /// Read a head from a page's first line: a number, then a title.
    fn parse(line: &str) -> Option<PageHead> {
        let (mark, title) = line.split_once(char::is_whitespace)?;
        let title = title.trim();
        let number = mark
            .trim_end_matches(['.', ',', ':'])
            .parse()
            .ok()
            .filter(|n| *n > 0);
        // Without a number, ask for more: a short mark, then two real words.
        let words = Self::real_words(title);
        let enough = match number {
            Some(_) => words >= 1,
            None => words >= 2 && mark.chars().count() <= 3,
        };
        enough.then(|| PageHead {
            number,
            title: title.to_owned(),
        })
    }
}

impl PageLook {
    /// Look at the OCR text of one page.
    pub fn read(page: u32, ocr: &str) -> PageLook {
        let lines = || ocr.lines().map(str::trim).filter(|l| !l.is_empty());
        let prose = lines().filter(|l| Self::is_sentence(l)).count() * 1000;
        PageLook {
            page,
            head: lines().next().and_then(PageHead::parse),
            prose: u32::try_from(prose / lines().count().max(1)).unwrap_or(1000),
        }
    }

    /// Whether most of the page is verses, not music.
    pub fn is_verses(&self) -> bool {
        self.prose > 500
    }

    /// At least three words, and hardly anything that is not a word.
    fn is_sentence(line: &str) -> bool {
        let is_word = |w: &str| {
            let core = w.trim_matches(|c: char| !c.is_alphanumeric());
            matches!(core, "A" | "a" | "I" | "O")
                || (core.chars().count() >= 2
                    && core
                        .chars()
                        .skip(1)
                        .all(|c| c.is_lowercase() || c == '\'' || c == '’'))
        };
        let words = line.split_whitespace().count();
        let real = line.split_whitespace().filter(|w| is_word(w)).count();
        words >= 3 && real * 5 >= words * 4
    }
}

/// One hymn's place in the scan. Pages are counted from 1, as in the PDF.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Segment {
    /// The hymn's number in the book.
    pub number: u32,
    /// Its title, as OCR read it or as the override gives it.
    pub title: String,
    /// The page it starts on.
    pub first: u32,
    /// The last page it is on.
    pub last: u32,
}

/// A correction made by hand, one entry of `segments.yaml`.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentOverride {
    /// The hymn's number in the book.
    pub number: u32,
    /// Its title.
    pub title: String,
    /// The page it starts on.
    pub first: u32,
    /// The last page it is on. When absent, it runs up to the next hymn.
    pub last: Option<u32>,
}

impl SegmentOverride {
    /// Parse the list in a `segments.yaml` file.
    pub fn list_from_yaml(s: &str) -> Result<Vec<SegmentOverride>, IngestError> {
        let list: Vec<SegmentOverride> =
            serde_yaml_ng::from_str(s).map_err(|e| IngestError::ManifestSyntax {
                message: format!("segments.yaml: {e}"),
            })?;
        let bad = list
            .iter()
            .find(|o| o.number == 0 || o.first == 0 || o.last.is_some_and(|last| last < o.first));
        match bad {
            Some(o) => Err(IngestError::ManifestField {
                field: "segments.yaml",
                reason: format!("hymn {}: page or number out of range", o.number),
            }),
            None => Ok(list),
        }
    }

    /// Read `segments.yaml` next to the manifest. No file means no corrections.
    pub fn load(manifest_dir: &Path) -> Result<Vec<SegmentOverride>, IngestError> {
        let path = manifest_dir.join("segments.yaml");
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::list_from_yaml(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(source) => Err(IngestError::Io { path, source }),
        }
    }
}

/// Every hymn found in a run of pages.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SegmentPlan {
    /// The hymns, in page order.
    pub segments: Vec<Segment>,
    /// Hymns whose number OCR could not read. They were placed by what is
    /// around them, so each needs a look.
    pub guessed: Vec<u32>,
    /// Numbers that were skipped between two hymns. Their pages now belong to
    /// the hymn before, so each needs an override.
    pub missing: Vec<u32>,
}

/// A page where a hymn starts.
#[derive(Clone)]
struct Start {
    page: u32,
    number: u32,
    title: String,
    /// The last page, when an override gives it.
    last: Option<u32>,
    /// How much this page looks like a first page.
    weight: u64,
}

impl SegmentPlan {
    /// How far a number may jump ahead of the hymn before. A bigger jump is OCR
    /// noise, not a hymn.
    const LONGEST_GAP: u32 = 4;
    /// More than any page that OCR found can weigh.
    const OVERRIDE_WEIGHT: u64 = 1_000_000;

    /// The hymns in the form of a `segments.yaml` file.
    pub fn to_yaml(&self) -> Result<String, IngestError> {
        serde_yaml_ng::to_string(&self.segments).map_err(|e| IngestError::ManifestSyntax {
            message: format!("segments.yaml: {e}"),
        })
    }

    /// Lay out the hymns. `pages` are in page order. The last hymn ends on the
    /// last page.
    pub fn build(pages: &[PageLook], overrides: &[SegmentOverride]) -> SegmentPlan {
        let (Some(from), Some(to)) = (pages.first(), pages.last()) else {
            return SegmentPlan::default();
        };
        let fixed: Vec<Start> = overrides
            .iter()
            .filter(|o| (from.page..=to.page).contains(&o.first))
            .map(|o| Start {
                page: o.first,
                number: o.number,
                title: o.title.clone(),
                last: o.last,
                weight: Self::OVERRIDE_WEIGHT,
            })
            .collect();
        let is_fixed = |page, number| fixed.iter().any(|f| f.page == page || f.number == number);
        let read = pages.iter().filter_map(|look| {
            let head = look.head.as_ref()?;
            let number = head.number.filter(|n| !is_fixed(look.page, *n))?;
            Some(Start {
                page: look.page,
                number,
                title: head.title.clone(),
                last: None,
                // At least one half even for a page of sentences.
                weight: 2000 - u64::from(look.prose),
            })
        });
        let mut starts: Vec<Start> = fixed.iter().cloned().chain(read).collect();
        starts.sort_by_key(|s| s.page);
        let mut chain = Self::best_chain(&starts);
        // The user's word stands, even if it breaks the order.
        for start in fixed {
            if !chain.iter().any(|c| c.page == start.page) {
                chain.push(start);
            }
        }
        chain.sort_by_key(|s| s.page);

        let guesses = Self::guesses(&chain, pages);
        let guessed = guesses.iter().map(|s| s.number).collect();
        chain.extend(guesses);
        chain.sort_by_key(|s| s.page);

        let firsts: Vec<u32> = chain.iter().map(|s| s.page).collect();
        let segments: Vec<Segment> = chain
            .into_iter()
            .enumerate()
            .map(|(i, start)| Segment {
                number: start.number,
                title: start.title,
                first: start.page,
                last: start
                    .last
                    .unwrap_or_else(|| firsts.get(i + 1).map_or(to.page, |next| next - 1)),
            })
            .collect();
        let missing = segments
            .windows(2)
            .flat_map(|w| w[0].number + 1..w[1].number)
            .collect();
        SegmentPlan {
            segments,
            guessed,
            missing,
        }
    }

    /// The heaviest run of starts whose numbers go up with the pages. A verse
    /// number or a misread one can only join by pushing out better pages.
    fn best_chain(starts: &[Start]) -> Vec<Start> {
        // For each start: the best weight of a run that ends there, and the
        // start before it in that run.
        let mut best: Vec<(u64, Option<usize>)> = Vec::with_capacity(starts.len());
        for (i, start) in starts.iter().enumerate() {
            let before = (0..i)
                .filter(|&j| {
                    let either_fixed = start.weight.max(starts[j].weight) == Self::OVERRIDE_WEIGHT;
                    starts[j].number < start.number
                        && (either_fixed || start.number - starts[j].number <= Self::LONGEST_GAP)
                })
                .max_by_key(|&j| best[j].0);
            best.push((start.weight + before.map_or(0, |j| best[j].0), before));
        }
        let mut chain = Vec::new();
        let mut at = (0..best.len()).max_by_key(|&i| best[i].0);
        while let Some(i) = at {
            chain.push(starts[i].clone());
            at = best[i].1;
        }
        chain
    }

    /// Starts for the numbers that are missing between two hymns, when as many
    /// pages there look like a first page.
    fn guesses(chain: &[Start], pages: &[PageLook]) -> Vec<Start> {
        let mut guesses = Vec::new();
        for pair in chain.windows(2) {
            let missing = pair[0].number + 1..pair[1].number;
            let titles: Vec<(&PageLook, &PageHead)> = pages
                .iter()
                .filter(|look| pair[0].page < look.page && look.page < pair[1].page)
                .filter(|look| !look.is_verses())
                .filter_map(|look| Some((look, look.head.as_ref()?)))
                .filter(|(_, head)| PageHead::real_words(&head.title) >= 2)
                .collect();
            if missing.len() == titles.len() {
                guesses.extend(missing.zip(titles).map(|(number, (look, head))| Start {
                    page: look.page,
                    number,
                    title: head.title.clone(),
                    last: None,
                    weight: 0,
                }));
            }
        }
        guesses
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        /// The top of a first page: a head, then what OCR makes of music.
        const MUSIC: &'static str = "\na 4\nree @ ——@ —s\n| | \\ ani * i; fr ra\nmy, TT TY PT";
        /// A page of verses.
        const VERSES: &'static str =
            "\nThis blessed Babe was born,\nAnd laid within a manger,\nUpon this blessed morn;";

        fn music(page: u32, top: &str) -> PageLook {
            PageLook::read(page, &format!("{top}{}", Self::MUSIC))
        }

        fn verses(page: u32, top: &str) -> PageLook {
            PageLook::read(page, &format!("{top}{}", Self::VERSES))
        }

        /// `(number, first, last)` of every hymn.
        fn spans(plan: &SegmentPlan) -> Vec<(u32, u32, u32)> {
            plan.segments
                .iter()
                .map(|s| (s.number, s.first, s.last))
                .collect()
        }
    }

    // First lines as tesseract gave them for Christmas Carols New and Old.
    #[test]
    fn page_head_reads_real_first_lines() {
        for (line, number, title) in [
            (
                "8 Good Christian men, rejoice.",
                Some(8),
                "Good Christian men, rejoice.",
            ),
            ("4. Come, pe lofty.", Some(4), "Come, pe lofty."),
            ("%: Come, tune pour heart.", None, "Come, tune pour heart."),
            (
                "Al Carol for Christmas Day.",
                None,
                "Carol for Christmas Day.",
            ),
        ] {
            let head = PageHead::parse(line).unwrap();
            assert_eq!((head.number, &*head.title), (number, title));
        }
        for line in [
            "2.",
            "2 ee ee",
            "6. 10.",
            "7» mf VERSE 6. | —",
            "VERSES 3, 4, 5. |",
            "Exalt His Name;",
            "dim. PP “—o",
            "f >. Rae a s",
            "0 Nothing here",
            "",
        ] {
            assert_eq!(PageHead::parse(line).and_then(|h| h.number), None, "{line}");
        }
        assert_eq!(PageHead::parse("Exalt His Name;"), None);
        assert_eq!(PageHead::parse("7» mf VERSE 6. | —"), None);
    }

    #[test]
    fn page_look_tells_verses_from_music() {
        assert!(Fixture::verses(1, "2.").prose >= 700);
        assert!(Fixture::music(1, "8 Good Christian men").prose <= 300);
        assert_eq!(PageLook::read(1, "").prose, 0);
    }

    #[test]
    fn a_hymn_runs_up_to_the_next_one() {
        let plan = SegmentPlan::build(
            &[
                Fixture::verses(19, "The following collection"),
                Fixture::music(20, "7 Jesu, hail!"),
                Fixture::verses(21, "2."),
                Fixture::music(22, "8 Good Christian men"),
                Fixture::verses(23, "2."),
            ],
            &[],
        );
        assert_eq!(Fixture::spans(&plan), [(7, 20, 21), (8, 22, 23)]);
        assert_eq!((plan.guessed, plan.missing), (vec![], vec![]));
        assert_eq!(plan.segments[1].title, "Good Christian men");
    }

    #[test]
    fn a_verse_number_is_not_a_hymn_number() {
        // Verse 2 of hymn 1 comes before hymn 2, verse 2 of hymn 2 after it.
        let plan = SegmentPlan::build(
            &[
                Fixture::music(8, "1 God rest you merry"),
                Fixture::verses(9, "2 In Bethlehem, in Jewry,"),
                Fixture::music(10, "2 The Manger Throne."),
                Fixture::verses(11, "2 Under the stars"),
                Fixture::music(12, "3 A Virgin unspotted."),
            ],
            &[],
        );
        assert_eq!(Fixture::spans(&plan), [(1, 8, 9), (2, 10, 11), (3, 12, 12)]);
    }

    #[test]
    fn a_number_out_of_order_is_noise() {
        let plan = SegmentPlan::build(
            &[
                Fixture::music(1, "7 Jesu, hail!"),
                Fixture::music(2, "3 kings came"),
                Fixture::music(3, "71 noise and more"),
                Fixture::music(4, "8 Good Christian men"),
                Fixture::music(5, "9 Sleep, Holy Babe"),
            ],
            &[],
        );
        assert_eq!(Fixture::spans(&plan), [(7, 1, 3), (8, 4, 4), (9, 5, 5)]);
    }

    #[test]
    fn an_unreadable_number_is_worked_out_from_its_neighbors() {
        let plan = SegmentPlan::build(
            &[
                Fixture::music(14, "4. Come, pe lofty."),
                Fixture::verses(15, "Be near us"),
                Fixture::music(16, "%: Come, tune pour heart."),
                Fixture::music(18, "6 The First Mowell."),
                Fixture::music(20, "4 Carol for Christmas-Eve,"),
                Fixture::music(22, "8 Good Christian men"),
            ],
            &[],
        );
        assert_eq!(
            Fixture::spans(&plan),
            [
                (4, 14, 15),
                (5, 16, 17),
                (6, 18, 19),
                (7, 20, 21),
                (8, 22, 22)
            ]
        );
        assert_eq!((plan.guessed, plan.missing), (vec![5, 7], vec![]));
    }

    #[test]
    fn a_skipped_number_is_reported_when_no_page_or_too_many_fit() {
        let none = [
            Fixture::music(1, "7 Jesu, hail!"),
            Fixture::verses(2, "smudge"),
            Fixture::music(3, "10 Good King Wenceslas"),
        ];
        let plan = SegmentPlan::build(&none, &[]);
        assert_eq!(Fixture::spans(&plan), [(7, 1, 2), (10, 3, 3)]);
        assert_eq!(plan.missing, [8, 9]);
        let two = [
            Fixture::music(1, "7 Jesu, hail!"),
            Fixture::music(2, "% Good Christian men"),
            Fixture::music(3, "% Good Christian maids"),
            Fixture::music(4, "9 Sleep, Holy Babe"),
        ];
        // The top of hymn 38's third page is no title.
        let verse = [
            Fixture::music(84, "37 Che Wassail Song."),
            Fixture::music(86, "A"),
            Fixture::music(88, "7 VERSE 4. ——"),
            Fixture::music(90, "39 Dives and Lazarus."),
        ];
        assert_eq!(SegmentPlan::build(&verse, &[]).missing, [38]);
        let plan = SegmentPlan::build(&two, &[]);
        assert_eq!(Fixture::spans(&plan), [(7, 1, 3), (9, 4, 4)]);
        assert_eq!((plan.guessed, plan.missing), (vec![], vec![8]));
    }

    #[test]
    fn overrides_win_and_fill_holes() {
        let pages = [
            Fixture::music(1, "7 Jesu, hail!"),
            Fixture::music(2, "smudge"),
            Fixture::music(3, "8 wrong page"),
            Fixture::music(4, "9 Sleep, Holy Babe"),
            Fixture::verses(5, "2."),
            Fixture::verses(6, "advertisement"),
        ];
        let overrides = SegmentOverride::list_from_yaml(
            "- {number: 8, title: Good men, first: 2}\n\
             - {number: 9, title: Sleep, first: 4, last: 5}\n\
             - {number: 60, title: not in these pages, first: 90}\n",
        )
        .unwrap();
        let plan = SegmentPlan::build(&pages, &overrides);
        assert_eq!(Fixture::spans(&plan), [(7, 1, 1), (8, 2, 3), (9, 4, 5)]);
        assert_eq!((plan.guessed, plan.missing), (vec![], vec![]));
        assert_eq!(plan.segments[1].title, "Good men");
    }

    #[test]
    fn a_plan_is_written_in_the_form_of_an_override_file() {
        let pages = [
            Fixture::music(1, "7 Jesu: \"hail\""),
            Fixture::music(3, "8 Good Christian men"),
        ];
        let plan = SegmentPlan::build(&pages, &[]);
        assert_eq!(plan.segments.len(), 2);
        let overrides = SegmentOverride::list_from_yaml(&plan.to_yaml().unwrap()).unwrap();
        assert_eq!(SegmentPlan::build(&pages, &overrides), plan);
    }

    #[test]
    fn no_pages_give_an_empty_plan() {
        assert_eq!(SegmentPlan::build(&[], &[]), SegmentPlan::default());
    }

    #[test]
    fn override_files_are_checked() {
        for bad in [
            "- {number: 0, title: x, first: 1}",
            "- {number: 1, title: x, first: 0}",
            "- {number: 1, title: x, first: 5, last: 4}",
            "- {number: 1, title: x, first: 5, lsat: 6}",
            "number: 1",
        ] {
            assert!(SegmentOverride::list_from_yaml(bad).is_err(), "{bad}");
        }
    }
}
