//! End-to-end proof (EPIC-06 Phase 3): engrave every seed-corpus hymn and
//! render it to PDF + SVG + MIDI. This is the standing check that EPIC-05's
//! emitted source *actually compiles* under the installed LilyPond.
//!
//! Run: `cargo run -p hymn-render --example render_corpus [OUT_DIR]`
//! (defaults to `./corpus-render`).

use hymn_kernel::codec::yaml;
use hymn_kernel::engrave::{EngraveOptions, engrave};
use hymn_kernel::hymn::{HymnId, PairingPolicy, pair};
use hymn_render::{Formats, Lilypond, RenderRequest};

/// One corpus hymn: a slug plus the three YAML documents it pairs.
struct Seed {
    slug: &'static str,
    text: &'static str,
    tune: &'static str,
    arrangement: &'static str,
}

const SEEDS: &[Seed] = &[Seed {
    slug: "amazing-grace-azmon",
    text: include_str!("../../../corpus/texts/amazing-grace.yaml"),
    tune: include_str!("../../../corpus/tunes/azmon.yaml"),
    arrangement: include_str!("../../../corpus/arrangements/azmon/azmon-satb.yaml"),
}];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "corpus-render".to_owned());

    let lilypond = Lilypond::discover().map_err(|e| format!("{e}\nInstall LilyPond >= 2.24."))?;
    println!(
        "Using {} ({})",
        lilypond.binary().display(),
        lilypond.version().raw
    );

    for seed in SEEDS {
        let text = yaml::text_from_str(seed.text)?;
        let tune = yaml::tune_from_str(seed.tune)?;
        let arrangement = yaml::arrangement_from_str(seed.arrangement)?;
        // The kernel's error types impl std::error::Error, so `?` composes.
        let hymn = pair(
            HymnId::new(seed.slug)?,
            text,
            tune,
            arrangement,
            PairingPolicy::Strict,
        )?;
        let source = engrave(
            &hymn,
            &EngraveOptions {
                midi: true,
                ..Default::default()
            },
        );
        let rendered = lilypond.render(
            &source,
            &RenderRequest {
                formats: Formats::PDF | Formats::SVG | Formats::MIDI,
                out_dir: out_dir.clone().into(),
                basename: seed.slug.to_owned(),
                cache: None,
                resolution_dpi: None,
            },
        )?;
        for artifact in &rendered.artifacts {
            println!(
                "  {:<5} {}  ({})",
                format!("{:?}", artifact.format),
                artifact.path.display(),
                artifact.hash
            );
        }
    }

    println!("Rendered {} hymn(s) into {out_dir}/", SEEDS.len());
    Ok(())
}
