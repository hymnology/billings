//! `\book` emission for a composed [`Hymnal`] (EPIC-09): one `\bookpart` per
//! entry (number + title in its header) followed by the metrical index as
//! markup back matter. Reuses the single-hymn plate emission with per-entry
//! variable namespacing.

use crate::hymnal::{HymnNumber, Hymnal};

use super::Lily;
use super::lyrics::Verses;
use super::{EngraveOptions, LilySource, Paper};

/// Options for engraving a whole book.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BookOptions {
    /// The pinned LilyPond `\version`.
    pub version: &'static str,
    /// Paper size.
    pub paper: Paper,
    /// Staff height in points, as [`EngraveOptions::staff_size`].
    pub staff_size: u8,
    /// Emit a `\midi` block per entry.
    pub midi: bool,
    /// Quarter-note tempo for the `\midi` blocks.
    pub midi_tempo: u16,
}

impl Default for BookOptions {
    fn default() -> Self {
        BookOptions {
            version: "2.24.0",
            paper: Paper::A4,
            staff_size: EngraveOptions::STAFF_SIZE,
            midi: false,
            midi_tempo: 90,
        }
    }
}

impl Lily {
    /// A letters-only variable suffix for entry `i` (LilyPond identifiers may not
    /// contain digits): `a`, `b`, …, `z`, `aa`, `ab`, …
    fn entry_suffix(i: usize) -> String {
        Self::letters(i, b'a')
    }

