//! The golden set in `corpus/` can be found and used by the score.

use std::path::Path;

use hymn_ingest::{Golden, HymnalManifest, Score};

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
