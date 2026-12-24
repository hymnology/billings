//! The pipeline: run the stages in order over a hymnal's scan.
//!
//! Every result is a file in the work folder, under the scan's hash and the
//! version of the program that made it. A second run reuses what is there, so
//! a stopped run picks up where it left off.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZero;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::IngestError;
use crate::inventory::{Inventory, ScanFacts};
use crate::manifest::HymnalManifest;
use crate::segment::{PageLook, Segment, SegmentOverride, SegmentPlan};
use crate::toolbox::Toolbox;

/// The stages, in the order they run.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stage {
    /// Check that the scan is the one the manifest pins.
    Inventory,
    /// Read the words on every page.
    Ocr,
    /// Find which pages belong to which hymn.
    Segment,
    /// Read the music of every hymn.
    Omr,
}

impl Stage {
    /// Every stage, in order.
    pub const ALL: [Stage; 4] = [Stage::Inventory, Stage::Ocr, Stage::Segment, Stage::Omr];

    /// The stage with this name on the command line.
    pub fn from_name(name: &str) -> Option<Stage> {
        Stage::ALL.into_iter().find(|s| s.to_string() == name)
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stage::Inventory => "inventory",
            Stage::Ocr => "ocr",
            Stage::Segment => "segment",
            Stage::Omr => "omr",
        })
    }
}

/// What one stage did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StageReport {
    /// Which stage.
    pub stage: Stage,
    /// How many items it has a result for.
    pub ok: usize,
    /// How many of those were there from an earlier run.
    pub reused: usize,
    /// One sentence for each item that needs a look.
    pub flagged: Vec<String>,
    /// Why the stage did not run at all.
    pub skipped: Option<String>,
}

impl StageReport {
    fn new(stage: Stage) -> StageReport {
        StageReport {
            stage,
            ok: 0,
            reused: 0,
            flagged: Vec::new(),
            skipped: None,
        }
    }
}

/// What a whole run did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunReport {
    /// One report for each stage that was asked for.
    pub stages: Vec<StageReport>,
    /// The hymns that were found.
    pub plan: SegmentPlan,
    /// The folder with the results.
    pub folder: PathBuf,
}

impl RunReport {
    /// True when every stage ran and nothing needs a look.
    pub fn is_clean(&self) -> bool {
        self.stages
            .iter()
            .all(|s| s.skipped.is_none() && s.flagged.is_empty())
    }
}

/// How to run the pipeline.
#[derive(Clone, Debug)]
pub struct Pipeline {
    /// The outside programs.
    pub tools: Toolbox,
    /// Where results go. Safe to delete; everything in it can be made again.
    pub work: PathBuf,
    /// Only these pages of the scan. `None` means all.
    pub pages: Option<RangeInclusive<u32>>,
    /// The last stage to run.
    pub through: Stage,
}

impl Pipeline {
    /// What Audiveris printed, next to the music it wrote.
    const OMR_LOG: &'static str = "audiveris-output.txt";

    /// Run every stage up to [`Pipeline::through`].
    ///
    /// A missing program skips its stage, and a failure on one page or hymn is
    /// flagged; both leave the other work standing.
    ///
    /// # Errors
    ///
    /// The scan is not the one the manifest pins, or files cannot be read or
    /// written.
    pub fn run(
        &self,
        manifest: &HymnalManifest,
        manifest_dir: &Path,
    ) -> Result<RunReport, IngestError> {
        let inventory = Inventory::take(manifest, manifest_dir)?;
        if let Some(mismatch) = inventory.mismatches.first() {
            return Err(IngestError::ScanMismatch(mismatch.to_string()));
        }
        self.run_on(manifest, manifest_dir, &inventory.facts)
    }

