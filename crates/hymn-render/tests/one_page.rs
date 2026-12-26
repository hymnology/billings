//! Holds the kernel's page estimate to LilyPond's real page count, for every
//! hymn in `corpus/`. Skips loudly when LilyPond is not installed.

use std::path::{Path, PathBuf};

use hymn_kernel::codec::Yaml;
use hymn_kernel::engrave::{EngraveOptions, Lily, LyricPlacement};
use hymn_kernel::hymn::Hymn;
use hymn_render::{Formats, Lilypond, RenderRequest};

/// The hymns of the corpus folder and their page counts.
struct Corpus;

impl Corpus {
    fn read(path: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn hymns() -> Vec<Hymn> {
        let pairings = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/pairings");
        let mut names: Vec<String> = std::fs::read_dir(pairings)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
            .iter()
            .map(|name| {
                let record =
                    Yaml::pairing_from_str(&Self::read(&format!("pairings/{name}"))).unwrap();
                let (text, tune, arr) = (&record.text, &record.tune, &record.arrangement);
                Hymn::pair_with_splits(
                    record.id.clone(),
                    Yaml::text_from_str(&Self::read(&format!("texts/{text}.yaml"))).unwrap(),
                    Yaml::tune_from_str(&Self::read(&format!("tunes/{tune}.yaml"))).unwrap(),
                    Yaml::arrangement_from_str(&Self::read(&format!(
                        "arrangements/{tune}/{arr}.yaml"
                    )))
                    .unwrap(),
                    record.policy.clone(),
                    record.splits.clone(),
                )
                .unwrap()
            })
            .collect()
    }

    /// Whether the hymn takes one page. LilyPond numbers its SVG files only
    /// when there is more than one.
    fn is_one_page(ly: &Lilypond, hymn: &Hymn, lyrics: LyricPlacement, out: &Path) -> bool {
        let opts = EngraveOptions {
            lyrics,
            ..Default::default()
        };
        let name = hymn.id().as_str().to_owned();
        let rendered = ly
            .render(
                &Lily::engrave(hymn, &opts).unwrap(),
                &RenderRequest {
                    formats: Formats::SVG,
                    out_dir: out.join(format!("{lyrics:?}")),
                    basename: name.clone(),
                    cache: None,
                    resolution_dpi: None,
                },
            )
            .unwrap();
        rendered.artifacts[0].path.file_stem().unwrap() == name.as_str()
    }
}

#[test]
fn hymns_take_one_page_whenever_the_five_verse_limit_allows_it() {
    let ly = match Lilypond::discover() {
        Ok(ly) => ly,
        Err(e) => {
            eprintln!("SKIP (lilypond unavailable): {e}");
            return;
        }
    };
    let out: PathBuf =
        std::env::temp_dir().join(format!("hymn-render-one-page-{}", std::process::id()));
    let hymns = Corpus::hymns();
    assert!(!hymns.is_empty());

    let (ly, out_dir) = (&ly, &out);
    std::thread::scope(|threads| {
        for chunk in hymns.chunks(hymns.len().div_ceil(4)) {
            threads.spawn(move || {
                for hymn in chunk {
                    let chosen = Lily::engrave(hymn, &EngraveOptions::default()).unwrap();
                    let under_notes = chosen.as_str().matches("\\lyricsto").count();
                    let verses = hymn.text().stanzas.len();
                    let fits = |lyrics| Corpus::is_one_page(ly, hymn, lyrics, out_dir);
                    let id = hymn.id();
                    assert!((1..=5).contains(&under_notes), "{id}: {under_notes}");
                    let one_page = fits(LyricPlacement::OnePage);
                    if verses <= 5 {
                        let all_fit = fits(LyricPlacement::Interlinear);
                        assert!(under_notes == verses || !all_fit, "{id}");
                        assert!(under_notes < verses || one_page, "{id}");
                    }
                    // Smaller notes are worth it only when they save a page.
                    let usual_size = chosen.as_str().contains("staff-size 16)");
                    assert!(usual_size || one_page, "{id}");
                    // A second page only when one verse under the notes needs
                    // it too.
                    assert!(one_page || !fits(LyricPlacement::VersesAfter), "{id}");
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&out);
}