    /// Engrave a composed hymnal as a complete, compilable LilyPond `\book`.
    pub fn book(hymnal: &Hymnal, opts: &BookOptions) -> LilySource {
        let mut out = Self::preamble(opts.version, opts.paper, opts.staff_size);

        // Top-level per-entry definitions: global, voices, lyrics (each namespaced).
        let entry_opts = EngraveOptions {
            paper: opts.paper,
            staff_size: opts.staff_size,
            ..Default::default()
        };
        let mut parts: Vec<(usize, Verses, Vec<String>, &str)> = Vec::new();
        for (i, entry) in hymnal.entries().enumerate() {
            let suffix = Self::entry_suffix(i);
            let arr = entry.hymn.arrangement();
            out.push_str(&Self::global_definition(arr, &suffix));
            out.push_str(&Self::voice_definitions(
                arr,
                Self::chorus_start(&entry.hymn),
                &suffix,
            ));
            let verses = Self::verses(&entry.hymn, &entry_opts);
            let (lyric_defs, lyric_vars) = Self::lyric_definitions(&entry.hymn, &verses, &suffix);
            out.push_str(&lyric_defs);
            let word_gap = Self::word_gap(&entry.hymn, &entry_opts, &verses);
            parts.push((i, verses, lyric_vars, word_gap));
        }

        // The book: title, one bookpart per entry, then the index back matter.
        out.push_str("\\book {\n");
        out.push_str(&format!(
            "  \\header {{\n    title = {}\n    tagline = ##f\n  }}\n",
            Self::quoted(&hymnal.title)
        ));

        let midi = opts.midi.then_some(opts.midi_tempo);
        for (entry, (i, verses, lyric_vars, word_gap)) in hymnal.entries().zip(&parts) {
            let suffix = Self::entry_suffix(*i);
            out.push_str("  \\bookpart {\n");
            out.push_str(&format!(
                "    \\header {{ piece = {} title = {} }}\n",
                Self::quoted(&entry.number.to_string()),
                Self::quoted(entry.display_title())
            ));
            let mut score = Self::score_block(
                entry.hymn.arrangement(),
                lyric_vars,
                &suffix,
                verses.placement,
                word_gap,
                midi,
            );
            score.push_str(&Self::verses_after(&entry.hymn, verses));
            for line in score.lines() {
                out.push_str("    ");
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("  }\n");
        }

        out.push_str(&Self::metrical_index_bookpart(hymnal));
        if hymnal.print_melodic_index {
            out.push_str(&Self::melodic_index_bookpart(hymnal));
        }
        out.push_str("}\n");

        LilySource::from_raw(out)
    }

    /// The metrical index as a `\bookpart` of markup: each meter in bold, then its
    /// tunes indented with their numbers.
    fn metrical_index_bookpart(hymnal: &Hymnal) -> String {
        let mut s = String::from(
            "  \\bookpart {\n    \\header { title = \"Metrical Index\" }\n    \\markup \\column {\n",
        );
        for row in &hymnal.indices.metrical {
            s.push_str(&format!(
                "      \\line {{ \\bold {} }}\n",
                Self::quoted(&row.meter)
            ));
            for tune in &row.tunes {
                s.push_str(&Self::index_tune_line(&tune.label, &tune.numbers));
            }
        }
        s.push_str("    }\n  }\n");
        s
    }

    /// The melodic-incipit index (EPIC-12 4c) as a `\bookpart` of markup: each
    /// incipit in phrase groups, in bold, then its tunes indented with their
    /// numbers. Contours are data only and are not printed.
    fn melodic_index_bookpart(hymnal: &Hymnal) -> String {
        let mut s = String::from(
            "  \\bookpart {\n    \\header { title = \"Melodic Index\" }\n    \\markup \\column {\n",
        );
        for row in &hymnal.indices.melodic {
            s.push_str(&format!(
                "      \\line {{ \\bold {} }}\n",
                Self::quoted(&row.grouped())
            ));
            for tune in &row.tunes {
                s.push_str(&Self::index_tune_line(&tune.name, &tune.numbers));
            }
        }
        s.push_str("    }\n  }\n");
        s
    }

    /// One indented index line: a label and its comma-separated numbers.
    fn index_tune_line(label: &str, numbers: &[HymnNumber]) -> String {
        let numbers = numbers
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "      \\line {{ \"    \" {} \"  \" {} }}\n",
            Self::quoted(label),
            Self::quoted(&numbers)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::{Hymn, HymnId, PairingPolicy};
    use crate::hymnal::{HymnalPlan, NumberingPlan, SectionPlan, XrefPolicy};
    use crate::text::HymnText;
    use crate::tune::Arrangement;
    use crate::tune::Tune;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn seed_booklet_melodic() -> Hymnal {
            let mut h = Self::seed_booklet();
            h.print_melodic_index = true;
            h
        }

        fn seed_booklet() -> Hymnal {
            let ag = Hymn::pair(
                HymnId::new("amazing-grace-azmon").unwrap(),
                HymnText::amazing_grace(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap();
            let ws = Hymn::pair(
                HymnId::new("while-shepherds-winchester").unwrap(),
                HymnText::while_shepherds_watched(),
                Tune::winchester_old(),
                Arrangement::winchester_old_unison(),
                PairingPolicy::Strict,
            )
            .unwrap();
            let plan = HymnalPlan {
                title: "Seed Booklet".to_owned(),
                sections: vec![SectionPlan {
                    name: "Hymns".to_owned(),
                    hymns: vec![
                        HymnId::new("amazing-grace-azmon").unwrap(),
                        HymnId::new("while-shepherds-winchester").unwrap(),
                    ],
                }],
                numbering: NumberingPlan::Sequential { start: 1 },
                cross_reference: XrefPolicy::Omit,
                print_melodic_index: false,
            };
            Hymnal::compose(&plan, vec![ag, ws]).unwrap()
        }
    }

    #[test]
    fn book_has_the_expected_skeleton() {
        let src = Lily::book(&Fixture::seed_booklet(), &BookOptions::default()).into_string();
        assert!(src.starts_with("\\version \"2.24.0\"\n"));
        assert!(src.contains("\\book {"));
        assert!(src.contains("title = \"Seed Booklet\""));
        // Two bookparts with numbered titles.
        assert!(src.contains("piece = \"1\" title = \"Amazing Grace\""));
        assert!(src.contains("piece = \"2\""));
        // Per-entry namespaced variables (no collision).
        assert!(src.contains("sopranoa = {"));
        assert!(src.contains("sopranob = {"));
        assert!(src.contains("\\sopranoa"));
        // The metrical index back matter.
        assert!(src.contains("title = \"Metrical Index\""));
        assert!(src.contains("\\bold \"CM\""));
        assert!(src.trim_end().ends_with('}'));
    }

    #[test]
    fn book_is_deterministic() {
        let hymnal = Fixture::seed_booklet();
        let opts = BookOptions::default();
        assert_eq!(Lily::book(&hymnal, &opts), Lily::book(&hymnal, &opts));
    }

    #[test]
    fn golden_seed_booklet() {
        // The whole \book, pinned diff-by-diff (compiles under LilyPond — see
        // hymn-render's `render_corpus --book`).
        let golden = include_str!("../../tests/golden/seed_booklet.ly");
        let src = Lily::book(&Fixture::seed_booklet(), &BookOptions::default());
        assert_eq!(src.as_str().trim_end(), golden.trim_end());
    }

    #[test]
    fn engrave_book_melodic_index_page_only_when_switched_on() {
        let opts = BookOptions::default();
        let off = Lily::book(&Fixture::seed_booklet(), &opts).into_string();
        assert!(!off.contains("Melodic Index"));

        let hymnal = Fixture::seed_booklet_melodic();
        let on = Lily::book(&hymnal, &opts).into_string();
        let page = on.find("title = \"Melodic Index\"").expect("melodic page");
        let metrical = on.find("title = \"Metrical Index\"").unwrap();
        assert!(metrical < page);
        for row in &hymnal.indices.melodic {
            assert!(on.contains(&format!("\\bold {}", Lily::quoted(&row.grouped()))));
        }
    }

    #[test]
    fn engrave_book_melodic_index_escapes_tune_names() {
        let mut hymnal = Fixture::seed_booklet_melodic();
        let hostile = r#"AZ"MON\"#;
        hymnal.indices.melodic[0].tunes[0].name = hostile.to_owned();
        let src = Lily::book(&hymnal, &BookOptions::default()).into_string();
        assert!(src.contains(&Lily::quoted(hostile)));
        assert!(!src.contains(&format!("\"{hostile}\"")));
    }

    #[test]
    fn engrave_book_golden_seed_booklet_melodic() {
        let golden = include_str!("../../tests/golden/seed_booklet_melodic.ly");
        let src = Lily::book(&Fixture::seed_booklet_melodic(), &BookOptions::default());
        assert_eq!(src.as_str().trim_end(), golden.trim_end());
    }
}
