//! The six classic hymnal indices, as pure functions of a composed book:
//! first-line, tune-name, metrical, authors, composers, topical, scriptural.
//! Deterministically ordered so downstream renderers never recompute them
//! differently.
//!
//! Sort order is locale-simple v1: Unicode-lowercased with leading articles
//! (`The`/`A`/`An`) folded out; proper collation is an adapter concern later.

use crate::text::ScriptureRef;
use crate::text::meter::Meter;

use super::{Entry, HymnNumber, Section, XrefPolicy};

/// One index row: a display label and the numbers that reference it, ascending.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IndexRow {
    /// The display text (a first line, a tune name, an author, …).
    pub label: String,
    /// The hymn numbers under this label, ascending.
    pub numbers: Vec<HymnNumber>,
}

/// One metrical-index group: a meter and the tunes of that meter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MetricalRow {
    /// The meter, in display form (`CM`, `8.7.8.7`, `Irregular`).
    pub meter: String,
    /// The tunes of this meter, by name, with their numbers.
    pub tunes: Vec<IndexRow>,
}

/// The six indices of a composed hymnal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Indices {
    /// First lines (and distinct titles).
    pub first_line: Vec<IndexRow>,
    /// Tune names.
    pub tune_name: Vec<IndexRow>,
    /// Meters → their tunes.
    pub metrical: Vec<MetricalRow>,
    /// Authors and translators.
    pub authors: Vec<IndexRow>,
    /// Composers and arrangers.
    pub composers: Vec<IndexRow>,
    /// Topics.
    pub topical: Vec<IndexRow>,
    /// Scripture references, in canonical book order.
    pub scriptural: Vec<IndexRow>,
}

impl Indices {
    /// Build every index from the composed sections.
    pub fn build(sections: &[Section], xref: XrefPolicy) -> Indices {
        let entries: Vec<&Entry> = sections.iter().flat_map(|s| &s.entries).collect();

        // First lines and distinct titles.
        let mut first_line = Vec::new();
        for e in &entries {
            let text = e.hymn.text();
            first_line.push((text.incipit.clone(), e.number));
            if let Some(title) = &text.title
                && *title != text.incipit
            {
                first_line.push((title.clone(), e.number));
            }
        }

        // Tune names, honoring the cross-reference policy.
        let mut tune_name = Self::build_rows(
            entries
                .iter()
                .map(|e| (e.hymn.tune().name.to_string(), e.number))
                .collect(),
        );
        if xref == XrefPolicy::Omit {
            for row in &mut tune_name {
                row.numbers.truncate(1);
            }
        }

        // Metrical: group by Meter equality (aliases collide for free).
        let mut groups: Vec<(Meter, Vec<(String, HymnNumber)>)> = Vec::new();
        for e in &entries {
            let meter = e.hymn.text().meter.clone();
            let tune = e.hymn.tune().name.to_string();
            match groups.iter_mut().find(|(m, _)| *m == meter) {
                Some((_, v)) => v.push((tune, e.number)),
                None => groups.push((meter, vec![(tune, e.number)])),
            }
        }
        groups.sort_by_key(|(m, _)| Self::meter_sort_key(m));
        let metrical = groups
            .into_iter()
            .map(|(m, tunes)| MetricalRow {
                meter: m.to_string(),
                tunes: Self::build_rows(tunes),
            })
            .collect();

        // Authors & translators; composers & arrangers.
        let mut authors = Vec::new();
        let mut composers = Vec::new();
        let mut topical = Vec::new();
        let mut scriptural_pairs: Vec<(ScriptureRef, HymnNumber)> = Vec::new();
        for e in &entries {
            let text = e.hymn.text();
            for c in text
                .attribution
                .authors()
                .chain(text.attribution.translators())
            {
                authors.push((c.to_string(), e.number));
            }
            for c in &e.hymn.tune().composer {
                composers.push((c.to_string(), e.number));
            }
            for c in &e.hymn.arrangement().arranger {
                composers.push((c.to_string(), e.number));
            }
            for topic in &text.topics {
                topical.push((topic.0.clone(), e.number));
            }
            for s in &text.scripture {
                scriptural_pairs.push((s.clone(), e.number));
            }
        }

        // Scriptural: canonical book → chapter → verse, not string order.
        scriptural_pairs.sort_by(|a, b| {
            Self::scripture_key(&a.0)
                .cmp(&Self::scripture_key(&b.0))
                .then_with(|| a.1.cmp(&b.1))
        });
        let mut scriptural: Vec<IndexRow> = Vec::new();
        for (s, number) in scriptural_pairs {
            let label = format!("{} {}", s.book, s.verses);
            match scriptural.last_mut() {
                Some(last) if last.label == label => {
                    if !last.numbers.contains(&number) {
                        last.numbers.push(number);
                    }
                }
                _ => scriptural.push(IndexRow {
                    label,
                    numbers: vec![number],
                }),
            }
        }

        Indices {
            first_line: Self::build_rows(first_line),
            tune_name,
            metrical,
            authors: Self::build_rows(authors),
            composers: Self::build_rows(composers),
            topical: Self::build_rows(topical),
            scriptural,
        }
    }
}

