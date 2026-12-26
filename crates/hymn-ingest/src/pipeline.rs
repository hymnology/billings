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

use hymn_kernel::import::{ImportedSetting, MusicXml};
use hymn_render::{DiscoverError, Lilypond};

use crate::columns::Columns;
use crate::draft::{Draft, Source};
use crate::error::IngestError;
use crate::index::{BookIndex, Table};
use crate::inventory::{Inventory, ScanFacts};
use crate::manifest::{HymnalManifest, IndexPages};
use crate::picture::Picture;
use crate::review::Review;
use crate::score::Golden;
use crate::segment::{PageLook, Segment, SegmentOverride, SegmentPlan};
use crate::toolbox::{MusicReader, Toolbox};
use crate::verses::Verses;

/// The stages, in the order they run.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stage {
    /// Check that the scan is the one the manifest pins.
    Inventory,
    /// Read the words on every page.
    Ocr,
    /// Find which pages belong to which hymn.
    Segment,
    /// Read the book's own index, when the manifest says where it is.
    Index,
    /// Read the music of every hymn.
    Omr,
    /// Put words and music together as drafts.
    Map,
    /// Write the drafts as corpus files.
    Emit,
    /// Make the pages that show the scan beside the music.
    Review,
}

impl Stage {
    /// Every stage, in order.
    pub const ALL: [Stage; 8] = [
        Stage::Inventory,
        Stage::Ocr,
        Stage::Segment,
        Stage::Index,
        Stage::Omr,
        Stage::Map,
        Stage::Emit,
        Stage::Review,
    ];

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
            Stage::Index => "index",
            Stage::Omr => "omr",
            Stage::Map => "map",
            Stage::Emit => "emit",
            Stage::Review => "review",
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
    /// What the book's own index says. Empty when it was not read.
    pub index: BookIndex,
    /// What Map made of them.
    pub drafts: Vec<Draft>,
    /// The folder with the results.
    pub folder: PathBuf,
    /// The first page to open for the review.
    pub review: Option<PathBuf>,
}

/// What a reading stage gives to the next ones.
struct Reading<T> {
    /// The program, with its version.
    by: String,
    items: BTreeMap<u32, T>,
}

impl<T> Reading<T> {
    fn empty() -> Reading<T> {
        Reading {
            by: String::new(),
            items: BTreeMap::new(),
        }
    }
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
    /// Which of them reads the music.
    pub reader: MusicReader,
    /// Where results go. Safe to delete; everything in it can be made again.
    pub work: PathBuf,
    /// Where the drafts go, one folder for each hymnal. A person corrects them
    /// there, so a file that is there already is never changed.
    pub incoming: PathBuf,
    /// Only these pages of the scan. `None` means all.
    pub pages: Option<RangeInclusive<u32>>,
    /// The last stage to run.
    pub through: Stage,
}

