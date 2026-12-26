//! `hymn-ingest` command line.
//!
//! ```text
//! hymn-ingest inventory <manifest.yaml>
//! hymn-ingest run <manifest.yaml> [--through <stage>] [--pages <a>-<b>]
//!                 [--reader homr|audiveris] [--work <folder>]
//!                 [--incoming <folder>]
//! hymn-ingest score <manifest.yaml> [--pages <a>-<b>]
//!                 [--reader homr|audiveris] [--work <folder>]
//!                 [--corpus <folder>]
//! hymn-ingest review <manifest.yaml> [--work <folder>] [--corpus <folder>]
//! hymn-ingest promote <book>-<number> [--reviewed-by <name>]
//!                 [--hymnals <folder>] [--incoming <folder>]
//!                 [--corpus <folder>]
//! ```
//!
//! Stages, in order: `inventory`, `ocr`, `segment`, `index`, `omr`, `map`,
//! `emit`, `review`. `run` goes through the last one unless `--through` says otherwise.
//! homr reads the music unless `--reader` says otherwise.
//! Drafts go to `corpus-incoming/`, everything else to `ingest-work/`.
//!
//! `score` reads the same pages and compares the result with the hymns of this
//! book in `corpus/`. It writes no drafts, and it scores what the machine read,
//! not the files in `corpus-incoming/`, which a person may have corrected.
//!
//! `review` makes pages to see and hear the hymns of this book that are in
//! `corpus/` already.
//!
//! `promote` moves a corrected hymn into `corpus/`. Without `--reviewed-by` it
//! only says what is still to do, and writes nothing.
//!
//! Exit codes: 0 all is well; 1 something needs a look (the scan does not match
//! its manifest, a page failed, a program is missing, and every new draft; for
//! `score`, no hymn could be compared or one has no draft; for
//! `promote`, the hymn is not ready); 2 the command could
//! not run (bad arguments, bad manifest, unreadable file).

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hymn_ingest::{
    Golden, HymnalManifest, IngestError, Inventory, MusicReader, Pipeline, Promotion, RunReport,
    Score, Stage, Toolbox,
};
use hymn_kernel::common::Slug;

/// A parsed command line.
#[derive(Debug, PartialEq)]
enum Cli {
    Inventory {
        manifest: PathBuf,
    },
    Run {
        manifest: PathBuf,
        through: Stage,
        reader: MusicReader,
        pages: Option<RangeInclusive<u32>>,
        work: PathBuf,
        incoming: PathBuf,
    },
    Score {
        manifest: PathBuf,
        reader: MusicReader,
        pages: Option<RangeInclusive<u32>>,
        work: PathBuf,
        corpus: PathBuf,
    },
    Review {
        manifest: PathBuf,
        work: PathBuf,
        corpus: PathBuf,
    },
    Promote {
        book: String,
        number: u32,
        reviewed_by: Option<String>,
        hymnals: PathBuf,
        incoming: PathBuf,
        corpus: PathBuf,
    },
}

impl Cli {
    const USAGE: &'static str = "usage: hymn-ingest inventory <manifest.yaml>
       hymn-ingest run <manifest.yaml> [--through <stage>] [--pages <first>-<last>]
                       [--reader homr|audiveris] [--work <folder>]
                       [--incoming <folder>]
       hymn-ingest score <manifest.yaml> [--pages <first>-<last>]
                       [--reader homr|audiveris] [--work <folder>]
                       [--corpus <folder>]
       hymn-ingest review <manifest.yaml> [--work <folder>] [--corpus <folder>]
       hymn-ingest promote <book>-<number> [--reviewed-by <name>]
                       [--hymnals <folder>] [--incoming <folder>]
                       [--corpus <folder>]
stages: inventory ocr segment index omr map emit review";
    /// Where `run` puts its results, below the current folder.
    const WORK: &'static str = "ingest-work";
    /// Where `run` puts the drafts, below the current folder.
    const INCOMING: &'static str = "corpus-incoming";
    /// Where `score` finds the reviewed hymns, below the current folder.
    const CORPUS: &'static str = "corpus";
    /// Where `promote` finds the manifest of the book.
    const HYMNALS: &'static str = "hymnals";