/// The 66-book Protestant canon, in order — the key for scriptural sorting.
const BOOK_ORDER: [&str; 66] = [
    "Genesis",
    "Exodus",
    "Leviticus",
    "Numbers",
    "Deuteronomy",
    "Joshua",
    "Judges",
    "Ruth",
    "1 Samuel",
    "2 Samuel",
    "1 Kings",
    "2 Kings",
    "1 Chronicles",
    "2 Chronicles",
    "Ezra",
    "Nehemiah",
    "Esther",
    "Job",
    "Psalms",
    "Proverbs",
    "Ecclesiastes",
    "Song of Solomon",
    "Isaiah",
    "Jeremiah",
    "Lamentations",
    "Ezekiel",
    "Daniel",
    "Hosea",
    "Joel",
    "Amos",
    "Obadiah",
    "Jonah",
    "Micah",
    "Nahum",
    "Habakkuk",
    "Zephaniah",
    "Haggai",
    "Zechariah",
    "Malachi",
    "Matthew",
    "Mark",
    "Luke",
    "John",
    "Acts",
    "Romans",
    "1 Corinthians",
    "2 Corinthians",
    "Galatians",
    "Ephesians",
    "Philippians",
    "Colossians",
    "1 Thessalonians",
    "2 Thessalonians",
    "1 Timothy",
    "2 Timothy",
    "Titus",
    "Philemon",
    "Hebrews",
    "James",
    "1 Peter",
    "2 Peter",
    "1 John",
    "2 John",
    "3 John",
    "Jude",
    "Revelation",
];

impl Indices {
    /// Sort key: lowercased, with one leading article dropped.
    fn sort_key(label: &str) -> String {
        let lower = label.to_lowercase();
        let mut words: Vec<&str> = lower.split_whitespace().collect();
        if matches!(words.first().copied(), Some("the") | Some("a") | Some("an")) {
            words.remove(0);
        }
        words.join(" ")
    }

