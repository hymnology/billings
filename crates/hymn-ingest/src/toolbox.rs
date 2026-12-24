//! The outside programs the pipeline runs, one method per job.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hymn_kernel::import::MissingClef;

use crate::error::IngestError;
use crate::tool::Tool;

/// The program that reads the music.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MusicReader {
    /// homr, a neural network. It reads the picture of a page.
    #[default]
    Homr,
    /// Audiveris. It reads a PDF of the whole hymn.
    Audiveris,
}

impl MusicReader {
    /// The reader with this name, as the command line has it.
    pub fn from_name(name: &str) -> Option<MusicReader> {
        [MusicReader::Homr, MusicReader::Audiveris]
            .into_iter()
            .find(|reader| reader.name().eq_ignore_ascii_case(name))
    }

    /// Its own spelling of its name.
    pub fn name(self) -> &'static str {
        match self {
            MusicReader::Homr => "homr",
            MusicReader::Audiveris => "Audiveris",
        }
    }
}

/// Every outside program, each replaceable (tests put stand-ins here).
#[derive(Clone, Debug)]
pub struct Toolbox {
    /// Draws one PDF page as a picture (poppler).
    pub pdftoppm: Tool,
    /// Takes single pages out of a PDF (poppler).
    pub pdfseparate: Tool,
    /// Joins PDF pages into one PDF (poppler).
    pub pdfunite: Tool,
    /// Reads words from a picture.
    pub tesseract: Tool,
    /// Reads music from the picture of a page and writes MusicXML.
    pub homr: Tool,
    /// Reads music from a PDF and writes MusicXML.
    pub audiveris: Tool,
    /// Draws the music that was read.
    pub lilypond: Tool,
}

impl Toolbox {
    /// Enough for tesseract to read hymnal print.
    const DPI: &'static str = "300";
    /// An index is in smaller print.
    const INDEX_DPI: &'static str = "450";
    /// The longest that one page may take in poppler or tesseract.
    const PAGE_LIMIT: Duration = Duration::from_secs(5 * 60);
    /// The longest that one step may take inside Audiveris, in seconds. Its own
    /// default, 120, is too short on a busy machine.
    const OMR_STEP_SECONDS: u32 = 900;
    /// The longest that a music reader may take for one page of a hymn.
    const OMR_LIMIT_PER_PAGE: Duration = Duration::from_secs(30 * 60);

    /// The programs on `PATH`; homr and Audiveris also where their installers put
    /// them.
    pub fn discover() -> Toolbox {
        let poppler = |name| Tool {
            name,
            program: name.into(),
            install: "brew install poppler",
        };
        let audiveris = Tool {
            name: "Audiveris",
            program: "audiveris".into(),
            install: "https://github.com/Audiveris/audiveris/releases",
        };
        let homr = Tool {
            name: "homr",
            program: "homr".into(),
            install: "uv tool install --python 3.12 'homr[cpu]' && homr --init",
        };
        let home = std::env::home_dir().unwrap_or_default();
        Toolbox {
            homr: homr.first_installed(&[Path::new("homr"), &home.join(".local/bin/homr")]),
            pdftoppm: poppler("pdftoppm"),
            pdfseparate: poppler("pdfseparate"),
            pdfunite: poppler("pdfunite"),
            tesseract: Tool {
                name: "tesseract",
                program: "tesseract".into(),
                install: "brew install tesseract",
            },
            audiveris: audiveris.first_installed(&[
                Path::new("audiveris"),
                Path::new("Audiveris"),
                Path::new("/Applications/Audiveris.app/Contents/MacOS/Audiveris"),
            ]),
            lilypond: Tool {
                name: "LilyPond",
                program: "lilypond".into(),
                install: "brew install lilypond",
            },
        }
    }

    /// The version in a program's own words: the first word that starts with a
    /// digit, without a leading `v`.
    pub fn version_in(text: &str) -> Option<String> {
        text.split(|c: char| c.is_whitespace() || c == ':' || c == ',')
            .map(|word| word.trim_start_matches('v'))
            .find(|word| word.starts_with(|c: char| c.is_ascii_digit()) && word.contains('.'))
            .map(str::to_owned)
    }