impl Pipeline {
    /// The file with what the music reader printed, next to the music it wrote.
    fn omr_log(reader: MusicReader) -> String {
        format!("{}-output.txt", reader.name().to_lowercase())
    }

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
            index: BookIndex::default(),
            drafts: Vec::new(),
            folder,
            review: None,
        };
        let mut words = Reading::empty();
        let mut verses = BTreeSet::new();
        if self.through >= Stage::Ocr {
            let (ocr, found) = self.ocr(&scan, pages.clone(), &report.folder)?;
            words = found;
            report.stages.push(ocr);
            verses = words
                .items
                .iter()
                .filter(|(page, words)| PageLook::read(**page, words).is_verses())
                .map(|(page, _)| *page)
                .collect();
            if self.through >= Stage::Segment {
                let overrides = SegmentOverride::load(manifest_dir)?;
                let (segment, plan) =
                    Self::segment(pages, &words.items, &overrides, &report.folder)?;
                report.stages.push(segment);
                report.plan = plan;
            }
        }
        if let Some(pages) = manifest.index.filter(|_| self.through >= Stage::Index) {
            let corrections = BookIndex::corrections(manifest_dir)?;
            let (stage, mut index) = self.index(&scan, pages, &report.folder)?;
            index.correct(corrections);
            index.check(&report.plan.segments);
            report
                .stages
                .push(Self::index_report(stage, &index, &report.folder)?);
            report.index = index;
        }
        if self.through >= Stage::Omr {
            let (omr, music) = self.omr(&scan, &report.plan.segments, &verses, &report.folder)?;
            report.stages.push(omr);
            if self.through >= Stage::Map {
                let source = Source {
                    hymnal: manifest.slug.as_str().to_owned(),
                    scan_sha256: facts.sha256.clone(),
                    words_by: words.by.clone(),
                    music_by: music.by.clone(),
                };
                let (map, mut drafts) =
                    self.map(manifest, &source, &report.plan.segments, &words, &music);
                for draft in &mut drafts {
                    if let Some(entry) = report.index.entries.get(&draft.segment.number) {
                        draft.name_from(entry);
                    }
                }
                report.stages.push(map);
                if self.through >= Stage::Emit {
                    let folder = self.incoming.join(manifest.slug.as_str());
                    report.stages.push(Self::emit(&drafts, &folder));
                }
                if self.through >= Stage::Review {
                    let (review, index) = self.review(manifest, &drafts, &report.folder)?;
                    report.stages.push(review);
                    report.review = index;
                }
                report.drafts = drafts;
            }
        }
        Ok(report)
    }

    /// Read every page's words. Also returns them, by page.
    fn ocr(
        &self,
        scan: &Path,
        pages: RangeInclusive<u32>,
        folder: &Path,
    ) -> Result<(StageReport, Reading<String>), IngestError> {
        let mut report = StageReport::new(Stage::Ocr);
        let version = match Toolbox::version(&self.tools.tesseract, "--version") {
            Ok(version) => version,
            Err(e) => {
                report.skipped = Some(e.to_string());
                return Ok((report, Reading::empty()));
            }
        };
        let pictures = folder.join("pages");
        let texts = folder.join(format!("ocr-tesseract-{version}"));
        Self::make_dir(&pictures)?;
        Self::make_dir(&texts)?;

        // Pages do not depend on each other.
        let results = Self::side_by_side(pages, |page| {
            (page, self.page_words(scan, page, &pictures, &texts))
        });
        let mut words = BTreeMap::new();
        for (page, result) in results {
            match result {
                Ok((text, reused)) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                    words.insert(page, text);
                }
                Err(e) => report.flagged.push(format!("page {page}: {e}")),
            }
        }
        let by = format!("tesseract {version}");
        Ok((report, Reading { by, items: words }))
    }

    /// Do independent jobs at the same time, on half the cores, so that the
    /// machine stays usable. The results are in the order of the jobs.
    fn side_by_side<J: Send, R: Send>(
        jobs: impl IntoIterator<Item = J, IntoIter: Send>,
        work: impl Fn(J) -> R + Sync,
    ) -> Vec<R> {
        let workers = std::thread::available_parallelism().map_or(1, NonZero::get) / 2;
        let queue = Mutex::new(jobs.into_iter().enumerate());
        let done = Mutex::new(BTreeMap::new());
        std::thread::scope(|scope| {
            for _ in 0..workers.max(1) {
                scope.spawn(|| {
                    loop {
                        let next = queue.lock().ok().and_then(|mut q| q.next());
                        let Some((i, job)) = next else { break };
                        let result = work(job);
                        if let Ok(mut done) = done.lock() {
                            done.insert(i, result);
                        }
                    }
                });
            }
        });
        done.into_inner()
            .unwrap_or_default()
            .into_values()
            .collect()
    }

    fn page_words(
        &self,
        scan: &Path,
        page: u32,
        pictures: &Path,
        texts: &Path,
    ) -> Result<(String, bool), IngestError> {
        let table = texts.join(format!("p{page:04}.tsv"));
        let reused = Self::once(&table, |part| {
            let png = pictures.join(format!("p{page:04}.png"));
            Self::once(&png, |part| self.tools.draw_page(scan, page, part))?;
            Self::write(part, &self.tools.read_places(&png)?)
        })?;
        let words = std::fs::read_to_string(&table).map_err(|e| Self::io(&table, e))?;
        Ok((Columns::text(&words), reused))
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

    /// Read the pages of the index. They are always read, whatever pages the run
    /// was asked for, because the index speaks of every hymn.
    fn index(
        &self,
        scan: &Path,
        pages: IndexPages,
        folder: &Path,
    ) -> Result<(StageReport, BookIndex), IngestError> {
        let mut report = StageReport::new(Stage::Index);
        let version = match Toolbox::version(&self.tools.tesseract, "--version") {
            Ok(version) => version,
            Err(e) => {
                report.skipped = Some(e.to_string());
                return Ok((report, BookIndex::default()));
            }
        };
        let folder = folder.join(format!("index-tesseract-{version}"));
        Self::make_dir(&folder)?;
        let results = Self::side_by_side(pages.first..=pages.last, |page| {
            (page, self.index_page(scan, page, pages, &folder))
        });
        let mut tables = Vec::new();
        for (page, result) in results {
            match result {
                Ok((table, reused)) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                    tables.push(table);
                }
                Err(e) => report.flagged.push(format!("page {page}: {e}")),
            }
        }
        Ok((report, BookIndex::read(&tables)))
    }

    /// Turn one page of the index and read each column of its table alone. The
    /// pictures and tesseract's tables stay in a folder for a later look.
    fn index_page(
        &self,
        scan: &Path,
        page: u32,
        pages: IndexPages,
        folder: &Path,
    ) -> Result<((Table, [String; 5]), bool), IngestError> {
        let dir = folder.join(format!("p{page:04}"));
        let reused = Self::once(&dir, |part| {
            Self::make_dir(part)?;
            let drawn = part.join("drawn.pgm");
            self.tools.draw_index_page(scan, page, &drawn)?;
            let upright = Picture::load(&drawn)?.turned(pages.turn);
            std::fs::remove_file(&drawn).map_err(|e| Self::io(&drawn, e))?;
            let whole = part.join("page.pgm");
            upright.save(&whole)?;
            let places = self.tools.read_places(&whole)?;
            Self::write(&part.join("page.tsv"), &places)?;
            let table = Self::index_table(&upright, &places)?;
            let clean = upright.without_tall_shapes(Table::TALLEST_LETTER);
            for (i, (from, to)) in table.columns.into_iter().enumerate() {
                let picture = part.join(format!("column-{}.pgm", i + 1));
                clean.strip(from, to).save(&picture)?;
                let places = self.tools.read_places(&picture)?;
                Self::write(&picture.with_extension("tsv"), &places)?;
            }
            Ok(())
        })?;
        let read = |name: &str| {
            let path = dir.join(name);
            std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))
        };
        let table = Self::index_table(&Picture::load(&dir.join("page.pgm"))?, &read("page.tsv")?)?;
        let mut columns: [String; 5] = Default::default();
        for (i, column) in columns.iter_mut().enumerate() {
            *column = read(&format!("column-{}.tsv", i + 1))?;
        }
        Ok(((table, columns), reused))
    }

    fn index_table(page: &Picture, places: &str) -> Result<Table, IngestError> {
        Table::find(page, places).ok_or_else(|| IngestError::ToolFailed {
            tool: "tesseract",
            detail: "no table with the headings No., First Line, Source, Air, Page".into(),
        })
    }

    /// Say what needs a look, and write the index in the form of a correction
    /// file, so that a wrong entry can be copied, corrected and kept.
    fn index_report(
        mut report: StageReport,
        index: &BookIndex,
        folder: &Path,
    ) -> Result<StageReport, IngestError> {
        for (number, notes) in &index.notes {
            report
                .flagged
                .extend(notes.iter().map(|note| format!("hymn {number}: {note}")));
        }
        report.flagged.extend(index.lost.iter().cloned());
        Self::write(&folder.join("index.yaml"), &index.to_yaml()?)?;
        Ok(report)
    }

    fn write(path: &Path, text: &str) -> Result<(), IngestError> {
        std::fs::write(path, text).map_err(|e| Self::io(path, e))
    }

    /// Read every hymn's music, one after the other: homr uses all cores, and
    /// Audiveris takes gigabytes of memory. `verses` are the pages where no music is expected. Also returns
    /// the folder with the music of each hymn, by number.
    fn omr(
        &self,
        scan: &Path,
        segments: &[Segment],
        verses: &BTreeSet<u32>,
        folder: &Path,
    ) -> Result<(StageReport, Reading<PathBuf>), IngestError> {
        let mut report = StageReport::new(Stage::Omr);
        let version = match self.tools.music_version(self.reader) {
            Ok(version) => version,
            Err(e) => {
                report.skipped = Some(e.to_string());
                return Ok((report, Reading::empty()));
            }
        };
        let mut dirs = BTreeMap::new();
        let name = self.reader.name();
        let results = folder.join(format!("omr-{}-{version}", name.to_lowercase()));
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
                let log = match self.reader {
                    MusicReader::Homr => self.read_pages(*first..=*last, folder, part)?,
                    MusicReader::Audiveris => {
                        let pdf = part.join(format!("{number:03}.pdf"));
                        self.tools.take_pages(scan, (*first, *last), part, &pdf)?;
                        self.tools.read_music(&pdf, last - first + 1, part)?
                    }
                };
                let path = part.join(Self::omr_log(self.reader));
                std::fs::write(&path, log).map_err(|e| Self::io(&path, e))
            });
            match made {
                Ok(reused) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                    let silent = match self.reader {
                        MusicReader::Homr => (*first..=*last)
                            .filter(|page| !Self::page_music(&dir, *page).is_file())
                            .collect(),
                        MusicReader::Audiveris => {
                            let parts = Toolbox::music_files(&dir)?.len();
                            if parts > 1 {
                                report.flagged.push(format!(
                                    "hymn {number}: read as {parts} separate pieces"
                                ));
                            }
                            let path = dir.join(Self::omr_log(self.reader));
                            let log =
                                std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))?;
                            let silent = Toolbox::pages_without_music(&log).into_iter();
                            silent
                                .map(|n| first + n.saturating_sub(1))
                                .collect::<Vec<_>>()
                        }
                    };
                    let odd = silent.into_iter().filter(|page| !verses.contains(page));
                    report.flagged.extend(odd.map(|page| {
                        format!("hymn {number}: {name} found no music on page {page}")
                    }));
                    dirs.insert(*number, dir);
                }
                Err(e) => report.flagged.push(format!("hymn {number}: {e}")),
            }
        }
        let by = format!("{name} {version}");
        Ok((report, Reading { by, items: dirs }))
    }

    /// Read the pictures of a hymn's pages with homr into the folder `part`.
    /// Returns what it printed.
    fn read_pages(
        &self,
        pages: RangeInclusive<u32>,
        folder: &Path,
        part: &Path,
    ) -> Result<String, IngestError> {
        let mut logs = String::new();
        let mut has_music = false;
        for page in pages {
            // homr writes beside the picture, so it gets a copy.
            let picture = folder.join("pages").join(format!("p{page:04}.png"));
            let copy = Self::page_music(part, page).with_extension("png");
            std::fs::copy(&picture, &copy).map_err(|e| Self::io(&picture, e))?;
            let (log, found) = self.tools.read_page_music(&copy)?;
            std::fs::remove_file(&copy).map_err(|e| Self::io(&copy, e))?;
            logs += &format!("== page {page}\n{log}\n");
            has_music |= found;
        }
        if has_music {
            Ok(logs)
        } else {
            Err(IngestError::BadMusic("homr found none on its pages".into()))
        }
    }

    /// Where homr's music of a page is.
    fn page_music(dir: &Path, page: u32) -> PathBuf {
        dir.join(format!("p{page:04}.musicxml"))
    }

    /// Make a draft of every hymn whose music was read.
    fn map(
        &self,
        manifest: &HymnalManifest,
        source: &Source,
        segments: &[Segment],
        words: &Reading<String>,
        music: &Reading<PathBuf>,
    ) -> (StageReport, Vec<Draft>) {
        let mut report = StageReport::new(Stage::Map);
        let mut drafts = Vec::new();
        for segment in segments {
            let number = segment.number;
            let Some(dir) = music.items.get(&number) else {
                continue; // Flagged by the stage before.
            };
            let pages: Vec<&str> = (segment.first..=segment.last)
                .map(|page| words.items.get(&page).map_or("", String::as_str))
                .collect();
            let draft = self.read_setting(dir, segment).and_then(|setting| {
                Draft::new(manifest, source, segment, setting, Verses::read(&pages))
            });
            match draft {
                Ok(draft) => {
                    report.ok += 1;
                    let alpha = if draft.is_alpha { "ALPHA, " } else { "" };
                    let checks = draft.checks();
                    report
                        .flagged
                        .push(format!("hymn {number}: {alpha}{checks} things to check"));
                    drafts.push(draft);
                }
                Err(e) => report.flagged.push(format!("hymn {number}: {e}")),
            }
        }
        (report, drafts)
    }

    /// The music in a folder that Omr made: all of homr's pages, or the first
    /// piece of Audiveris with the clefs that it did not find.
    fn read_setting(&self, dir: &Path, segment: &Segment) -> Result<ImportedSetting, IngestError> {
        let bad = |e: hymn_kernel::import::ImportError| IngestError::BadMusic(e.to_string());
        if self.reader == MusicReader::Homr {
            let mut pages = Vec::new();
            for (number, page) in (1..).zip(segment.first..=segment.last) {
                let path = Self::page_music(dir, page);
                if path.is_file() {
                    let xml = std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))?;
                    pages.push((number, xml));
                }
            }
            let pages: Vec<_> = pages.iter().map(|(n, xml)| (*n, xml.as_str())).collect();
            return MusicXml::setting_from_pages(&pages).map_err(bad);
        }
        let files = Toolbox::music_files(dir)?;
        let Some(file) = files.first() else {
            return Err(IngestError::BadMusic("there is no MusicXML file".into()));
        };
        let xml = std::fs::read_to_string(file).map_err(|e| Self::io(file, e))?;
        let path = dir.join(Self::omr_log(self.reader));
        let log = std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))?;
        MusicXml::setting_with_missing_clefs(&xml, &Toolbox::missing_clefs(&log)).map_err(bad)
    }

    /// Write the drafts below `folder`. A file that is there already may hold a
    /// person's corrections, so it stays as it is.
    fn emit(drafts: &[Draft], folder: &Path) -> StageReport {
        let mut report = StageReport::new(Stage::Emit);
        for draft in drafts {
            let number = draft.segment.number;
            match Self::emit_one(draft, folder) {
                Ok((reused, kept)) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                    report.flagged.extend(kept.into_iter().map(|path| {
                        format!(
                            "hymn {number}: {} is different from the new draft and was kept; \
                             delete it to get the new one",
                            path.display()
                        )
                    }));
                }
                Err(e) => report.flagged.push(format!("hymn {number}: {e}")),
            }
        }
        report
    }

    /// Returns whether all files were there, and those that differ.
    fn emit_one(draft: &Draft, folder: &Path) -> Result<(bool, Vec<PathBuf>), IngestError> {
        let mut reused = true;
        let mut kept = Vec::new();
        for (path, yaml) in draft.files()? {
            let path = folder.join(path);
            if path.exists() {
                let old = std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))?;
                if old != yaml {
                    kept.push(path);
                }
                continue;
            }
            reused = false;
            if let Some(dir) = path.parent() {
                Self::make_dir(dir)?;
            }
            Self::once(&path, |part| {
                std::fs::write(part, &yaml).map_err(|e| Self::io(part, e))
            })?;
        }
        Ok((reused, kept))
    }

    /// Make the review page of every draft, and the list of them.
    fn review(
        &self,
        manifest: &HymnalManifest,
        drafts: &[Draft],
        folder: &Path,
    ) -> Result<(StageReport, Option<PathBuf>), IngestError> {
        let mut report = StageReport::new(Stage::Review);
        let lilypond = match self.lilypond() {
            Ok(lilypond) => lilypond,
            Err(why) => {
                report.skipped = Some(why);
                return Ok((report, None));
            }
        };
        let review = Review {
            lilypond: &lilypond,
            folder: folder.join("review"),
            scans: "../pages".to_owned(),
        };
        Self::make_dir(&review.folder)?;
        let results = Self::side_by_side(drafts, |d| (d.segment.number, review.write(d)));
        Self::count_pages(&mut report, results);
        let index = review.write_index(&manifest.title)?;
        Ok((report, Some(index)))
    }

    /// Make the review pages of the hymns of this book that are in `corpus`
    /// already. The run must go through Segment, which finds their pages.
    ///
    /// # Errors
    ///
    /// The scan is not the one the manifest pins, the corpus is not valid, or
    /// files cannot be read or written.
    pub fn review_finished(
        &self,
        manifest: &HymnalManifest,
        manifest_dir: &Path,
        corpus: &Path,
    ) -> Result<RunReport, IngestError> {
        let hymns = Golden::hymns(corpus, &manifest.title)?;
        let mut run = self.run(manifest, manifest_dir)?;
        let mut report = StageReport::new(Stage::Review);
        let lilypond = match self.lilypond() {
            Ok(lilypond) => lilypond,
            Err(why) => {
                report.skipped = Some(why);
                run.stages.push(report);
                return Ok(run);
            }
        };
        let review = Review {
            lilypond: &lilypond,
            folder: run.folder.join("review-corpus"),
            scans: "../pages".to_owned(),
        };
        Self::make_dir(&review.folder)?;
        let numbers: BTreeSet<u32> = hymns.iter().map(|(number, _)| *number).collect();
        run.plan.segments.retain(|s| numbers.contains(&s.number));
        let segments = &run.plan.segments;
        let results = Self::side_by_side(hymns, |(number, hymn)| {
            let segment = segments.iter().find(|s| s.number == number);
            let result = match segment {
                Some(segment) => review.write_finished(segment, &hymn, &self.tools),
                None => Err(IngestError::BadDraft("its pages were not found".to_owned())),
            };
            (number, result)
        });
        Self::count_pages(&mut report, results);
        run.review = Some(review.write_index(&manifest.title)?);
        run.stages.push(report);
        Ok(run)
    }

    fn count_pages(report: &mut StageReport, results: Vec<(u32, Result<bool, IngestError>)>) {
        for (number, result) in results {
            match result {
                Ok(reused) => {
                    report.ok += 1;
                    report.reused += usize::from(reused);
                }
                Err(e) => report.flagged.push(format!("hymn {number}: {e}")),
            }
        }
    }

    /// LilyPond, or why it cannot be used.
    fn lilypond(&self) -> Result<Lilypond, String> {
        let tool = &self.tools.lilypond;
        Lilypond::at(&tool.program).map_err(|e| match e {
            DiscoverError::NotFound { .. } => IngestError::ToolMissing {
                tool: tool.name,
                install: tool.install,
            }
            .to_string(),
            other => other.to_string(),
        })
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
    use crate::draft::tests::Fixture as DraftFixture;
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

        /// Shell script: the line of the scan that the picture `$1` names, as
        /// tesseract's table.
        fn table_of_line(scan: &str) -> String {
            format!(
                "sed -n \"$(cat \"$1\")p\" '{scan}' | awk '{{ for (i = 1; i <= NF; i++) \
                 printf \"5\\t1\\t1\\t1\\t1\\t%d\\t%d\\t1\\t10\\t10\\t90\\t%s\\n\", i, i * 20, $i }}'"
            )
        }

        /// A stand-in for homr, installed the way Python programs are.
        fn homr(&self, script: &str) -> Tool {
            let info = "lib/python3.12/site-packages/homr-1.0.0.dist-info";
            std::fs::create_dir_all(self.dir.join(info)).unwrap();
            std::fs::create_dir_all(self.dir.join("bin")).unwrap();
            Tool {
                name: "homr",
                ..self.tool("bin/homr", script)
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
                            + &Self::table_of_line(&scan.display().to_string())),
                    ),
                    // --no-title PICTURE
                    homr: self.homr("exit 1"),
                    // ... -output DIR -- PDF
                    audiveris: self.tool(
                        "audiveris",
                        &(version("Audiveris", "-version", "5.11.0")
                            + "cp \"${11}\" \"$9/music.xml\"; echo 'WARN Staff#2 no recognized header clef.'"),
                    ),
                    // -dno-point-and-click --formats=svg -o BASE INPUT
                    lilypond: self.tool(
                        "lilypond",
                        &(version("GNU LilyPond", "--version", "2.24.4")
                            + "echo '<svg/>' > \"$4.svg\""),
                    ),
                },
                reader: MusicReader::Audiveris,
                work: self.dir.join("work"),
                incoming: self.dir.join("incoming"),
                pages: None,
                through,
            }
        }

        fn run(&self, pipeline: &Pipeline) -> RunReport {
            self.run_with(pipeline, "")
        }

        /// Run with one more field in the manifest.
        fn run_with(&self, pipeline: &Pipeline, field: &str) -> RunReport {
            let manifest = HymnalManifest::from_yaml(&format!(
                "{{slug: test-book, title: T, year: 1871, publisher: P, pd-basis: pre-1931, \
                 scan: {{origin: o, file: scan.pdf, pages: 5, sha256: {}}}, {field}}}",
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
        assert!(report.is_clean());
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
        // The first run's warnings are kept: Map needs them.
        let log = f
            .dir
            .join("work/test-book/aaaaaaaaaaaa/omr-audiveris-5.11.0/007-p0002-0003");
        let log = log.join(Pipeline::omr_log(MusicReader::Audiveris));
        let log = std::fs::read_to_string(log).unwrap();
        assert_eq!(Toolbox::missing_clefs(&log).len(), 1);
    }

    #[test]
    fn homr_reads_a_hymn_page_by_page() {
        let f = Fixture::new("homr");
        std::fs::write(f.dir.join("any.xml"), DraftFixture::XML).unwrap();
        let mut pipeline = f.pipeline(Stage::Map);
        pipeline.reader = MusicReader::Homr;
        // A page picture holds the page's number. Pages 2 and 5 do
        // not look like verses, so they are worth a look.
        pipeline.tools.homr = f.homr(&format!(
            "case $(cat \"$2\") in 2|5) echo 'No staffs found on any page' >&2; exit 2;; esac\n\
             cp '{}' \"${{2%.png}}.musicxml\"",
            f.dir.join("any.xml").display()
        ));
        let report = f.run(&pipeline);
        let omr = &report.stages[3];
        assert_eq!((omr.ok, omr.reused), (2, 0));
        let flags = [
            "hymn 7: homr found no music on page 2",
            "hymn 8: homr found no music on page 5",
        ];
        assert_eq!(omr.flagged, flags);
        let folder = report.folder.join("omr-homr-1.0.0/008-p0004-0005");
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, ["homr-output.txt", "p0004.musicxml"]);
        // The draft knows that its music stands on the hymn's second page.
        assert_eq!(report.drafts.len(), 2);
        assert_eq!(report.drafts[0].systems[0].page, 2);
        let files = report.drafts[1].files().unwrap();
        assert!(files[1].1.contains("read-by: homr 1.0.0\n"));

        assert!(!report.stages[4].flagged[0].contains("ALPHA"));

        assert_eq!(f.run(&pipeline).stages[3].reused, 2);
        // The other reader has its own results.
        pipeline.reader = MusicReader::Audiveris;
        assert_eq!(f.run(&pipeline).stages[3].reused, 0);
    }

    #[test]
    fn a_hymn_with_a_piano_is_marked_alpha() {
        let f = Fixture::new("alpha");
        std::fs::write(f.dir.join("any.xml"), DraftFixture::xml_with_piano()).unwrap();
        let mut pipeline = f.pipeline(Stage::Map);
        pipeline.reader = MusicReader::Homr;
        pipeline.tools.homr = f.homr(&format!(
            "cp '{}' \"${{2%.png}}.musicxml\"",
            f.dir.join("any.xml").display()
        ));
        let report = f.run(&pipeline);
        assert!(report.drafts.iter().all(|draft| draft.is_alpha));
        let flagged = &report.stages[4].flagged;
        assert!(flagged[0].starts_with("hymn 7: ALPHA, "), "{flagged:?}");
    }

    #[test]
    fn homr_that_fails_or_finds_nothing_says_why() {
        let f = Fixture::new("homr-bad");
        let mut pipeline = f.pipeline(Stage::Omr);
        pipeline.reader = MusicReader::Homr;
        pipeline.tools.homr = f.homr(
            "case $(cat \"$2\") in 2|3) echo 'No staffs found on any page'; exit 2;; esac\n\
             echo out of memory >&2; exit 1",
        );
        let omr = f.run(&pipeline).stages.remove(3);
        assert_eq!((omr.ok, omr.flagged.len()), (0, 2));
        assert!(
            omr.flagged[0].contains("homr found none on its pages"),
            "{omr:?}"
        );
        assert!(omr.flagged[1].contains("out of memory"), "{omr:?}");
        // Installed, but without a version: no folder to put results in.
        std::fs::remove_dir_all(f.dir.join("lib")).unwrap();
        let omr = f.run(&pipeline).stages.remove(3);
        assert!(omr.skipped.unwrap().contains("no version found"));
        pipeline.tools.homr.program = f.dir.join("not-there");
        let omr = f.run(&pipeline).stages.remove(3);
        assert!(omr.skipped.unwrap().contains("homr not found"));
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

    impl Fixture {
        /// Every stage, with a stand-in that reads the same music on every page.
        fn whole(&self) -> Pipeline {
            let mut pipeline = self.pipeline(Stage::Review);
            std::fs::write(self.dir.join("any.xml"), DraftFixture::XML).unwrap();
            pipeline.tools.audiveris = self.tool(
                "audiveris",
                &format!(
                    "if [ \"$1\" = -version ]; then echo 5.11.0; exit 0; fi\n\
                     cp '{}' \"$9/music.xml\"; echo 'WARN Staff#1 no recognized header clef.'",
                    self.dir.join("any.xml").display()
                ),
            );
            pipeline
        }

        fn draft_path(&self) -> PathBuf {
            self.dir.join("incoming/test-book/tunes/test-book-007.yaml")
        }
    }

    #[test]
    fn run_ends_with_drafts_and_review_pages() {
        let f = Fixture::new("drafts");
        let report = f.run(&f.whole());
        let stages: Vec<_> = report.stages.iter().map(|s| (s.stage, s.ok)).collect();
        assert_eq!(
            stages[4..],
            [(Stage::Map, 2), (Stage::Emit, 2), (Stage::Review, 2)]
        );
        let numbers: Vec<_> = report.drafts.iter().map(|d| d.segment.number).collect();
        assert_eq!(numbers, [7, 8]);
        // A draft always needs a person.
        assert_eq!(report.stages[4].flagged.len(), 2);
        assert!(report.stages[4].flagged[0].starts_with("hymn 7: "));
        assert!(report.stages[5].flagged.is_empty() && report.stages[6].flagged.is_empty());
        let draft = std::fs::read_to_string(f.draft_path()).unwrap();
        assert!(draft.contains("read-by: Audiveris 5.11.0\n"), "{draft}");
        assert!(draft.contains("scan-pages: 2-3\n"), "{draft}");
        // The clef warning went from the program's output into the draft.
        assert!(draft.contains("clef of staff 1 not clear"), "{draft}");
        let index = report.review.clone().unwrap();
        assert!(index.ends_with("review/index.html"));
        assert!(
            f.read(&report, "review/007.html")
                .contains("../pages/p0002.png")
        );
        assert!(f.read(&report, "review/index.html").contains("008.html"));
    }

    #[test]
    fn a_draft_that_a_person_changed_is_never_overwritten() {
        let f = Fixture::new("kept");
        f.run(&f.whole());
        std::fs::write(f.draft_path(), "corrected by hand\n").unwrap();
        let report = f.run(&f.whole());
        let emit = &report.stages[5];
        assert_eq!((emit.ok, emit.reused), (2, 2));
        assert_eq!(emit.flagged.len(), 1);
        assert!(emit.flagged[0].contains("test-book-007.yaml is different"));
        let kept = std::fs::read_to_string(f.draft_path()).unwrap();
        assert_eq!(kept, "corrected by hand\n");
        // Deleting it is the way to get a new one.
        std::fs::remove_file(f.draft_path()).unwrap();
        assert!(f.run(&f.whole()).stages[5].flagged.is_empty());
        assert!(f.draft_path().exists());
    }

    #[test]
    fn unusable_music_and_a_missing_lilypond_stop_only_their_own_work() {
        let f = Fixture::new("unusable");
        // The stand-in's "music" is no MusicXML.
        let mut pipeline = f.pipeline(Stage::Review);
        pipeline.tools.lilypond.program = f.dir.join("not-there");
        let report = f.run(&pipeline);
        let map = &report.stages[4];
        assert_eq!((map.ok, map.flagged.len()), (0, 2));
        assert!(
            map.flagged[0].contains("the music is not usable"),
            "{map:?}"
        );
        let why = report.stages[6].skipped.as_deref().unwrap();
        assert!(why.contains("lilypond not found"), "{why}");
        assert_eq!(report.review, None);
        assert!(!f.dir.join("incoming").exists());
    }

    impl Fixture {
        /// An index page of two hymns, printed sideways, and stand-ins that read it.
        fn with_index(&self) -> Pipeline {
            let f = self;
            use crate::index::tests::Fixture as IndexFixture;
            // Upright: 500 dots wide, with a line after each of the first 4 columns.
            let upright: Vec<Vec<u8>> = (0..90)
                .map(|_| {
                    let dot = |x: usize| {
                        if x > 0 && x.is_multiple_of(100) {
                            0
                        } else {
                            255
                        }
                    };
                    (0..500).map(dot).collect()
                })
                .collect();
            // It is turned to the left, so the run must turn it to the right.
            let mut pgm = b"P5\n90 500\n255\n".to_vec();
            for x in (0..500).rev() {
                pgm.extend(upright.iter().map(|row| row[x]));
            }
            std::fs::write(f.dir.join("sideways.pgm"), pgm).unwrap();
            let heads: &[(usize, &str)] = &[
                (30, "No."),
                (130, "First"),
                (210, "Source"),
                (330, "AIR."),
                (430, "PAGE"),
            ];
            let tables = [
                ("page", IndexFixture::tsv(&[(10, heads)])),
                (
                    "column-1",
                    IndexFixture::tsv(&[(100, &[(5, "VII.")]), (200, &[(5, "VIII.")])]),
                ),
                (
                    "column-2",
                    IndexFixture::tsv(&[
                        (100, &[(5, "Jesu,"), (60, "hail!")]),
                        (200, &[(5, "Good"), (50, "Christian"), (145, "men")]),
                    ]),
                ),
                (
                    "column-3",
                    IndexFixture::tsv(&[(100, &[(5, "Bramley")]), (200, &[(5, "Neale")])]),
                ),
                (
                    "column-4",
                    IndexFixture::tsv(&[(100, &[(5, "Stainer")]), (200, &[(5, "German")])]),
                ),
                (
                    "column-5",
                    IndexFixture::tsv(&[(100, &[(5, "14")]), (200, &[(5, "16")])]),
                ),
            ];
            for (name, tsv) in tables {
                std::fs::write(f.dir.join(format!("{name}.tsv")), tsv).unwrap();
            }
            let dir = f.dir.display();
            let mut pipeline = f.whole();
            pipeline.tools.pdftoppm = f.tool(
                "pdftoppm",
                &format!(
                    "if [ $2 = 450 ]; then cp '{dir}/sideways.pgm' \"${{10}}.pgm\"; \
                 else echo \"$7\" > \"${{11}}.png\"; fi"
                ),
            );
            pipeline.tools.tesseract = f.tool(
                "tesseract",
                &format!(
                    "if [ \"$1\" = --version ]; then echo tesseract 5.5.6; exit 0; fi\n\
                 case \"$1\" in *.pgm) cat \"{dir}/$(basename \"$1\" .pgm).tsv\";; \
                 *) {};; esac",
                    Self::table_of_line(&format!("{dir}/scan.pdf"))
                ),
            );
            pipeline
        }
    }

    #[test]
    fn the_index_of_the_book_names_the_drafts() {
        let f = Fixture::new("index");
        let pipeline = f.with_index();
        let index = "index: {first: 5, last: 5, turn: right}";
        let report = f.run_with(&pipeline, index);
        let stage = &report.stages[3];
        assert_eq!((stage.stage, stage.ok, stage.reused), (Stage::Index, 1, 0));
        let lost = |n: u32| format!("hymn {n}: not found in the index");
        assert_eq!(stage.flagged, (1..=6).map(lost).collect::<Vec<_>>());
        let text = std::fs::read_to_string(f.draft_path()).unwrap();
        assert!(text.contains("name: JESU, HAIL!\n"), "{text}");
        assert!(text.contains("- name: Stainer\n"), "{text}");
        assert!(text.contains("page: No. VII, p. 14\n"), "{text}");
        assert!(
            f.read(&report, "index.yaml")
                .contains("first-line: Good Christian men\n")
        );

        // Again: nothing is read a second time, and a correction by hand wins.
        let calls = f.calls("tesseract");
        let fix = "- {number: 7, first-line: Fixed, words: W, air: A, page: 14}\n";
        std::fs::write(f.dir.join("index.yaml"), fix).unwrap();
        let report = f.run_with(&pipeline, index);
        assert_eq!(report.stages[3].reused, 1);
        assert_eq!(f.calls("tesseract"), calls);
        assert_eq!(report.index.entries[&7].first_line, "Fixed");
        assert_eq!(report.index.entries[&8].words, "Neale");
    }

    #[test]
    fn an_index_page_without_a_table_is_flagged() {
        let f = Fixture::new("no-table");
        let mut pipeline = f.with_index();
        pipeline.through = Stage::Index;
        std::fs::write(f.dir.join("page.tsv"), "").unwrap();
        let report = f.run_with(&pipeline, "index: {first: 5, last: 5}");
        let stage = &report.stages[3];
        assert_eq!(stage.ok, 0);
        assert!(
            stage.flagged[0].starts_with("page 5: tesseract failed: no table"),
            "{stage:?}"
        );
        assert!(report.index.entries.is_empty());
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