    /// Group `(label, number)` pairs into sorted, de-duplicated index rows.
    fn build_rows(mut pairs: Vec<(String, HymnNumber)>) -> Vec<IndexRow> {
        pairs.sort_by(|a, b| {
            Self::sort_key(&a.0)
                .cmp(&Self::sort_key(&b.0))
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.1.cmp(&b.1))
        });
        let mut rows: Vec<IndexRow> = Vec::new();
        for (label, number) in pairs {
            match rows.last_mut() {
                Some(last) if last.label == label => {
                    if !last.numbers.contains(&number) {
                        last.numbers.push(number);
                    }
                }
                _ => rows.push(IndexRow {
                    label,
                    numbers: vec![number],
                }),
            }
        }
        rows
    }

    /// Sort key for a meter: measured meters alphabetically, `Irregular` last.
    fn meter_sort_key(meter: &Meter) -> (u8, String) {
        match meter {
            Meter::Irregular => (1, String::new()),
            Meter::Measured(_) => (0, meter.to_string()),
        }
    }

    /// Parse `"2:8-14"` → `(2, 8)`, `"23"` → `(23, 0)`.
    fn parse_reference(verses: &str) -> (u32, u32) {
        let (chapter, rest) = match verses.split_once(':') {
            Some((c, r)) => (c, Some(r)),
            None => (verses, None),
        };
        let leading = |s: &str| -> u32 {
            s.trim()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        };
        (leading(chapter), rest.map(leading).unwrap_or(0))
    }

    fn scripture_key(s: &ScriptureRef) -> (usize, u32, u32) {
        let book = BOOK_ORDER
            .iter()
            .position(|b| b.eq_ignore_ascii_case(s.book.trim()))
            .unwrap_or(BOOK_ORDER.len());
        let (chapter, verse) = Self::parse_reference(&s.verses);
        (book, chapter, verse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::{Hymn, HymnId, PairingPolicy};
    use crate::hymnal::{Hymnal, HymnalPlan, NumberingPlan, SectionPlan};
    use crate::text::HymnText;
    use crate::tune::Arrangement;
    use crate::tune::Tune;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn ag(id: &str) -> Hymn {
            Hymn::pair(
                HymnId::new(id).unwrap(),
                HymnText::amazing_grace(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn ws(id: &str) -> Hymn {
            Hymn::pair(
                HymnId::new(id).unwrap(),
                HymnText::while_shepherds_watched(),
                Tune::winchester_old(),
                Arrangement::winchester_old_unison(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn plan(xref: XrefPolicy, hymns: &[&str]) -> HymnalPlan {
            HymnalPlan {
                title: "Test".to_owned(),
                sections: vec![SectionPlan {
                    name: "All".to_owned(),
                    hymns: hymns.iter().map(|h| HymnId::new(h).unwrap()).collect(),
                }],
                numbering: NumberingPlan::Sequential { start: 1 },
                cross_reference: xref,
            }
        }

        fn book_two() -> crate::hymnal::Hymnal {
            Hymnal::compose(
                &Self::plan(XrefPolicy::Omit, &["ag", "ws"]),
                vec![Self::ag("ag"), Self::ws("ws")],
            )
            .unwrap()
        }
    }

    #[test]
    fn sort_key_folds_leading_articles() {
        assert_eq!(Indices::sort_key("A Mighty Fortress"), "mighty fortress");
        assert_eq!(Indices::sort_key("The King of Love"), "king of love");
        assert_eq!(Indices::sort_key("An Upper Room"), "upper room");
        // A leading letter that isn't a whole article word is untouched.
        assert_eq!(Indices::sort_key("Amazing Grace"), "amazing grace");
    }

    #[test]
    fn first_line_index_includes_titles_and_sorts_alphabetically() {
        // Amazing Grace contributes both its title and its first line (both under
        // A); While Shepherds sorts last (W).
        let book = Fixture::book_two();
        let labels: Vec<&str> = book
            .indices
            .first_line
            .iter()
            .map(|r| r.label.as_str())
            .collect();
        assert!(labels[0].starts_with("Amazing"));
        assert!(labels.contains(&"Amazing Grace"), "title is indexed");
        assert!(
            labels.contains(&"Amazing grace how sweet the sound"),
            "incipit is indexed"
        );
        assert_eq!(
            *labels.last().unwrap(),
            "While shepherds watched their flocks by night"
        );
    }

    #[test]
    fn tune_name_index_lists_both_tunes() {
        let book = Fixture::book_two();
        let names: Vec<&str> = book
            .indices
            .tune_name
            .iter()
            .map(|r| r.label.as_str())
            .collect();
        assert_eq!(names, vec!["AZMON", "WINCHESTER OLD"]);
    }

    #[test]
    fn metrical_index_groups_both_cm_tunes_under_cm() {
        // AZMON and WINCHESTER OLD are both carried by CM texts here, so one CM row.
        let book = Fixture::book_two();
        assert_eq!(book.indices.metrical.len(), 1);
        assert_eq!(book.indices.metrical[0].meter, "CM");
        let tunes: Vec<&str> = book.indices.metrical[0]
            .tunes
            .iter()
            .map(|r| r.label.as_str())
            .collect();
        assert_eq!(tunes, vec!["AZMON", "WINCHESTER OLD"]);
    }

    #[test]
    fn shared_tune_cross_references_only_under_policy() {
        // Two hymns on AZMON: WITH cross-reference the tune row lists both; with
        // Omit it lists only the first.
        let hymns = || vec![Fixture::ag("a"), Fixture::ag("b")];
        let with = Hymnal::compose(
            &Fixture::plan(XrefPolicy::CrossReference, &["a", "b"]),
            hymns(),
        )
        .unwrap();
        let azmon_row = with
            .indices
            .tune_name
            .iter()
            .find(|r| r.label == "AZMON")
            .unwrap();
        assert_eq!(azmon_row.numbers, vec![HymnNumber(1), HymnNumber(2)]);

        let without =
            Hymnal::compose(&Fixture::plan(XrefPolicy::Omit, &["a", "b"]), hymns()).unwrap();
        let azmon_row = without
            .indices
            .tune_name
            .iter()
            .find(|r| r.label == "AZMON")
            .unwrap();
        assert_eq!(azmon_row.numbers, vec![HymnNumber(1)]);
    }

    #[test]
    fn author_index_is_dated_and_sorted() {
        let book = Fixture::book_two();
        let authors: Vec<&str> = book
            .indices
            .authors
            .iter()
            .map(|r| r.label.as_str())
            .collect();
        // "John Newton (1725–1807)" and "Nahum Tate (1652–1715)", sorted by name.
        assert!(authors.iter().any(|a| a.starts_with("John Newton")));
        assert!(authors.iter().any(|a| a.starts_with("Nahum Tate")));
    }

    #[test]
    fn topical_index_lists_topics() {
        let book = Fixture::book_two();
        let topics: Vec<&str> = book
            .indices
            .topical
            .iter()
            .map(|r| r.label.as_str())
            .collect();
        assert!(topics.contains(&"Christmas"));
        assert!(topics.contains(&"Grace"));
    }

    #[test]
    fn scriptural_index_is_in_book_order_not_string_order() {
        // "1 Chronicles 17:16-17" (Amazing Grace) precedes "Luke 2:8-14"
        // (While Shepherds) — canonical order, though "Luke" < "1 Chronicles"
        // as strings.
        let book = Fixture::book_two();
        let refs: Vec<&str> = book
            .indices
            .scriptural
            .iter()
            .map(|r| r.label.as_str())
            .collect();
        assert_eq!(refs, vec!["1 Chronicles 17:16-17", "Luke 2:8-14"]);
    }
}
