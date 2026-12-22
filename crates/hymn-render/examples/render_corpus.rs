//! End-to-end proof (EPIC-06 Phase 3 + EPIC-09 Phase 3b): engrave and render
//! the seed corpus.
//!
//! - `cargo run -p hymn-render --example render_corpus [OUT_DIR]`
//!   renders each seed hymn to PDF + SVG + MIDI.
//! - `cargo run -p hymn-render --example render_corpus -- --book [OUT_DIR]`
//!   composes the seed booklet and renders the whole `\book` to one PDF —
//!   proving EPIC-05/09 source compiles under the installed LilyPond.

use hymn_kernel::codec::Yaml;
use hymn_kernel::engrave::{BookOptions, EngraveOptions, Lily};
use hymn_kernel::hymn::{Hymn, HymnId, PairingRecord};
use hymn_kernel::hymnal::Hymnal;
use hymn_render::{Formats, Lilypond, RenderRequest};

// The seed corpus, embedded at compile time (kernel stays path-free).
const TEXTS: &[(&str, &str)] = &[
    (
        "amazing-grace",
        include_str!("../../../corpus/texts/amazing-grace.yaml"),
    ),
    (
        "while-shepherds-watched",
        include_str!("../../../corpus/texts/while-shepherds-watched.yaml"),
    ),
];
const TUNES: &[(&str, &str)] = &[
    ("azmon", include_str!("../../../corpus/tunes/azmon.yaml")),
    (
        "winchester-old",
        include_str!("../../../corpus/tunes/winchester-old.yaml"),
    ),
];
const ARRANGEMENTS: &[(&str, &str)] = &[
    (
        "azmon-satb",
        include_str!("../../../corpus/arrangements/azmon/azmon-satb.yaml"),
    ),
    (
        "winchester-old-unison",
        include_str!("../../../corpus/arrangements/winchester-old/winchester-old-unison.yaml"),
    ),
];
const PAIRINGS: &[&str] = &[
    include_str!("../../../corpus/pairings/amazing-grace-azmon.yaml"),
    include_str!("../../../corpus/pairings/while-shepherds-winchester.yaml"),
];
const BOOKLET: &str = include_str!("../../../corpus/hymnals/seed-booklet.yaml");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let book_mode = args.peek().map(String::as_str) == Some("--book");
    if book_mode {
        args.next();
    }
    let out_dir = args.next().unwrap_or_else(|| "corpus-render".to_owned());

    let lilypond = Lilypond::discover().map_err(|e| format!("{e}\nInstall LilyPond >= 2.24."))?;
    println!(
        "Using {} ({})",
        lilypond.binary().display(),
        lilypond.version().raw
    );

    if book_mode {
        return SeedCorpus::render_book(&lilypond, &out_dir);
    }

    for record in SeedCorpus::all_pairings()? {
        let hymn = SeedCorpus::realize(&record)?;
        let source = Lily::engrave(
            &hymn,
            &EngraveOptions {
                midi: true,
                ..Default::default()
            },
        )?;
        let rendered = lilypond.render(
            &source,
            &RenderRequest {
                formats: Formats::PDF | Formats::SVG | Formats::MIDI,
                out_dir: out_dir.clone().into(),
                basename: record.id.as_str().to_owned(),
                cache: None,
                resolution_dpi: None,
            },
        )?;
        for artifact in &rendered.artifacts {
            println!(
                "  {:<5} {}",
                format!("{:?}", artifact.format),
                artifact.path.display()
            );
        }
    }
    println!("Rendered {} hymn(s) into {out_dir}/", PAIRINGS.len());
    Ok(())
}

/// The embedded seed corpus and the steps that realize and render it.
struct SeedCorpus;

impl SeedCorpus {
    fn lookup<'a>(table: &'a [(&str, &str)], id: &str) -> Result<&'a str, String> {
        table
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, v)| *v)
            .ok_or_else(|| format!("corpus is missing '{id}'"))
    }

    /// Realize a pairing record into a `Hymn` by loading the three aggregates it names.
    fn realize(record: &PairingRecord) -> Result<Hymn, Box<dyn std::error::Error>> {
        let text = Yaml::text_from_str(Self::lookup(TEXTS, record.text.as_str())?)?;
        let tune = Yaml::tune_from_str(Self::lookup(TUNES, record.tune.as_str())?)?;
        let arrangement =
            Yaml::arrangement_from_str(Self::lookup(ARRANGEMENTS, record.arrangement.as_str())?)?;
        Ok(Hymn::pair_with_splits(
            record.id.clone(),
            text,
            tune,
            arrangement,
            record.policy.clone(),
            record.splits.clone(),
        )?)
    }

    fn all_pairings() -> Result<Vec<PairingRecord>, Box<dyn std::error::Error>> {
        PAIRINGS
            .iter()
            .map(|p| Ok(Yaml::pairing_from_str(p)?))
            .collect()
    }

    fn render_book(lilypond: &Lilypond, out_dir: &str) -> Result<(), Box<dyn std::error::Error>> {
        let plan = Yaml::hymnal_plan_from_str(BOOKLET)?;
        // Realize exactly the hymns the plan names.
        let wanted: Vec<HymnId> = plan.sections.iter().flat_map(|s| s.hymns.clone()).collect();
        let mut hymns = Vec::new();
        for record in Self::all_pairings()? {
            if wanted.contains(&record.id) {
                hymns.push(Self::realize(&record)?);
            }
        }
        let hymnal = Hymnal::compose(&plan, hymns)?;
        println!(
            "Composed \"{}\": {} entr(ies), {} metrical group(s)",
            hymnal.title,
            hymnal.entries().count(),
            hymnal.indices.metrical.len()
        );

        let source = Lily::book(&hymnal, &BookOptions::default());
        let rendered = lilypond.render(
            &source,
            &RenderRequest {
                formats: Formats::PDF,
                out_dir: out_dir.into(),
                basename: "seed-booklet".to_owned(),
                cache: None,
                resolution_dpi: None,
            },
        )?;
        for artifact in &rendered.artifacts {
            println!(
                "  {:<5} {}",
                format!("{:?}", artifact.format),
                artifact.path.display()
            );
        }
        Ok(())
    }
}