    /// Run the stages after Inventory, on a scan that is known to be right.
    fn run_on(
        &self,
        manifest: &HymnalManifest,
        manifest_dir: &Path,
        facts: &ScanFacts,
    ) -> Result<RunReport, IngestError> {
        let scan = manifest.scan_path(manifest_dir);
        let count = facts.pages;
        let asked = self.pages.clone().unwrap_or(1..=count);
        let pages = *asked.start().max(&1)..=*asked.end().min(&count);
        let folder = self
            .work
            .join(manifest.slug.as_str())
            .join(facts.sha256.get(..12).unwrap_or(&facts.sha256));
        Self::make_dir(&folder)?;

        let mut report = RunReport {
            stages: vec![StageReport {
                ok: 1,
                ..StageReport::new(Stage::Inventory)
            }],
            plan: SegmentPlan::default(),
            folder,
        };
        let mut verses = BTreeSet::new();
        if self.through >= Stage::Ocr {
            let (ocr, words) = self.ocr(&scan, pages.clone(), &report.folder)?;
            report.stages.push(ocr);
            verses = words
                .iter()
                .filter(|(page, words)| PageLook::read(**page, words).is_verses())
                .map(|(page, _)| *page)
                .collect();
            if self.through >= Stage::Segment {
                let overrides = SegmentOverride::load(manifest_dir)?;
                let (segment, plan) = Self::segment(pages, &words, &overrides, &report.folder)?;
                report.stages.push(segment);
                report.plan = plan;
            }
        }
        if self.through >= Stage::Omr {
            let omr = self.omr(&scan, &report.plan.segments, &verses, &report.folder)?;
            report.stages.push(omr);
        }
        Ok(report)
    }

