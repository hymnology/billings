//! A guided tour of the EPIC-01 Hymn Text domain, using only the crate's
//! **public API** (no test fixtures). Run it with:
//!
//! ```text
//! cargo run --example hymn_text_tour
//! ```
//!
//! It walks the three things EPIC-01 delivers: meters (with alias-blind
//! equality), the syllable-based text structure (with the display-text fold),
//! and metrical scanning (report, never panic, never fix).

use hymn_kernel::text::meter::Meter;
use hymn_kernel::text::{
    Credit, CreditRole, HymnText, Language, Line, PdBasis, Rights, ScriptureRef, SourceRef, Stanza,
    Syllable, TextAttribution, TextId, Topic, YearRange,
};

fn main() {
    Tour::section("1. Meter — aliases are sugar over ONE canonical signature");
    let cm: Meter = "CM".parse().unwrap();
    let dotted: Meter = "8.6.8.6".parse().unwrap();
    println!(
        "  \"CM\".parse() == \"8.6.8.6\".parse()  ->  {}",
        cm == dotted
    );
    println!("  \"8.6.8.6\" displays as                ->  {dotted}");
    let cmd: Meter = "CMD".parse().unwrap();
    let dcm: Meter = "DCM".parse().unwrap();
    println!(
        "  \"CMD\".parse() == \"DCM\".parse()      ->  {}",
        cmd == dcm
    );
    if let Meter::Measured(sig) = &cmd {
        println!(
            "  \"CMD\" expands to stanza counts       ->  {:?}",
            sig.stanza_counts()
        );
    }

    Tour::section("2. Text structure — a line is SYLLABLES; display text is a fold");
    let hymn = Tour::amazing_grace();
    println!("  {}  [{}]", hymn.incipit, hymn.meter);
    for (i, line) in hymn.stanzas[0].lines.iter().enumerate() {
        println!(
            "    line {i}: {} syllables  ->  \"{}\"",
            line.syllable_count(),
            line.text()
        );
    }
    let newton = hymn.attribution.authors().next().unwrap();
    println!("  author: {newton}   rights: {}", hymn.rights);

    Tour::section("3. Scanning — report violations, never panic, never fix");
    println!("  scan(clean Amazing Grace)          ->  {:?}", hymn.scan());

    let mut short = hymn.clone();
    short.stanzas[0].lines[0].syllables.pop(); // drop "sound": 8 -> 7 in CM
    println!(
        "  scan(line 0 with 7 syllables)      ->  {:?}",
        short.scan()
    );

    let mut extra = hymn.clone();
    extra.stanzas[0].lines.push(Line {
        syllables: vec![Syllable::word("surplus")],
    });
    println!(
        "  scan(a 5th line in a 4-line CM)    ->  {:?}",
        extra.scan()
    );

    let mut irregular = hymn.clone();
    irregular.meter = Meter::Irregular;
    println!(
        "  scan(declared Irregular)           ->  {:?}",
        irregular.scan()
    );

    println!();
}

/// Helpers for this tour: section banners and an "Amazing Grace" built from
/// the public API (it mirrors the test fixture).
struct Tour;

impl Tour {
    fn section(title: &str) {
        println!("\n== {title} ==");
    }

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

    fn line(words: &[&str]) -> Line {
        Line {
            syllables: words.iter().flat_map(|w| Self::syllabify(w)).collect(),
        }
    }

    fn amazing_grace() -> HymnText {
        HymnText {
            id: TextId::new("amazing-grace").unwrap(),
            incipit: "Amazing grace how sweet the sound".to_owned(),
            title: Some("Amazing Grace".to_owned()),
            language: Language::new("en"),
            meter: "CM".parse().unwrap(),
            stanzas: vec![Stanza {
                lines: vec![
                    Self::line(&["A-maz-ing", "grace", "how", "sweet", "the", "sound"]),
                    Self::line(&["That", "saved", "a", "wretch", "like", "me"]),
                    Self::line(&["I", "once", "was", "lost", "but", "now", "am", "found"]),
                    Self::line(&["Was", "blind", "but", "now", "I", "see"]),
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
}