    fn parse(args: &[String]) -> Result<Cli, String> {
        match args {
            [cmd, manifest] if cmd == "inventory" => Ok(Cli::Inventory {
                manifest: PathBuf::from(manifest),
            }),
            [cmd, manifest, options @ ..]
                if ["run", "score"].contains(&cmd.as_str()) && !manifest.starts_with("--") =>
            {
                let is_score = cmd == "score";
                let (mut through, mut pages) = (Stage::Review, None);
                let mut reader = MusicReader::default();
                let mut work = PathBuf::from(Self::WORK);
                let mut incoming = PathBuf::from(Self::INCOMING);
                let mut corpus = PathBuf::from(Self::CORPUS);
                for option in options.chunks(2) {
                    let [name, value] = option else {
                        return Err(Self::USAGE.to_owned());
                    };
                    match name.as_str() {
                        "--through" if !is_score => {
                            through = Stage::from_name(value).ok_or_else(|| {
                                format!("no stage named {value}\n{}", Self::USAGE)
                            })?;
                        }
                        "--pages" => {
                            pages = Some(Self::page_range(value).ok_or_else(|| {
                                format!("--pages wants 22 or 22-25, not {value}\n{}", Self::USAGE)
                            })?);
                        }
                        "--reader" => {
                            reader = MusicReader::from_name(value).ok_or_else(|| {
                                format!("no reader named {value}\n{}", Self::USAGE)
                            })?;
                        }
                        "--work" => work = PathBuf::from(value),
                        "--incoming" if !is_score => incoming = PathBuf::from(value),
                        "--corpus" if is_score => corpus = PathBuf::from(value),
                        _ => return Err(Self::USAGE.to_owned()),
                    }
                }
                if is_score {
                    return Ok(Cli::Score {
                        manifest: PathBuf::from(manifest),
                        reader,
                        pages,
                        work,
                        corpus,
                    });
                }
                Ok(Cli::Run {
                    manifest: PathBuf::from(manifest),
                    through,
                    reader,
                    pages,
                    work,
                    incoming,
                })
            }
            [cmd, manifest, options @ ..] if cmd == "review" && !manifest.starts_with("--") => {
                let mut work = PathBuf::from(Self::WORK);
                let mut corpus = PathBuf::from(Self::CORPUS);
                for option in options.chunks(2) {
                    match option {
                        [name, value] if name == "--work" => work = PathBuf::from(value),
                        [name, value] if name == "--corpus" => corpus = PathBuf::from(value),
                        _ => return Err(Self::USAGE.to_owned()),
                    }
                }
                Ok(Cli::Review {
                    manifest: PathBuf::from(manifest),
                    work,
                    corpus,
                })
            }
            [cmd, id, options @ ..] if cmd == "promote" => Self::parse_promote(id, options),
            _ => Err(Self::USAGE.to_owned()),
        }
    }

    fn parse_promote(id: &str, options: &[String]) -> Result<Cli, String> {
        let hymn = id
            .rsplit_once('-')
            .and_then(|(book, number)| Some((Slug::new(book).ok()?, number.parse().ok()?)));
        let Some((book, number)) = hymn else {
            return Err(format!(
                "promote wants a book and a number, like a-book-014, not {id}\n{}",
                Self::USAGE
            ));
        };
        let mut reviewed_by = None;
        let mut hymnals = PathBuf::from(Self::HYMNALS);
        let mut incoming = PathBuf::from(Self::INCOMING);
        let mut corpus = PathBuf::from(Self::CORPUS);
        for option in options.chunks(2) {
            let [name, value] = option else {
                return Err(Self::USAGE.to_owned());
            };
            match name.as_str() {
                "--reviewed-by" if !value.trim().is_empty() => reviewed_by = Some(value.clone()),
                "--hymnals" => hymnals = PathBuf::from(value),
                "--incoming" => incoming = PathBuf::from(value),
                "--corpus" => corpus = PathBuf::from(value),
                _ => return Err(Self::USAGE.to_owned()),
            }
        }
        Ok(Cli::Promote {
            book: book.as_str().to_owned(),
            number,
            reviewed_by,
            hymnals,
            incoming,
            corpus,
        })
    }