    /// The version of tesseract or Audiveris. It names the folder their results
    /// go to, so a new version never mixes with old results.
    pub fn version(tool: &Tool, flag: &str) -> Result<String, IngestError> {
        let out = tool.run(&[flag], Self::PAGE_LIMIT)?;
        Self::version_in(&out.stdout)
            .or_else(|| Self::version_in(&out.stderr))
            .ok_or_else(|| IngestError::ToolFailed {
                tool: tool.name,
                detail: "it did not tell its version".to_owned(),
            })
    }

    /// The version of the installed music reader.
    pub fn music_version(&self, reader: MusicReader) -> Result<String, IngestError> {
        match reader {
            MusicReader::Audiveris => Self::version(&self.audiveris, "-version"),
            MusicReader::Homr => Self::python_version(&self.homr),
        }
    }

    /// The version of a Python program that cannot tell it. The installer leaves
    /// a folder `lib/python3.12/site-packages/homr-1.0.0.dist-info` beside the
    /// `bin` folder with the program.
    fn python_version(tool: &Tool) -> Result<String, IngestError> {
        let missing = || IngestError::ToolMissing {
            tool: tool.name,
            install: tool.install,
        };
        let names = |dir: &Path| -> Vec<PathBuf> {
            let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
            entries.map(|entry| entry.path()).collect()
        };
        // The name on `PATH` is a link to the real place.
        let program = tool.installed_at().ok_or_else(missing)?;
        let program = program.canonicalize().map_err(|_| missing())?;
        let root = program.parent().and_then(Path::parent);
        let start = format!("{}-", tool.name);
        root.into_iter()
            .flat_map(|root| names(&root.join("lib")))
            .flat_map(|python| names(&python.join("site-packages")))
            .find_map(|path| {
                let name = path.file_name()?.to_str()?;
                let version = name.strip_prefix(&start)?.strip_suffix(".dist-info")?;
                Some(version.to_owned())
            })
            .ok_or_else(|| IngestError::ToolFailed {
                tool: tool.name,
                detail: format!("no version found beside {}", program.display()),
            })
    }

    /// Draw one page as a gray PNG at `png`.
    pub fn draw_page(&self, pdf: &Path, page: u32, png: &Path) -> Result<(), IngestError> {
        let page = page.to_string();
        let mut args: Vec<OsString> = ["-r", Self::DPI, "-gray", "-png", "-singlefile", "-f"]
            .map(OsString::from)
            .to_vec();
        args.extend([(&*page).into(), "-l".into(), (&*page).into(), pdf.into()]);
        // pdftoppm adds ".png" to the name it is given.
        args.push(png.with_extension("").into());
        self.pdftoppm.run(&args, Self::PAGE_LIMIT).map(|_| ())
    }

    /// Read the words on a picture. Mode 6 takes the page as one block, which
    /// keeps the verses in order.
    pub fn read_words(&self, png: &Path) -> Result<String, IngestError> {
        let args: [OsString; 6] = [
            png.into(),
            "-".into(),
            "-l".into(),
            "eng".into(),
            "--psm".into(),
            "6".into(),
        ];
        Ok(self.tesseract.run(&args, Self::PAGE_LIMIT)?.stdout)
    }

    /// Draw one page as a gray PGM at `pgm`, fine enough for the small print of
    /// an index.
    pub fn draw_index_page(&self, pdf: &Path, page: u32, pgm: &Path) -> Result<(), IngestError> {
        let page = page.to_string();
        let mut args: Vec<OsString> = ["-r", Self::INDEX_DPI, "-gray", "-singlefile", "-f"]
            .map(OsString::from)
            .to_vec();
        args.extend([(&*page).into(), "-l".into(), (&*page).into(), pdf.into()]);
        // pdftoppm adds ".pgm" to the name it is given.
        args.push(pgm.with_extension("").into());
        self.pdftoppm.run(&args, Self::PAGE_LIMIT).map(|_| ())
    }

