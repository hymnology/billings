//! Check and render one pairing straight from the `corpus/` folder — the
//! review loop for hand-authored hymns (EPIC-07 Phase 1a, the golden set).
//!
//! ```text
//! cargo run -p hymn-render --example render_pairing -- <pairing-slug> [OUT_DIR]
//!     [--corpus DIR] [--canonicalize] [--no-render] [--all-formats]
//! ```
//!
//! Loads `pairings/<slug>.yaml`, then the text, tune and arrangement it names
//! (`texts/<text>.yaml`, `tunes/<tune>.yaml`,
//! `arrangements/<tune>/<arrangement>.yaml`), pairs them, prints every
//! `validate` violation, engraves, and renders PDF + MIDI into `OUT_DIR`
//! (default `corpus-render/`); `--all-formats` adds SVG and PNG, one file for
//! each page. With no slug, or an unknown one, it lists the slugs there are and
//! fails. With `--canonicalize` it rewrites the four
//! files in the codec's canonical form first. Each file that is not already
//! canonical is reported.
//!
//! It also lists every stanza line whose syllable count differs from its
//! phrase's slur groups, with the phrase's note count, so a `splits:` entry
//! can be written for it. Stanza and line numbers in that list count from 1,
//! as in the pairing file.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hymn_kernel::codec::Yaml;
use hymn_kernel::engrave::{EngraveOptions, Lily};
use hymn_kernel::hymn::Hymn;
use hymn_kernel::tune::melody::Event;
use hymn_render::{Formats, Lilypond, RenderRequest};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Parsed command-line options.
struct Opts {
    slug: String,
    out_dir: String,
    corpus: PathBuf,
    canonicalize: bool,
    render: bool,
    formats: Formats,
}

impl Opts {
    fn parse() -> Res<Opts> {
        let mut positional = Vec::new();
        let mut corpus = PathBuf::from("corpus");
        let (mut canonicalize, mut render) = (false, true);
        let mut formats = Formats::PDF | Formats::MIDI;
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--corpus" => corpus = args.next().ok_or("--corpus needs a folder")?.into(),
                "--canonicalize" => canonicalize = true,
                "--no-render" => render = false,
                "--all-formats" => formats = formats | Formats::SVG | Formats::PNG,
                _ => positional.push(a),
            }
        }
        let mut positional = positional.into_iter();
        Ok(Opts {
            slug: positional.next().unwrap_or_default(),
            out_dir: positional
                .next()
                .unwrap_or_else(|| "corpus-render".to_owned()),
            corpus,
            canonicalize,
            render,
            formats,
        })
    }
}

/// One corpus file: its path, its text, and the codec's canonical form of it.
struct CorpusFile;

impl CorpusFile {
    fn read(path: &Path) -> Res<String> {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()).into())
    }

    /// Report (or, with `write`, fix) a file that is not in canonical form.
    fn canonical(path: &Path, current: &str, canonical: &str, write: bool) -> Res<()> {
        if current == canonical {
            return Ok(());
        }
        if write {
            std::fs::write(path, canonical)?;
            println!("  rewrote {} in canonical form", path.display());
        } else {
            println!(
                "  note: {} is not in canonical form (run with --canonicalize)",
                path.display()
            );
        }
        Ok(())
    }

    /// Fail, with the list of good names, when `corpus` has no pairing `slug`.
    fn check_slug(corpus: &Path, slug: &str) -> Res<()> {
        let folder = corpus.join("pairings");
        let mut slugs = Vec::new();
        for entry in std::fs::read_dir(&folder).map_err(|e| Self::located(&folder, e))? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "yaml") {
                slugs.extend(path.file_stem().map(|s| s.to_string_lossy().into_owned()));
            }
        }
        slugs.sort();
        if slugs.iter().any(|s| s == slug) {
            return Ok(());
        }
        let problem = if slug.is_empty() {
            "Which hymn?".to_owned()
        } else {
            format!("No hymn named '{slug}'.")
        };
        Err(format!("{problem} Pick one of these:\n  {}", slugs.join("\n  ")).into())
    }

    fn located(path: &Path, e: impl std::fmt::Display) -> Box<dyn std::error::Error> {
        format!("{}: {e}", path.display()).into()
    }
}

/// The lines that need a split: syllables against the phrase's slur groups.
struct SplitReport;