    /// `"22-25"` or `"22"`.
    fn page_range(text: &str) -> Option<RangeInclusive<u32>> {
        let (first, last) = text.split_once('-').unwrap_or((text, text));
        let (first, last) = (first.parse().ok()?, last.parse().ok()?);
        (0 < first && first <= last).then_some(first..=last)
    }

    fn run(self) -> Result<bool, IngestError> {
        match self {
            Cli::Inventory { manifest } => Self::inventory(&manifest),
            Cli::Run {
                manifest,
                through,
                reader,
                pages,
                work,
                incoming,
            } => {
                let pipeline = Pipeline {
                    tools: Toolbox::discover(),
                    reader,
                    work,
                    incoming,
                    pages,
                    through,
                };
                Self::pipeline(&pipeline, &manifest)
            }
            Cli::Score {
                manifest,
                reader,
                pages,
                work,
                corpus,
            } => {
                let pipeline = Pipeline {
                    tools: Toolbox::discover(),
                    reader,
                    work,
                    incoming: PathBuf::new(), // Not used: the run ends at Map.
                    pages,
                    through: Stage::Map,
                };
                Self::score(&pipeline, &manifest, &corpus)
            }
            Cli::Review {
                manifest,
                work,
                corpus,
            } => {
                let pipeline = Pipeline {
                    tools: Toolbox::discover(),
                    reader: MusicReader::default(),
                    work,
                    incoming: PathBuf::new(), // Not used: the run ends at Segment.
                    pages: None,
                    through: Stage::Segment,
                };
                let m = HymnalManifest::load(&manifest)?;
                let dir = manifest.parent().unwrap_or(Path::new("."));
                let report = pipeline.review_finished(&m, dir, &corpus)?;
                Ok(Self::print(&m, &report))
            }
            Cli::Promote {
                book,
                number,
                reviewed_by,
                hymnals,
                incoming,
                corpus,
            } => {
                let manifest = HymnalManifest::load(&hymnals.join(book).join("manifest.yaml"))?;
                let plan = Promotion::plan(&manifest, number, &incoming, &corpus)?;
                Self::promote(&plan, reviewed_by.as_deref())
            }
        }
    }

    fn score(pipeline: &Pipeline, manifest: &Path, corpus: &Path) -> Result<bool, IngestError> {
        let m = HymnalManifest::load(manifest)?;
        let golden = Golden::load(corpus, &m.title)?;
        let dir = manifest.parent().unwrap_or(Path::new("."));
        let report = pipeline.run(&m, dir)?;
        for s in &report.stages {
            if let Some(why) = &s.skipped {
                println!("{}: SKIPPED — {why}", s.stage);
            }
        }
        // With `--pages`, a hymn that is not on them is not a failure.
        let planned = |number| report.plan.segments.iter().any(|s| s.number == number);
        let is_whole_book = pipeline.pages.is_none();
        let score = Score::new(&golden, &report.drafts, |n| is_whole_book || planned(n));
        if score.hymns.is_empty() {
            println!("no hymn of these pages is in {}", corpus.display());
            return Ok(false);
        }
        println!("{} — {} hymns compared\n", m.title, score.hymns.len());
        print!("{score}");
        Ok(score.hymns.iter().all(|h| h.has_draft))
    }