    /// Read the words on a picture with their places, as tesseract's table: one
    /// row for each word, cells divided by tabs.
    pub fn read_places(&self, picture: &Path) -> Result<String, IngestError> {
        let args: [OsString; 7] = [
            picture.into(),
            "-".into(),
            "-l".into(),
            "eng".into(),
            "--psm".into(),
            "6".into(),
            "tsv".into(),
        ];
        Ok(self.tesseract.run(&args, Self::PAGE_LIMIT)?.stdout)
    }

    /// Copy the pages `first..=last` of a PDF to a new PDF. `scratch` is a
    /// folder for the single pages.
    pub fn take_pages(
        &self,
        pdf: &Path,
        (first, last): (u32, u32),
        scratch: &Path,
        out: &Path,
    ) -> Result<(), IngestError> {
        let args: [OsString; 6] = [
            "-f".into(),
            first.to_string().into(),
            "-l".into(),
            last.to_string().into(),
            pdf.into(),
            scratch.join("%d.pdf").into(),
        ];
        self.pdfseparate.run(&args, Self::PAGE_LIMIT)?;
        let mut args: Vec<OsString> = (first..=last)
            .map(|page| scratch.join(format!("{page}.pdf")).into())
            .collect();
        args.push(out.into());
        self.pdfunite.run(&args, Self::PAGE_LIMIT).map(|_| ())
    }

    /// Read the music in the picture of a page with homr. It writes a MusicXML
    /// file of the same name beside the picture. Returns what it printed, and
    /// whether there was music on the page.
    pub fn read_page_music(&self, png: &Path) -> Result<(String, bool), IngestError> {
        // Without the option it also looks for a title, which costs time.
        let args: [OsString; 2] = ["--no-title".into(), png.into()];
        let (status, out) = self.homr.run_to_end(&args, Self::OMR_LIMIT_PER_PAGE)?;
        let log = out.stdout + &out.stderr;
        let has_music = png.with_extension("musicxml").is_file();
        if status.success() && has_music {
            return Ok((log, true));
        }
        if log.contains("No staffs found") {
            return Ok((log, false));
        }
        Err(IngestError::ToolFailed {
            tool: self.homr.name,
            detail: format!("{status}: {}", Tool::tail(log.trim())),
        })
    }

    /// Read the music in a PDF with Audiveris. Writes MusicXML files into `out_dir`: one, or
    /// one for each movement that Audiveris saw. Returns what it printed.
    pub fn read_music(
        &self,
        pdf: &Path,
        pages: u32,
        out_dir: &Path,
    ) -> Result<String, IngestError> {
        let limit = Self::OMR_LIMIT_PER_PAGE * pages.max(1);
        let (status, out) = self
            .audiveris
            .run_to_end(&Self::audiveris_args(pdf, out_dir), limit)?;
        let mut log = out.stdout + &out.stderr;
        if !status.success() {
            // One page without staves fails the whole run and nothing is
            // exported. But Audiveris has saved the good pages in its own book
            // file, and a short run on that file exports them.
            for book in Self::files_of_kind(out_dir, &["omr"])? {
                let (_, out) = self
                    .audiveris
                    .run_to_end(&Self::audiveris_args(&book, out_dir), limit)?;
                log = log + &out.stdout + &out.stderr;
            }
        }
        if Self::music_files(out_dir)?.is_empty() {
            return Err(IngestError::ToolFailed {
                tool: self.audiveris.name,
                detail: Self::omr_problem(&log),
            });
        }
        Ok(log)
    }

    fn audiveris_args(input: &Path, out_dir: &Path) -> [OsString; 11] {
        let step = format!(
            "org.audiveris.omr.Main.sheetStepTimeOut={}",
            Self::OMR_STEP_SECONDS
        );
        [
            "-batch".into(),
            "-transcribe".into(),
            "-export".into(),
            "-constant".into(),
            step.into(),
            // Plain MusicXML, not the zipped kind.
            "-constant".into(),
            "org.audiveris.omr.sheet.BookManager.useCompression=false".into(),
            "-output".into(),
            out_dir.into(),
            "--".into(),
            input.into(),
        ]
    }

