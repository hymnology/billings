//! The golden set in `corpus/` can be found and used by the score.

use std::path::Path;

use hymn_ingest::{Golden, HymnalManifest, Score, Syllables};
use hymn_kernel::codec::Yaml;

#[test]
fn the_first_ten_carols_are_the_golden_set() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = root.join("hymnals/christmas-carols-new-and-old/manifest.yaml");
    let book = HymnalManifest::load(&manifest).expect("manifest").title;
    let golden = Golden::load(&root.join("corpus"), &book).expect("corpus");
    let numbers: Vec<u32> = golden.iter().map(|g| g.number).collect();
    assert!(
        numbers.starts_with(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        "{numbers:?}"
    );
    // Every one has something to score.
    let score = Score::new(&golden, &[], |_| true);
    for hymn in &score.hymns {
        assert_eq!(hymn.voices.len(), 4, "No. {}", hymn.number);
        assert!(
            hymn.bars > 0 && hymn.other_verses.book > 0,
            "No. {}",
            hymn.number
        );
    }
}

#[test]
fn syllables_are_counted_right_in_nearly_every_word_of_the_corpus() {
    let texts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/texts");
    let (mut words, mut wrong) = (0, Vec::new());
    for entry in std::fs::read_dir(texts).expect("corpus") {
        let yaml = std::fs::read_to_string(entry.expect("entry").path()).expect("text");
        let text = Yaml::text_from_str(&yaml).expect("valid");
        let refrain = text.refrain.iter().flat_map(|r| &r.lines);
        for line in text.stanzas.iter().flat_map(|s| &s.lines).chain(refrain) {
            for word in line.syllables.chunk_by(|_, next| !next.starts_word) {
                let parts: Vec<&str> = word.iter().map(|s| s.text.as_str()).collect();
                let found = Syllables::printed(&parts.concat());
                words += 1;
                if found.len() != parts.len() {
                    wrong.push(format!("{} not {}", found.join("-"), parts.join("-")));
                }
            }
        }
    }
    println!("{} of {words} wrong: {wrong:?}", wrong.len());
    assert!(wrong.len() * 100 <= words * 2, "{wrong:?}");
}