    fn promote(plan: &Promotion, reviewed_by: Option<&str>) -> Result<bool, IngestError> {
        if !plan.problems().is_empty() {
            println!("not ready, nothing written. Still to do:");
            for problem in plan.problems() {
                println!("  - {problem}");
            }
            println!("Correct the draft files, and take what is done out of their check: lists.");
            return Ok(false);
        }
        let Some(reviewed_by) = reviewed_by else {
            println!("ready, nothing written. To put it into the corpus, add --reviewed-by <name>");
            return Ok(true);
        };
        for path in plan.write(reviewed_by, &Promotion::today())? {
            println!("wrote {}", path.display());
        }
        Ok(true)
    }

    fn inventory(manifest: &Path) -> Result<bool, IngestError> {
        let m = HymnalManifest::load(manifest)?;
        let dir = manifest.parent().unwrap_or(Path::new("."));
        let report = Inventory::take(&m, dir)?;
        println!("{} — {} ({})", m.slug.as_str(), m.title, m.year);
        println!("  scan:   {}", m.scan_path(dir).display());
        println!("  pages:  {}", report.facts.pages);
        println!("  sha256: {}", report.facts.sha256);
        for mismatch in &report.mismatches {
            println!("  MISMATCH: {mismatch}");
        }
        if report.is_clean() {
            println!("  ok: scan matches the manifest");
        }
        Ok(report.is_clean())
    }

    fn pipeline(pipeline: &Pipeline, manifest: &Path) -> Result<bool, IngestError> {
        let m = HymnalManifest::load(manifest)?;
        let dir = manifest.parent().unwrap_or(Path::new("."));
        let report = pipeline.run(&m, dir)?;
        Ok(Self::print(&m, &report))
    }

    /// Say what a run did. Returns whether all is well.
    fn print(m: &HymnalManifest, report: &RunReport) -> bool {
        println!("{} — {} ({})", m.slug.as_str(), m.title, m.year);
        for s in &report.stages {
            match &s.skipped {
                Some(why) => println!("  {}: SKIPPED — {why}", s.stage),
                None => println!(
                    "  {}: {} ok ({} from an earlier run), {} to look at",
                    s.stage,
                    s.ok,
                    s.reused,
                    s.flagged.len()
                ),
            }
            for flag in &s.flagged {
                println!("    - {flag}");
            }
        }
        for s in &report.plan.segments {
            println!(
                "  hymn {}: pages {}-{}, {}",
                s.number, s.first, s.last, s.title
            );
        }
        println!("  results: {}", report.folder.display());
        if let Some(page) = &report.review {
            println!("  review:  {}", page.display());
        }
        report.is_clean()
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match Cli::parse(&args) {
        Ok(cli) => cli,
        Err(usage) => {
            eprintln!("{usage}");
            return ExitCode::from(2);
        }
    };
    match cli.run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        fn args(v: &[&str]) -> Vec<String> {
            v.iter().map(|s| s.to_string()).collect()
        }
    }

    #[test]
    fn parses_the_inventory_command() {
        assert!(matches!(
            Cli::parse(&Fixture::args(&["inventory", "m.yaml"])),
            Ok(Cli::Inventory { .. })
        ));
    }

    #[test]
    fn parses_the_run_command() {
        assert_eq!(
            Cli::parse(&Fixture::args(&["run", "m.yaml"])),
            Ok(Cli::Run {
                manifest: "m.yaml".into(),
                through: Stage::Review,
                reader: MusicReader::Homr,
                pages: None,
                work: "ingest-work".into(),
                incoming: "corpus-incoming".into(),
            })
        );
        let all =
            "run m.yaml --pages 22-25 --work w --through segment --incoming i --reader audiveris";
        assert_eq!(
            Cli::parse(&Fixture::args(&all.split(' ').collect::<Vec<_>>())),
            Ok(Cli::Run {
                manifest: "m.yaml".into(),
                through: Stage::Segment,
                reader: MusicReader::Audiveris,
                pages: Some(22..=25),
                work: "w".into(),
                incoming: "i".into(),
            })
        );
    }