    /// The line that names the problem, else the end of the output. The end
    /// alone does not help: it is often a Java stack trace.
    fn omr_problem(log: &str) -> String {
        log.lines()
            .find(|l| l.contains("Error processing"))
            .and_then(|l| l.rsplit('|').next())
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| format!("no music came out. {}", Tool::tail(log.trim())))
    }

    /// Which pages of the PDF Audiveris found no staves on, counted from 1. It
    /// prints `Sheet 008#2 flagged as invalid.`
    pub fn pages_without_music(log: &str) -> Vec<u32> {
        log.lines()
            .filter(|l| l.contains("flagged as invalid"))
            .filter_map(|l| {
                let (_, after) = l.rsplit_once('#')?;
                after.split_whitespace().next()?.parse().ok()
            })
            .collect()
    }

    /// The staves that Audiveris found no clef for. It then names the notes as if
    /// the staff had a treble clef, and only its output says so:
    /// `WARN  [008#1]  ClefBuilder 658  | Staff#2 no recognized header clef.` The
    /// part `#1` is the page; a hymn of one page has none.
    pub fn missing_clefs(log: &str) -> Vec<MissingClef> {
        log.lines()
            .filter_map(|l| {
                let (before, _) = l.split_once(" no recognized header clef")?;
                let (before, staff) = before.rsplit_once("Staff#")?;
                let page = before
                    .split_once('#')
                    .and_then(|(_, after)| after.split_once(']')?.0.parse().ok());
                Some(MissingClef {
                    page: page.unwrap_or(1),
                    staff: staff.parse().ok()?,
                })
            })
            .collect()
    }

    /// The MusicXML files in a folder, by name.
    pub fn music_files(dir: &Path) -> Result<Vec<PathBuf>, IngestError> {
        Self::files_of_kind(dir, &["xml", "musicxml"])
    }

    fn files_of_kind(dir: &Path, kinds: &[&str]) -> Result<Vec<PathBuf>, IngestError> {
        let io = |source| IngestError::Io {
            path: dir.to_owned(),
            source,
        };
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(io)? {
            let path = entry.map_err(io)?.path();
            let kind = path.extension().and_then(|e| e.to_str());
            if kind.is_some_and(|k| kinds.contains(&k)) {
                files.push(path);
            }
        }
        files.sort();
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_readers_have_names() {
        for reader in [MusicReader::Homr, MusicReader::Audiveris] {
            assert_eq!(MusicReader::from_name(reader.name()), Some(reader));
        }
        assert_eq!(
            MusicReader::from_name("audiveris"),
            Some(MusicReader::Audiveris)
        );
        assert_eq!(MusicReader::from_name("homer"), None);
    }

    #[test]
    fn missing_clefs_reads_page_and_staff() {
        let log = "WARN  [008#1]               ClefBuilder 658  | Staff#2 no recognized header clef.\n\
             INFO  [008#2]  Sheet 008#2 flagged as invalid.\n\
             WARN  [008#2]               ClefBuilder 658  | Staff#10 no recognized header clef.\n\
             WARN  [008]                 ClefBuilder 658  | Staff#4 no recognized header clef.\n";
        let clef = |page, staff| MissingClef { page, staff };
        assert_eq!(
            Toolbox::missing_clefs(log),
            [clef(1, 2), clef(2, 10), clef(1, 4)]
        );
    }

    #[test]
    fn version_in_reads_what_the_programs_print() {
        for (text, expected) in [
            ("tesseract 5.5.6\n leptonica-1.87.0\n", Some("5.5.6")),
            ("Audiveris version: 5.11.0\n", Some("5.11.0")),
            ("Audiveris:5.11.0,x", Some("5.11.0")),
            ("tesseract v5.3.0.20221214", Some("5.3.0.20221214")),
            ("no version here, 7 words", None),
        ] {
            assert_eq!(Toolbox::version_in(text).as_deref(), expected, "{text:?}");
        }
    }
}