    /// Read every page's words. Also returns them, by page.
    fn ocr(
        &self,
        scan: &Path,
        pages: RangeInclusive<u32>,
        folder: &Path,
    ) -> Result<(StageReport, BTreeMap<u32, String>), IngestError> {
        let mut report = StageReport::new(Stage::Ocr);
        let version = match Toolbox::version(&self.tools.tesseract, "--version") {
            Ok(version) => version,
            Err(e) => {
                report.skipped = Some(e.to_string());
                return Ok((report, BTreeMap::new()));
            }
        };
        let pictures = folder.join("pages");
        let texts = folder.join(format!("ocr-tesseract-{version}"));
        Self::make_dir(&pictures)?;
        Self::make_dir(&texts)?;

        // Pages do not depend on each other. Half the cores, so that the
        // machine stays usable.
        let workers = std::thread::available_parallelism().map_or(1, NonZero::get) / 2;
        let queue = Mutex::new(pages);
        let done = Mutex::new(BTreeMap::new());
        std::thread::scope(|scope| {
            for _ in 0..workers.max(1) {
                scope.spawn(|| {
                    loop {
                        let next = queue.lock().ok().and_then(|mut q| q.next());
                        let Some(page) = next else { break };
                        let result = self.page_words(scan, page, &pictures, &texts);
                        if let Ok(mut done) = done.lock() {
                            done.insert(page, result);
                        }
                    }
                });
            }
        });

        let mut words = BTreeMap::new();
        for (page, result) in done.into_inner().unwrap_or_default() {
            match result {
                Ok((text, reused)) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                    words.insert(page, text);
                }
                Err(e) => report.flagged.push(format!("page {page}: {e}")),
            }
        }
        Ok((report, words))
    }

    fn page_words(
        &self,
        scan: &Path,
        page: u32,
        pictures: &Path,
        texts: &Path,
    ) -> Result<(String, bool), IngestError> {
        let text = texts.join(format!("p{page:04}.txt"));
        let reused = Self::once(&text, |part| {
            let png = pictures.join(format!("p{page:04}.png"));
            Self::once(&png, |part| self.tools.draw_page(scan, page, part))?;
            let words = self.tools.read_words(&png)?;
            std::fs::write(part, words).map_err(|source| Self::io(part, source))
        })?;
        let words = std::fs::read_to_string(&text).map_err(|e| Self::io(&text, e))?;
        Ok((words, reused))
    }

    /// Lay out the hymns, and write the plan in the form of an override file,
    /// so that a wrong entry can be copied, corrected and kept.
    fn segment(
        pages: RangeInclusive<u32>,
        words: &BTreeMap<u32, String>,
        overrides: &[SegmentOverride],
        folder: &Path,
    ) -> Result<(StageReport, SegmentPlan), IngestError> {
        let looks: Vec<PageLook> = pages
            .map(|page| PageLook::read(page, words.get(&page).map_or("", String::as_str)))
            .collect();
        let plan = SegmentPlan::build(&looks, overrides);
        let mut report = StageReport::new(Stage::Segment);
        report.ok = plan.segments.len();
        let guessed = plan
            .segments
            .iter()
            .filter(|s| plan.guessed.contains(&s.number));
        report.flagged = guessed
            .map(|s| {
                format!(
                    "hymn {}: its number was hard to read; check page {}",
                    s.number, s.first
                )
            })
            .chain(
                plan.missing
                    .iter()
                    .map(|n| format!("hymn {n}: no page found; add it to segments.yaml")),
            )
            .collect();
        if plan.segments.is_empty() {
            report.flagged.push("no hymn found on these pages".into());
        }
        let path = folder.join("segments.yaml");
        std::fs::write(&path, plan.to_yaml()?).map_err(|e| Self::io(&path, e))?;
        Ok((report, plan))
    }

    /// Read every hymn's music, one after the other: Audiveris takes gigabytes
    /// of memory. `verses` are the pages where no music is expected.
    fn omr(
        &self,
        scan: &Path,
        segments: &[Segment],
        verses: &BTreeSet<u32>,
        folder: &Path,
    ) -> Result<StageReport, IngestError> {
        let mut report = StageReport::new(Stage::Omr);
        let version = match Toolbox::version(&self.tools.audiveris, "-version") {
            Ok(version) => version,
            Err(e) => {
                report.skipped = Some(e.to_string());
                return Ok(report);
            }
        };
        let results = folder.join(format!("omr-audiveris-{version}"));
        Self::make_dir(&results)?;
        for segment in segments {
            // The pages are in the name: a corrected span is a new result.
            let Segment {
                number,
                first,
                last,
                ..
            } = segment;
            let dir = results.join(format!("{number:03}-p{first:04}-{last:04}"));
            let made = Self::once(&dir, |part| {
                Self::make_dir(part)?;
                let pdf = part.join(format!("{number:03}.pdf"));
                self.tools.take_pages(scan, (*first, *last), part, &pdf)?;
                let log = self.tools.read_music(&pdf, last - first + 1, part)?;
                let path = part.join(Self::OMR_LOG);
                std::fs::write(&path, log).map_err(|e| Self::io(&path, e))
            });
            match made {
                Ok(reused) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                    let parts = Toolbox::music_files(&dir)?.len();
                    if parts > 1 {
                        report
                            .flagged
                            .push(format!("hymn {number}: read as {parts} separate pieces"));
                    }
                    let path = dir.join(Self::OMR_LOG);
                    let log = std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))?;
                    let silent = Toolbox::pages_without_music(&log);
                    let odd = silent
                        .into_iter()
                        .map(|n| first + n.saturating_sub(1))
                        .filter(|page| !verses.contains(page));
                    report.flagged.extend(odd.map(|page| {
                        format!("hymn {number}: Audiveris found no music on page {page}")
                    }));
                    let staves = Toolbox::staves_without_clef(&log);
                    if staves > 0 {
                        report.flagged.push(format!(
                            "hymn {number}: {staves} staves without a readable clef; \
                             their notes are named as if in the treble clef"
                        ));
                    }
                }
                Err(e) => report.flagged.push(format!("hymn {number}: {e}")),
            }
        }
        Ok(report)
    }

    /// Make `path` unless it is there. `make` works on a side path that takes
    /// the real name only at the end, so a stopped run leaves no half result.
    /// Returns whether the result was there already.
    fn once(
        path: &Path,
        make: impl FnOnce(&Path) -> Result<(), IngestError>,
    ) -> Result<bool, IngestError> {
        if path.exists() {
            return Ok(true);
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let part = path.with_file_name(format!("part-{name}"));
        if part.is_dir() {
            std::fs::remove_dir_all(&part).map_err(|e| Self::io(&part, e))?;
        }
        make(&part)?;
        std::fs::rename(&part, path).map_err(|e| Self::io(path, e))?;
        Ok(false)
    }

    fn make_dir(path: &Path) -> Result<(), IngestError> {
        std::fs::create_dir_all(path).map_err(|e| Self::io(path, e))
    }

    fn io(path: &Path, source: std::io::Error) -> IngestError {
        IngestError::Io {
            path: path.to_owned(),
            source,
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::tool::Tool;

    /// A scan folder and stand-in programs, all in a fresh temporary folder.
    ///
    /// The "PDF" is a text file with one line for each page: the words on it. A
    /// page "picture" holds the page's number, so every stand-in can check that
    /// it got what the stage before made.
    struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        const PAGES: &'static str = "Preface\n7 Jesu, hail!\nTo enrich my desolation\n8 Good Christian men, rejoice.\n~~ —| =\n";

        fn new(name: &str) -> Fixture {
            let dir = std::env::temp_dir().join(format!(
                "hymn-ingest-pipeline-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("scan.pdf"), Self::PAGES).unwrap();
            Fixture { dir }
        }

        /// A stand-in: a shell script that first notes that it was called.
        fn tool(&self, name: &'static str, script: &str) -> Tool {
            use std::os::unix::fs::PermissionsExt;
            let program = self.dir.join(name);
            let calls = self.dir.join("calls");
            let text = format!(
                "#!/bin/sh\nset -e\n{script}\necho {name} >> '{}'\n",
                calls.display()
            );
            std::fs::write(&program, text).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            Tool {
                name,
                program,
                install: "write a script",
            }
        }

        fn pipeline(&self, through: Stage) -> Pipeline {
            let scan = self.dir.join("scan.pdf");
            let version = |name: &str, flag: &str, v: &str| {
                format!("if [ \"$1\" = {flag} ]; then echo {name} {v}; exit 0; fi\n")
            };
            Pipeline {
                tools: Toolbox {
                    // -r 300 -gray -png -singlefile -f N -l N scan root
                    pdftoppm: self.tool("pdftoppm", "echo \"$7\" > \"${11}.png\""),
                    // -f A -l B scan pattern
                    pdfseparate: self.tool(
                        "pdfseparate",
                        "for p in $(seq $2 $4); do echo \"$p\" > \"$(dirname \"$6\")/$p.pdf\"; done",
                    ),
                    pdfunite: self.tool(
                        "pdfunite",
                        "for last; do :; done; while [ $# -gt 1 ]; do cat \"$1\"; shift; done > \"$last\"",
                    ),
                    tesseract: self.tool(
                        "tesseract",
                        &(version("tesseract", "--version", "5.5.6")
                            + &format!("sed -n \"$(cat \"$1\")p\" '{}'", scan.display())),
                    ),
                    // ... -output DIR -- PDF
                    audiveris: self.tool(
                        "audiveris",
                        &(version("Audiveris", "-version", "5.11.0")
                            + "cp \"${11}\" \"$9/music.xml\"; echo 'WARN Staff#2 no recognized header clef.'"),
                    ),
                },
                work: self.dir.join("work"),
                pages: None,
                through,
            }
        }

        fn run(&self, pipeline: &Pipeline) -> RunReport {
            let manifest = HymnalManifest::from_yaml(&format!(
                "{{slug: test-book, title: T, year: 1871, publisher: P, pd-basis: pre-1931, \
                 scan: {{origin: o, file: scan.pdf, pages: 5, sha256: {}}}}}",
                "a".repeat(64)
            ))
            .unwrap();
            let facts = ScanFacts {
                sha256: "a".repeat(64),
                pages: 5,
            };
            pipeline.run_on(&manifest, &self.dir, &facts).unwrap()
        }

        /// How often a stand-in did its job, version questions not counted.
        fn calls(&self, name: &str) -> usize {
            std::fs::read_to_string(self.dir.join("calls"))
                .unwrap_or_default()
                .lines()
                .filter(|l| *l == name)
                .count()
        }

        fn read(&self, report: &RunReport, path: &str) -> String {
            std::fs::read_to_string(report.folder.join(path)).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn run_goes_from_scan_to_music_of_each_hymn() {
        let f = Fixture::new("whole");
        let report = f.run(&f.pipeline(Stage::Omr));
        let spans: Vec<_> = report
            .plan
            .segments
            .iter()
            .map(|s| (s.number, s.first, s.last))
            .collect();
        assert_eq!(spans, [(7, 2, 3), (8, 4, 5)]);
        assert_eq!(report.folder, f.dir.join("work/test-book/aaaaaaaaaaaa"));
        // Each hymn's music was read from its own pages, in order.
        for (dir, pages) in [("007-p0002-0003", "2\n3\n"), ("008-p0004-0005", "4\n5\n")] {
            let path = format!("omr-audiveris-5.11.0/{dir}/music.xml");
            assert_eq!(f.read(&report, &path), pages);
        }
        assert!(
            f.read(&report, "segments.yaml")
                .contains("title: Good Christian men, rejoice.")
        );
        let omr = &report.stages[3];
        assert_eq!((omr.stage, omr.ok, omr.reused), (Stage::Omr, 2, 0));
        assert_eq!(omr.flagged.len(), 2, "one clef warning for each hymn");
        assert!(!report.is_clean());
    }

    #[test]
    fn a_second_run_reuses_everything() {
        let f = Fixture::new("twice");
        let first = f.run(&f.pipeline(Stage::Omr));
        let second = f.run(&f.pipeline(Stage::Omr));
        assert_eq!((f.calls("pdftoppm"), f.calls("tesseract")), (5, 5));
        assert_eq!(f.calls("audiveris"), 2);
        assert_eq!(second.plan, first.plan);
        assert_eq!((second.stages[1].ok, second.stages[1].reused), (5, 5));
        assert_eq!((second.stages[3].ok, second.stages[3].reused), (2, 2));
        assert_eq!(second.stages[3].flagged, first.stages[3].flagged);
    }

    #[test]
    fn run_stops_after_the_stage_and_keeps_to_the_pages_it_was_given() {
        let f = Fixture::new("part");
        let mut pipeline = f.pipeline(Stage::Segment);
        pipeline.pages = Some(4..=99);
        let report = f.run(&pipeline);
        assert_eq!(report.stages.len(), 3);
        assert!(report.is_clean());
        assert_eq!((f.calls("pdftoppm"), f.calls("audiveris")), (2, 0));
        assert_eq!(report.plan.segments.len(), 1);
    }

    #[test]
    fn a_missing_program_skips_its_stage_and_says_so() {
        let f = Fixture::new("missing");
        let mut pipeline = f.pipeline(Stage::Omr);
        pipeline.tools.audiveris.program = f.dir.join("not-there");
        let report = f.run(&pipeline);
        assert_eq!(report.stages[1].ok, 5);
        let why = report.stages[3].skipped.as_deref().unwrap();
        assert!(why.contains("audiveris not found"), "{why}");
        assert!(!report.is_clean());
    }

    #[test]
    fn one_bad_hymn_is_flagged_and_tried_again_next_time() {
        let f = Fixture::new("bad");
        let good = f.pipeline(Stage::Omr);
        let mut bad = good.clone();
        bad.tools.audiveris = f.tool(
            "broken",
            "if [ \"$1\" = -version ]; then echo 5.11.0; exit 0; fi\n\
             case \"${11}\" in *008.pdf) echo no staves >&2; exit 1;; esac\n\
             cp \"${11}\" \"$9/music.xml\"",
        );
        let report = f.run(&bad);
        assert_eq!(report.stages[3].ok, 1);
        let flagged = &report.stages[3].flagged;
        assert_eq!(flagged.len(), 1);
        assert!(flagged[0].starts_with("hymn 8:") && flagged[0].contains("no staves"));
        // No half result stays behind under the real name.
        let report = f.run(&good);
        assert_eq!((report.stages[3].ok, report.stages[3].reused), (2, 1));
    }

    #[test]
    fn a_page_without_music_does_not_lose_the_hymn() {
        let f = Fixture::new("verses");
        // As Audiveris does it: one page without staves fails the whole run, but
        // the other pages are saved, and a run on the saved book exports them.
        let script = "if [ \"$1\" = -version ]; then echo 5.11.0; exit 0; fi\n\
             name=$(basename \"${11%.*}\")\n\
             case \"${11}\" in\n\
             *.omr) cp \"${11}\" \"$9/$name.xml\"; exit 0;;\n\
             esac\n\
             head -1 \"${11}\" > \"$9/$name.omr\"\n\
             echo 'WARN Staff#2 no recognized header clef.'\n\
             echo \"INFO | Sheet $name#2 flagged as invalid.\"\n\
             echo 'WARN | Error processing stub: No regularly spaced lines found'\n\
             exit 1";
        let mut pipeline = f.pipeline(Stage::Omr);
        pipeline.tools.audiveris = f.tool("audiveris", script);
        let omr = f.run(&pipeline).stages.remove(3);
        assert_eq!(omr.ok, 2);
        // Page 3 is verses. Page 5 does not look like verses: worth a look.
        let about_pages: Vec<_> = omr.flagged.iter().filter(|x| x.contains("page")).collect();
        assert_eq!(about_pages, ["hymn 8: Audiveris found no music on page 5"]);
        // The first run's warnings are kept.
        assert_eq!(omr.flagged.iter().filter(|x| x.contains("clef")).count(), 2);
    }

    #[test]
    fn a_hymn_without_any_music_says_why() {
        let f = Fixture::new("nothing");
        let mut pipeline = f.pipeline(Stage::Omr);
        pipeline.tools.audiveris = f.tool(
            "audiveris",
            "if [ \"$1\" = -version ]; then echo 5.11.0; exit 0; fi\n\
             echo saved > \"$9/book.omr\"\n\
             echo 'WARN | Error processing stub: No regularly spaced lines found'\n\
             for i in 1 2 3 4 5 6; do echo '  at org.audiveris.Main'; done; exit 1",
        );
        let omr = f.run(&pipeline).stages.remove(3);
        assert_eq!((omr.ok, omr.flagged.len()), (0, 2));
        assert_eq!(
            omr.flagged[0],
            "hymn 7: audiveris failed: Error processing stub: No regularly spaced lines found"
        );
    }

    #[test]
    fn overrides_next_to_the_manifest_are_used() {
        let f = Fixture::new("override");
        let text = "- {number: 7, title: Fixed, first: 1, last: 3}\n";
        std::fs::write(f.dir.join("segments.yaml"), text).unwrap();
        let report = f.run(&f.pipeline(Stage::Segment));
        assert_eq!(report.plan.segments[0].title, "Fixed");
        assert_eq!(report.plan.segments[0].first, 1);
    }

    #[test]
    fn stage_names_are_read_back() {
        for stage in Stage::ALL {
            assert_eq!(Stage::from_name(&stage.to_string()), Some(stage));
        }
        assert_eq!(Stage::from_name("lunch"), None);
    }
}