    #[test]
    fn parses_the_score_command() {
        assert_eq!(
            Cli::parse(&Fixture::args(&["score", "m.yaml"])),
            Ok(Cli::Score {
                manifest: "m.yaml".into(),
                reader: MusicReader::Homr,
                pages: None,
                work: "ingest-work".into(),
                corpus: "corpus".into(),
            })
        );
        let all = "score m.yaml --pages 8-27 --work w --corpus c --reader Audiveris";
        assert_eq!(
            Cli::parse(&Fixture::args(&all.split(' ').collect::<Vec<_>>())),
            Ok(Cli::Score {
                manifest: "m.yaml".into(),
                reader: MusicReader::Audiveris,
                pages: Some(8..=27),
                work: "w".into(),
                corpus: "c".into(),
            })
        );
    }

    #[test]
    fn parses_the_review_command() {
        assert_eq!(
            Cli::parse(&Fixture::args(&["review", "m.yaml"])),
            Ok(Cli::Review {
                manifest: "m.yaml".into(),
                work: "ingest-work".into(),
                corpus: "corpus".into(),
            })
        );
        assert_eq!(
            Cli::parse(&Fixture::args(&[
                "review", "m.yaml", "--corpus", "c", "--work", "w"
            ])),
            Ok(Cli::Review {
                manifest: "m.yaml".into(),
                work: "w".into(),
                corpus: "c".into(),
            })
        );
        for bad in [
            &["review"][..],
            &["review", "--work", "w"],
            &["review", "m.yaml", "--work"],
            &["review", "m.yaml", "--pages", "3"],
        ] {
            assert!(Cli::parse(&Fixture::args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parses_the_promote_command() {
        assert_eq!(
            Cli::parse(&Fixture::args(&["promote", "a-book-014"])),
            Ok(Cli::Promote {
                book: "a-book".into(),
                number: 14,
                reviewed_by: None,
                hymnals: "hymnals".into(),
                incoming: "corpus-incoming".into(),
                corpus: "corpus".into(),
            })
        );
        let all = "promote a-book-7 --reviewed-by cd --hymnals h --incoming i --corpus c";
        assert_eq!(
            Cli::parse(&Fixture::args(&all.split(' ').collect::<Vec<_>>())),
            Ok(Cli::Promote {
                book: "a-book".into(),
                number: 7,
                reviewed_by: Some("cd".into()),
                hymnals: "h".into(),
                incoming: "i".into(),
                corpus: "c".into(),
            })
        );
    }

    #[test]
    fn refuses_bad_promote_options() {
        for bad in [
            &["promote"][..],
            &["promote", "a-book"],
            &["promote", "014"],
            &["promote", "../a-book-014"],
            &["promote", "a-book-014", "--reviewed-by"],
            &["promote", "a-book-014", "--reviewed-by", " "],
            &["promote", "a-book-014", "--pages", "3"],
        ] {
            assert!(Cli::parse(&Fixture::args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn refuses_bad_run_options() {
        for bad in [
            "run --pages 3",
            "run m.yaml --pages",
            "run m.yaml --pages 0-3",
            "run m.yaml --pages 5-3",
            "run m.yaml --through lunch",
            "run m.yaml --fast yes",
            "run m.yaml --corpus c",
            "run m.yaml --reader homer",
            "score m.yaml --through omr",
            "score m.yaml --incoming i",
        ] {
            let args = Fixture::args(&bad.split(' ').collect::<Vec<_>>());
            assert!(Cli::parse(&args).is_err(), "{bad}");
        }
    }

    #[test]
    fn refuses_anything_else_with_usage() {
        for bad in [&[][..], &["inventory"][..], &["walk", "m.yaml"][..]] {
            assert_eq!(
                Cli::parse(&Fixture::args(bad)).err().as_deref(),
                Some(Cli::USAGE)
            );
        }
    }
}