impl SplitReport {
    fn print(hymn: &Hymn) {
        let phrases = &hymn.tune().melody.phrases;
        let refrain = hymn.text().refrain.as_ref().map_or(0, |r| r.lines.len());
        for (s, stanza) in hymn.text().stanzas.iter().enumerate() {
            let mut count = phrases.len();
            if refrain > 0 && count == stanza.lines.len() + refrain {
                count = stanza.lines.len();
            }
            if count == 0 || !stanza.lines.len().is_multiple_of(count) {
                continue;
            }
            for (l, line) in stanza.lines.iter().enumerate() {
                let phrase = &phrases[l % count];
                let groups = usize::from(phrase.lyric_capacity());
                let syllables = line.syllable_count();
                if syllables == groups {
                    continue;
                }
                let notes = phrase
                    .events
                    .iter()
                    .filter(|ev| matches!(ev, Event::Note { .. }))
                    .count();
                let split = hymn
                    .splits()
                    .iter()
                    .any(|sp| sp.stanza == s && sp.line == l);
                println!(
                    "  needs split: stanza {} line {}: {syllables} syllables, {groups} groups, {notes} notes{}",
                    s + 1,
                    l + 1,
                    if split { " (has split)" } else { "" }
                );
            }
        }
    }
}

fn main() -> ExitCode {
    match Review::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The whole job: load, check, pair, engrave and render one hymn.
struct Review;

impl Review {
    fn run() -> Res<()> {
        let o = Opts::parse()?;
        let c = &o.corpus;
        CorpusFile::check_slug(c, &o.slug)?;

        let p_path = c.join("pairings").join(format!("{}.yaml", o.slug));
        let p_src = CorpusFile::read(&p_path)?;
        let record = Yaml::pairing_from_str(&p_src).map_err(|e| CorpusFile::located(&p_path, e))?;
        CorpusFile::canonical(
            &p_path,
            &p_src,
            &Yaml::pairing_to_string(&record)?,
            o.canonicalize,
        )?;

        let t_path = c
            .join("texts")
            .join(format!("{}.yaml", record.text.as_str()));
        let t_src = CorpusFile::read(&t_path)?;
        let text = Yaml::text_from_str(&t_src).map_err(|e| CorpusFile::located(&t_path, e))?;
        CorpusFile::canonical(
            &t_path,
            &t_src,
            &Yaml::text_to_string(&text)?,
            o.canonicalize,
        )?;

        let u_path = c
            .join("tunes")
            .join(format!("{}.yaml", record.tune.as_str()));
        let u_src = CorpusFile::read(&u_path)?;
        let tune = Yaml::tune_from_str(&u_src).map_err(|e| CorpusFile::located(&u_path, e))?;
        CorpusFile::canonical(
            &u_path,
            &u_src,
            &Yaml::tune_to_string(&tune)?,
            o.canonicalize,
        )?;

        let a_path = c
            .join("arrangements")
            .join(record.tune.as_str())
            .join(format!("{}.yaml", record.arrangement.as_str()));
        let a_src = CorpusFile::read(&a_path)?;
        let arr =
            Yaml::arrangement_from_str(&a_src).map_err(|e| CorpusFile::located(&a_path, e))?;
        CorpusFile::canonical(
            &a_path,
            &a_src,
            &Yaml::arrangement_to_string(&arr)?,
            o.canonicalize,
        )?;

        let hymn = Hymn::pair_with_splits(
            record.id.clone(),
            text,
            tune,
            arr,
            record.policy.clone(),
            record.splits.clone(),
        )
        .map_err(|e| format!("pair {}: {e}", o.slug))?;
        let violations = hymn.validate();
        for v in &violations {
            println!("  violation: {v:?}");
        }
        SplitReport::print(&hymn);
        println!("{}: paired, {} violation(s)", o.slug, violations.len());

        let source = Lily::engrave(
            &hymn,
            &EngraveOptions {
                midi: true,
                ..Default::default()
            },
        )?;
        if !o.render {
            return Ok(());
        }
        let lilypond =
            Lilypond::discover().map_err(|e| format!("{e}\nInstall LilyPond >= 2.24."))?;
        let rendered = lilypond.render(
            &source,
            &RenderRequest {
                formats: o.formats,
                out_dir: o.out_dir.clone().into(),
                basename: o.slug.clone(),
                cache: None,
                // Sharp enough to read on a screen; only the PNG uses it.
                resolution_dpi: Some(200),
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
