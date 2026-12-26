//! The Review stage: one web page for each hymn, with the scan on the left and
//! the music that was read on the right.
//!
//! Looking at two scores is the fastest check a musician can do. The music on the
//! right is drawn by LilyPond from the draft itself, line for line as in the
//! book. Hearing it is faster still, so each page can play its music ([`Player`]).
//!
//! Hymns that are in the corpus already have such pages too, with the music as it
//! prints.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use hymn_kernel::engrave::{EngraveOptions, Lily, LilySource};
use hymn_kernel::hymn::Hymn;
use hymn_kernel::text::Line;
use hymn_render::{Formats, Lilypond, RenderError, RenderRequest};

use crate::draft::Draft;
use crate::error::IngestError;
use crate::inventory::Pdfinfo;
use crate::player::Player;
use crate::segment::Segment;
use crate::toolbox::Toolbox;

/// Makes the review pages of one hymnal.
#[derive(Debug)]
pub struct Review<'a> {
    /// Draws the music.
    pub lilypond: &'a Lilypond,
    /// The folder of the review pages.
    pub folder: PathBuf,
    /// The folder with the pictures `p0001.png` of the scan's pages, as seen from
    /// the review pages.
    pub scans: String,
}

impl Review<'_> {
    /// Marks the page of an alpha hymn for the list.
    const ALPHA: &'static str = " data-alpha=\"yes\"";

    /// Draw a hymn's music and write its page, `008.html`. Returns whether all
    /// its drawings were there from an earlier run.
    ///
    /// # Errors
    ///
    /// A file cannot be written, or LilyPond fails.
    pub fn write(&self, draft: &Draft) -> Result<bool, IngestError> {
        let segment = &draft.segment;
        let name = format!("{:03}", segment.number);
        let dir = self.folder.join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| Self::io(&dir, e))?;
        let mut all_reused = true;
        let mut pages = Vec::new();
        for (sheet, page) in (1..).zip(segment.first..=segment.last) {
            let source = Lily::proof(&draft.arrangement, &draft.systems, sheet);
            let picture = match source {
                Some(source) => {
                    let file = format!("p{page:04}");
                    all_reused &= self.draw(&dir, &file, &source)?;
                    Some(format!("{name}/{file}.svg"))
                }
                None => None,
            };
            pages.push((page, picture));
        }
        let path = self.folder.join(format!("{name}.html"));
        std::fs::write(&path, self.page(draft, &pages)).map_err(|e| Self::io(&path, e))?;
        Ok(all_reused)
    }

    /// Draw `source` as `file.svg`, unless the drawing there has the same source.
    fn draw(&self, dir: &Path, file: &str, source: &LilySource) -> Result<bool, IngestError> {
        let ly = dir.join(format!("{file}.ly"));
        let svg = dir.join(format!("{file}.svg"));
        if svg.exists() && std::fs::read_to_string(&ly).is_ok_and(|old| old == source.as_str()) {
            return Ok(true);
        }
        self.render(dir, file, source, Formats::SVG)?;
        // Last, so that a stopped run draws again.
        std::fs::write(&ly, source.as_str()).map_err(|e| Self::io(&ly, e))?;
        Ok(false)
    }

    fn render(
        &self,
        dir: &Path,
        file: &str,
        source: &LilySource,
        formats: Formats,
    ) -> Result<(), IngestError> {
        let request = RenderRequest {
            formats,
            out_dir: dir.to_owned(),
            basename: file.to_owned(),
            cache: None,
            resolution_dpi: None,
        };
        self.lilypond
            .render(source, &request)
            .map(|_| ())
            .map_err(|e| IngestError::ToolFailed {
                tool: "LilyPond",
                detail: match e {
                    RenderError::Compile { raw_stderr, .. } => crate::tool::Tool::tail(&raw_stderr),
                    other => other.to_string(),
                },
            })
    }

    /// Draw a hymn of the corpus as it prints and write its page, `008.html`.
    /// Returns whether its drawings were there from an earlier run.
    ///
    /// # Errors
    ///
    /// A file cannot be written, or an outside program fails.
    pub fn write_finished(
        &self,
        segment: &Segment,
        hymn: &Hymn,
        tools: &Toolbox,
    ) -> Result<bool, IngestError> {
        let name = format!("{:03}", segment.number);
        let dir = self.folder.join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| Self::io(&dir, e))?;
        let source = Lily::engrave(hymn, &EngraveOptions::default())
            .map_err(|e| IngestError::BadMusic(e.to_string()))?;
        let ly = dir.join("print.ly");
        let pdf = dir.join("print.pdf");
        let is_reused =
            pdf.exists() && std::fs::read_to_string(&ly).is_ok_and(|old| old == source.as_str());
        if !is_reused {
            // The PDF, because LilyPond's SVG has a file for each page.
            self.render(&dir, "print", &source, Formats::PDF)?;
        }
        let mut pictures = Vec::new();
        for page in 1..=Pdfinfo::page_count(&pdf)? {
            let file = format!("print-{page}.png");
            if !is_reused {
                tools.draw_page(&pdf, page, &dir.join(&file))?;
            }
            pictures.push(format!("{name}/{file}"));
        }
        if !is_reused {
            // Last, so that a stopped run draws again.
            std::fs::write(&ly, source.as_str()).map_err(|e| Self::io(&ly, e))?;
        }
        let path = self.folder.join(format!("{name}.html"));
        let html = self.finished_page(segment, hymn, &pictures);
        std::fs::write(&path, html).map_err(|e| Self::io(&path, e))?;
        Ok(is_reused)
    }

    /// The scan's pages on the left, the printed pages on the right.
    fn finished_page(&self, segment: &Segment, hymn: &Hymn, pictures: &[String]) -> String {
        let text = hymn.text();
        let name = text.title.as_ref().unwrap_or(&text.incipit);
        let title = Self::escaped(&format!("No. {} {name}", segment.number));
        let mut body = format!(
            "<p><a href=\"index.html\">All hymns</a></p>\n<h1>{title}</h1>\n{}<section>\n<div>",
            Player::html(hymn.arrangement())
        );
        for page in segment.first..=segment.last {
            let _ = write!(
                body,
                "<figure><figcaption>Scan, page {page}</figcaption>\
                 <img src=\"{}/p{page:04}.png\" alt=\"Page {page} of the scan\"></figure>",
                Self::escaped(&self.scans)
            );
        }
        body.push_str("</div>\n<div>");
        for (page, picture) in (1..).zip(pictures) {
            let _ = write!(
                body,
                "<figure><figcaption>In the corpus, page {page}</figcaption>\
                 <img src=\"{picture}\" alt=\"Page {page} as it prints\"></figure>"
            );
        }
        body.push_str("</div>\n</section>\n");
        Self::html(&title, "", &body)
    }

    /// The list of all hymns that have a page, `index.html`, by number; alpha
    /// hymns come last. Pages of
    /// earlier runs are in it too.
    ///
    /// # Errors
    ///
    /// The folder cannot be read or the list cannot be written.
    pub fn write_index(&self, book: &str) -> Result<PathBuf, IngestError> {
        let mut rows = Vec::new();
        for entry in std::fs::read_dir(&self.folder).map_err(|e| Self::io(&self.folder, e))? {
            let path = entry.map_err(|e| Self::io(&self.folder, e))?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let is_hymn = name
                .strip_suffix(".html")
                .is_some_and(|n| n.parse::<u32>().is_ok());
            if is_hymn {
                let html = std::fs::read_to_string(&path).map_err(|e| Self::io(&path, e))?;
                let between = |open: &str, close: &str| {
                    let (_, rest) = html.split_once(open)?;
                    Some(rest.split_once(close)?.0.to_owned())
                };
                rows.push((
                    html.contains(Self::ALPHA),
                    name.to_string(),
                    between("<title>", "</title>").unwrap_or_default(),
                    between("data-checks=\"", "\"").unwrap_or_default(),
                ));
            }
        }
        rows.sort();
        let mut lists = [String::new(), String::new()];
        for (is_alpha, file, title, checks) in rows {
            // A hymn of the corpus has no list of checks.
            let checks = match checks.as_str() {
                "" => String::new(),
                n => format!(" — {n} things to check"),
            };
            // The title comes from a page, so it is escaped already.
            let _ = writeln!(
                lists[usize::from(is_alpha)],
                "<li><a href=\"{file}\">{title}</a>{checks}</li>"
            );
        }
        let book = Self::escaped(book);
        let [plain, alpha] = lists;
        let mut body = format!("<h1>{book}</h1>\n<ul class=\"hymns\">\n{plain}</ul>\n");
        if !alpha.is_empty() {
            let _ = write!(
                body,
                "<h2>ALPHA: with a piano or organ part, low priority</h2>\n\
                 <ul class=\"hymns\">\n{alpha}</ul>\n"
            );
        }
        let path = self.folder.join("index.html");
        std::fs::write(&path, Self::html(&book, "", &body)).map_err(|e| Self::io(&path, e))?;
        Ok(path)
    }

    fn page(&self, draft: &Draft, pages: &[(u32, Option<String>)]) -> String {
        let segment = &draft.segment;
        let title = Self::escaped(&format!("No. {} {}", segment.number, segment.title));
        let mut body = format!("<p><a href=\"index.html\">All hymns</a></p>\n<h1>{title}</h1>\n");
        if draft.is_alpha {
            let _ = writeln!(
                body,
                "<p><strong>ALPHA</strong>: this hymn has a piano or organ part. \
                 The draft is rough; it can wait.</p>"
            );
        }
        body.push_str(&Player::html(&draft.arrangement));
        // The verses go beside the first page without music, where they stand.
        let verses_at = pages
            .iter()
            .position(|(_, picture)| picture.is_none())
            .unwrap_or(pages.len().saturating_sub(1));
        for (i, (page, picture)) in pages.iter().enumerate() {
            let _ = write!(
                body,
                "<section>\n<figure><figcaption>Scan, page {page}</figcaption>\
                 <img src=\"{}/p{page:04}.png\" alt=\"Page {page} of the scan\"></figure>\n\
                 <figure><figcaption>What the machine read</figcaption>",
                Self::escaped(&self.scans)
            );
            if let Some(picture) = picture {
                let _ = write!(
                    body,
                    "<img src=\"{picture}\" alt=\"The music read from page {page}\">"
                );
            }
            if let Some(text) = &draft.text {
                let has_first = usize::from(!draft.verses.under_notes.is_empty());
                let (first, others) = text.stanzas.split_at(has_first);
                let notes = draft.tune.melody.lyric_capacity();
                if i == 0 {
                    for stanza in first {
                        let lines = Self::lines(&stanza.lines, &notes);
                        let _ = write!(body, "<p>1.<br>{lines}</p>");
                    }
                    if let Some(refrain) = &text.refrain {
                        let before = first.first().map_or(0, |stanza| stanza.lines.len());
                        let notes = notes.get(before..).unwrap_or_default();
                        let lines = Self::lines(&refrain.lines, notes);
                        let _ = write!(body, "<p>Chorus<br>{lines}</p>");
                    }
                }
                if i == verses_at {
                    for (n, stanza) in (2..).zip(others) {
                        let lines = Self::lines(&stanza.lines, &notes);
                        let _ = write!(body, "<p>{n}.<br>{lines}</p>");
                    }
                }
            }
            body.push_str("</figure>\n</section>\n");
        }
        for (head, checks) in [
            ("Check the music", &draft.music_checks),
            ("Check the words", &draft.word_checks),
        ] {
            let _ = writeln!(body, "<h2>{head}</h2>\n<ul>");
            for check in checks {
                let _ = writeln!(body, "<li>{}</li>", Self::escaped(check));
            }
            body.push_str("</ul>\n");
        }
        let mut data = format!(" data-checks=\"{}\"", draft.checks());
        if draft.is_alpha {
            data.push_str(Self::ALPHA);
        }
        Self::html(&title, &data, &body)
    }

    /// Lines of words with their syllables. A line that does not fit the notes of
    /// its phrase says so.
    fn lines(lines: &[Line], notes: &[u8]) -> String {
        let line = |(i, line): (usize, &Line)| {
            let mut out = String::new();
            for (k, syllable) in line.syllables.iter().enumerate() {
                if k > 0 {
                    out.push(if syllable.starts_word { ' ' } else { '-' });
                }
                out.push_str(&Self::escaped(&syllable.text));
            }
            let syllables = line.syllable_count();
            // Music that was not cut has nothing to compare.
            let notes = notes.get(i).filter(|_| notes.len() > 1);
            if let Some(notes) = notes.filter(|n| usize::from(**n) != syllables) {
                let _ = write!(
                    out,
                    " <small>({syllables} syllables, {notes} notes)</small>"
                );
            }
            out
        };
        let lines = lines.iter().enumerate().map(line);
        lines.collect::<Vec<_>>().join("<br>")
    }

    fn html(title: &str, body_attributes: &str, body: &str) -> String {
        format!(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <title>{title}</title>\n<style>\n\
             body {{ font: 16px/1.5 Georgia, serif; color: #222; background: #fff; \
             margin: 1.5rem auto; max-width: 110rem; padding: 0 1.5rem; }}\n\
             section {{ display: grid; grid-template-columns: 1fr 1fr; gap: 2rem; \
             margin-bottom: 2rem; }}\n\
             figure {{ margin: 0; }}\n\
             figcaption {{ color: #666; }}\n\
             img {{ width: 100%; border: 1px solid #ccc; box-sizing: border-box; }}\n\
             .player {{ position: sticky; top: 0; background: #fff; padding: .5rem 0; }}\n\
             .player button, .player label {{ font-size: 1.1rem; margin-right: .5rem; }}\n\
             .hymns li {{ margin: .3rem 0; }}\n\
             </style>\n</head>\n<body{body_attributes}>\n{body}</body>\n</html>\n"
        )
    }

    fn escaped(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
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

    /// A folder with a stand-in for LilyPond that notes every drawing.
    struct Fixture {
        dir: PathBuf,
        lilypond: Lilypond,
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir()
                .join(format!("hymn-ingest-review-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let program = dir.join("lilypond");
            // -dno-point-and-click --formats=svg -o BASE INPUT
            let script = format!(
                "#!/bin/sh\nif [ \"$1\" = --version ]; then echo GNU LilyPond 2.24.4; exit 0; fi\n\
                 echo \"<svg/>\" > \"$4.svg\"\necho drawn >> '{}'\n",
                dir.join("calls").display()
            );
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let lilypond = Lilypond::at(&program).unwrap();
            Fixture { dir, lilypond }
        }

        fn review(&self) -> Review<'_> {
            Review {
                lilypond: &self.lilypond,
                folder: self.dir.join("review"),
                scans: "../pages".into(),
            }
        }

        fn drawn(&self) -> usize {
            std::fs::read_to_string(self.dir.join("calls"))
                .unwrap_or_default()
                .lines()
                .count()
        }

        fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.dir.join("review").join(path)).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const PAGES: [&str; 2] = [
        "8 Good\n1. Good Chris-tian men, re-joice With heart & soul\n",
        "2.\nGood Christian men, rejoice\nWith <heart>, and soul, and voice;\nJoy! Joy!\n",
    ];

    #[test]
    fn a_page_shows_every_scan_page_beside_what_was_read() {
        let f = Fixture::new("page");
        let draft = DraftFixture::draft(&PAGES);
        assert!(!f.review().write(&draft).unwrap());
        let html = f.read("008.html");
        let place = |what: &str| html.find(what).unwrap_or_else(|| panic!("{what}: {html}"));
        // The scan, then its music; the verses beside the page without music.
        let order = [
            "class=\"play\"",
            "\"notes\":[[0,0.75,67],[0.75,0.75,69]]",
            "../pages/p0022.png",
            "008/p0022.svg",
            "1.<br>Good Chris-tian men, re-joice<br>With heart &amp; soul",
            "../pages/p0023.png",
            "2.<br>Good Chris-tian men, re-joice",
            "With &lt;heart&gt;, and soul, and voice;",
            "Check the music",
            "3/4 taken from the length of the bars",
            "Check the words",
        ]
        .map(place);
        assert!(order.is_sorted(), "{order:?}");
        assert!(!html.contains("p0023.svg"));
        assert!(f.read("008/p0022.svg").contains("svg"));
    }

    #[test]
    fn a_line_that_does_not_fit_its_notes_says_so() {
        let draft = DraftFixture::draft(&PAGES);
        let lines = &draft.text.unwrap().stanzas[1].lines;
        assert_eq!(
            Review::lines(lines, &[6, 5, 2]),
            "Good Chris-tian men, re-joice<br>With &lt;heart&gt;, and soul, and voice; \
             <small>(6 syllables, 5 notes)</small><br>Joy! Joy!"
        );
        assert!(!Review::lines(lines, &[14]).contains("notes"));
    }

    #[test]
    fn a_drawing_is_made_again_only_when_the_music_changed() {
        let f = Fixture::new("again");
        let mut draft = DraftFixture::draft(&PAGES);
        assert!(!f.review().write(&draft).unwrap());
        assert!(f.review().write(&draft).unwrap());
        assert_eq!(f.drawn(), 1);
        draft.arrangement.time.beats = 6;
        assert!(!f.review().write(&draft).unwrap());
        assert_eq!(f.drawn(), 2);
    }

    #[test]
    fn the_index_lists_the_pages_of_every_run() {
        let f = Fixture::new("index");
        let mut draft = DraftFixture::draft(&PAGES);
        f.review().write(&draft).unwrap();
        draft.segment.number = 10;
        draft.segment.title = "Page & monarch".into();
        f.review().write(&draft).unwrap();
        let index = f.review().write_index("A Book").unwrap();
        assert_eq!(index, f.dir.join("review/index.html"));
        // Writing it twice must not list the index itself.
        f.review().write_index("A Book").unwrap();
        let html = f.read("index.html");
        assert_eq!(html.matches("<li>").count(), 2, "{html}");
        let row = format!(
            "<li><a href=\"010.html\">No. 10 Page &amp; monarch</a> — {} things to check</li>",
            draft.checks()
        );
        assert!(html.contains(&row), "{html}");
        assert!(html.find("008.html") < html.find("010.html"));
        assert!(!html.contains("ALPHA"));
    }

    #[test]
    fn a_page_of_a_finished_hymn_plays_and_shows_every_printed_page() {
        let f = Fixture::new("finished");
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let hymns = crate::score::Golden::hymns(&corpus, "Christmas Carols New and Old").unwrap();
        let (number, hymn) = hymns.into_iter().find(|(n, _)| *n == 3).unwrap();
        let segment = Segment {
            number,
            title: "as OCR read it".into(),
            first: 12,
            last: 13,
        };
        let pictures = ["003/print-1.png", "003/print-2.png"].map(String::from);
        let html = f.review().finished_page(&segment, &hymn, &pictures);
        assert!(html.contains("<title>No. 3 A Virgin unspotted"), "{html}");
        for part in ["../pages/p0012.png", "../pages/p0013.png", "class=\"play\""] {
            assert!(html.contains(part), "{part}");
        }
        for picture in &pictures {
            assert!(html.contains(picture.as_str()), "{picture}");
        }
        // The list names it, and has nothing to check.
        std::fs::create_dir_all(f.dir.join("review")).unwrap();
        std::fs::write(f.dir.join("review/003.html"), html).unwrap();
        f.review().write_index("A Book").unwrap();
        let index = f.read("index.html");
        assert!(index.contains("No. 3 A Virgin"), "{index}");
        assert!(!index.contains("to check"), "{index}");
    }

    #[test]
    fn alpha_hymns_come_last_in_a_list_of_their_own() {
        let f = Fixture::new("alpha");
        let mut draft = DraftFixture::draft(&PAGES);
        draft.is_alpha = true;
        f.review().write(&draft).unwrap();
        draft.is_alpha = false;
        draft.segment.number = 10;
        f.review().write(&draft).unwrap();
        f.review().write_index("A Book").unwrap();
        let html = f.read("index.html");
        let places = ["010.html", "<h2>ALPHA", "008.html"].map(|part| html.find(part).unwrap());
        assert!(places.is_sorted(), "{html}");
        assert!(f.read("008.html").contains("<p><strong>ALPHA</strong>"));
        assert!(!f.read("010.html").contains("ALPHA"));
    }
}
