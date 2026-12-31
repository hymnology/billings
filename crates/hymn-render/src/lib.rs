//! # hymn-render — the LilyPond process adapter (EPIC-06)
//!
//! The first **deliberately impure** crate in the workspace. It takes a pure
//! [`LilySource`](hymn_kernel::engrave::LilySource) (EPIC-05), writes it to a
//! temp dir, runs the `lilypond` binary, and collects PDF/SVG/PNG/MIDI into the
//! caller's output directory. No music logic lives here — if a render need
//! touches the notes, that is an EPIC-05 change.
//!
//! ```no_run
//! use hymn_render::{Lilypond, RenderRequest, Formats};
//! # fn go(src: &hymn_kernel::engrave::LilySource) -> Result<(), Box<dyn std::error::Error>> {
//! let ly = Lilypond::discover()?;
//! let out = ly.render(src, &RenderRequest {
//!     formats: Formats::PDF | Formats::MIDI,
//!     out_dir: "out".into(),
//!     basename: "amazing-grace".into(),
//!     cache: None,
//!     resolution_dpi: None,
//! })?;
//! for artifact in out.artifacts { println!("{}", artifact.path.display()); }
//! # Ok(()) }
//! ```

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

pub mod diag;

pub use diag::{Diagnostic, Severity};

// ---------------------------------------------------------------------------
// Version
// ---------------------------------------------------------------------------

/// A parsed LilyPond version (`2.24.3` → `2`, `24`, `Some(3)`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LilyVersionFound {
    /// Major version.
    pub major: u16,
    /// Minor version.
    pub minor: u16,
    /// Patch version, when present.
    pub patch: Option<u16>,
    /// The raw `X.Y.Z` token as reported.
    pub raw: String,
}

impl LilyVersionFound {
    /// The version string the kernel emits into every `\version` line — the
    /// floor a LilyPond binary must meet to render kernel output.
    fn pinned() -> &'static str {
        hymn_kernel::engrave::EngraveOptions::default().version
    }

    /// Parse the first `X.Y[.Z]` token following `"LilyPond"` in `--version`
    /// output.
    pub fn parse(version_output: &str) -> Option<LilyVersionFound> {
        let after = version_output.split("LilyPond").nth(1)?;
        let token = after.split_whitespace().next()?;
        let mut nums = token.split('.');
        let major = nums.next()?.parse().ok()?;
        let minor = nums.next()?.parse().ok()?;
        let patch = nums.next().and_then(|p| {
            let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        });
        Some(LilyVersionFound {
            major,
            minor,
            patch,
            raw: token.to_owned(),
        })
    }

    fn as_tuple(&self) -> (u16, u16, u16) {
        (self.major, self.minor, self.patch.unwrap_or(0))
    }

    /// Whether this binary is at least the pinned floor `pinned` (`X.Y.Z`), so
    /// it can render source declaring that `\version` (LilyPond is
    /// forward-compatible).
    pub fn satisfies(&self, pinned: &str) -> bool {
        match LilyVersionFound::parse(&format!("LilyPond {pinned}")) {
            Some(want) => self.as_tuple() >= want.as_tuple(),
            None => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

/// Why a LilyPond binary could not be resolved.
#[derive(Debug)]
pub enum DiscoverError {
    /// The binary could not be run (not on `PATH`, or the given path failed).
    NotFound {
        /// What was probed.
        probed: String,
        /// The underlying I/O error, if any.
        source: Option<std::io::Error>,
    },
    /// The binary ran but its `--version` output could not be parsed.
    VersionUnparseable {
        /// The raw `--version` output.
        output: String,
    },
}

impl std::fmt::Display for DiscoverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiscoverError::NotFound { probed, source } => match source {
                Some(e) => write!(f, "lilypond not found (probed {probed}): {e}"),
                None => write!(f, "lilypond not found (probed {probed})"),
            },
            DiscoverError::VersionUnparseable { output } => {
                write!(f, "could not parse lilypond version from: {output:?}")
            }
        }
    }
}

impl std::error::Error for DiscoverError {}

/// A resolved LilyPond binary and its version.
#[derive(Clone, Debug)]
pub struct Lilypond {
    bin: PathBuf,
    version: LilyVersionFound,
}

impl Lilypond {
    /// Resolve `lilypond` from `PATH`.
    pub fn discover() -> Result<Lilypond, DiscoverError> {
        Lilypond::at("lilypond")
    }

    /// Resolve a specific LilyPond binary.
    pub fn at(path: impl AsRef<Path>) -> Result<Lilypond, DiscoverError> {
        let bin = path.as_ref().to_path_buf();
        let output =
            Command::new(&bin)
                .arg("--version")
                .output()
                .map_err(|e| DiscoverError::NotFound {
                    probed: bin.display().to_string(),
                    source: Some(e),
                })?;
        let text = String::from_utf8_lossy(&output.stdout);
        let version =
            LilyVersionFound::parse(&text).ok_or_else(|| DiscoverError::VersionUnparseable {
                output: text.to_string(),
            })?;
        Ok(Lilypond { bin, version })
    }

    /// The resolved version.
    pub fn version(&self) -> &LilyVersionFound {
        &self.version
    }

    /// The resolved binary path.
    pub fn binary(&self) -> &Path {
        &self.bin
    }
}

// ---------------------------------------------------------------------------
// Request / result types
// ---------------------------------------------------------------------------

/// A set of output formats to produce, combined with `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Formats(u8);

impl Formats {
    /// The formats requested, in a fixed order: PDF, SVG, PNG, MIDI.
    fn list(self) -> Vec<Format> {
        let mut out = Vec::new();
        for (flag, format) in [
            (Formats::PDF, Format::Pdf),
            (Formats::SVG, Format::Svg),
            (Formats::PNG, Format::Png),
            (Formats::MIDI, Format::Midi),
        ] {
            if self.contains(flag) {
                out.push(format);
            }
        }
        out
    }

    /// Portable Document Format.
    pub const PDF: Formats = Formats(1);
    /// Scalable Vector Graphics.
    pub const SVG: Formats = Formats(2);
    /// Portable Network Graphics.
    pub const PNG: Formats = Formats(4);
    /// MIDI (from the source's `\midi` block).
    pub const MIDI: Formats = Formats(8);

    /// Whether every format in `other` is present.
    pub fn contains(self, other: Formats) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether no formats are set.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl core::ops::BitOr for Formats {
    type Output = Formats;
    fn bitor(self, rhs: Formats) -> Formats {
        Formats(self.0 | rhs.0)
    }
}

/// A single output format an artifact can be in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// PDF.
    Pdf,
    /// SVG.
    Svg,
    /// PNG.
    Png,
    /// MIDI.
    Midi,
}

impl Format {
    /// The file extension LilyPond writes for this format.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Svg => "svg",
            Format::Png => "png",
            Format::Midi => "midi",
        }
    }
}

/// A render request: which formats, where to put them, what to call them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RenderRequest {
    /// Formats to produce.
    pub formats: Formats,
    /// Directory the artifacts are written to (created if absent).
    pub out_dir: PathBuf,
    /// Artifacts are named `<basename>.<ext>`, or `<basename>-<page>.<ext>` when
    /// a format has one file for each of several pages.
    pub basename: String,
    /// Optional on-disk cache directory keyed by content hash.
    pub cache: Option<PathBuf>,
    /// PNG resolution in DPI (ignored for other formats).
    pub resolution_dpi: Option<u16>,
}

/// One produced artifact.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Artifact {
    /// Path to the written file.
    pub path: PathBuf,
    /// Its format.
    pub format: Format,
    /// Which page this file shows, from 1. `None` when it holds the whole piece
    /// (PDF, MIDI, or a piece of one page).
    pub page: Option<u32>,
    /// A content hash (FNV-1a) of the file bytes.
    pub hash: String,
}

/// The result of a successful render.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rendered {
    /// The produced artifacts, in request order, the pages of a format in page
    /// order.
    pub artifacts: Vec<Artifact>,
    /// Whether the result was served from the cache (no LilyPond run).
    pub from_cache: bool,
}

/// Why a render failed.
#[derive(Debug)]
pub enum RenderError {
    /// The binary does not satisfy the pinned `\version` floor.
    VersionMismatch {
        /// The pinned floor.
        pinned: String,
        /// The version found.
        found: String,
    },
    /// LilyPond exited non-zero; diagnostics parsed from its stderr.
    Compile {
        /// Located diagnostics (best-effort).
        diagnostics: Vec<Diagnostic>,
        /// The full stderr, never discarded.
        raw_stderr: String,
    },
    /// `RenderRequest::basename` is not a single plain file name (empty, `.`,
    /// `..`, or containing `/`, `\` or NUL), so it could write outside the
    /// requested directories. Carries the rejected value.
    InvalidBasename(String),
    /// LilyPond succeeded but did not write a requested format (e.g. MIDI from
    /// a source with no `\midi` block). Nothing is written to `out_dir` or the
    /// cache.
    MissingOutput(Format),
    /// Filesystem or process I/O failed.
    Io(std::io::Error),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::VersionMismatch { pinned, found } => {
                write!(f, "lilypond {found} does not satisfy pinned floor {pinned}")
            }
            RenderError::Compile { diagnostics, .. } => {
                write!(
                    f,
                    "lilypond failed with {} diagnostic(s)",
                    diagnostics.len()
                )
            }
            RenderError::InvalidBasename(b) => write!(
                f,
                "invalid render basename {b:?}: must be a plain file name (no '/', '\\', NUL, '.' or '..')"
            ),
            RenderError::MissingOutput(format) => write!(
                f,
                "lilypond wrote no .{} file for this source",
                format.extension()
            ),
            RenderError::Io(e) => write!(f, "render I/O error: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<std::io::Error> for RenderError {
    fn from(e: std::io::Error) -> RenderError {
        RenderError::Io(e)
    }
}

// ---------------------------------------------------------------------------
// Hashing (FNV-1a, dependency-free and stable across platforms/versions)
// ---------------------------------------------------------------------------

impl RenderRequest {
    /// Check that `basename` is a single plain file name. It is joined into the
    /// work dir, `out_dir` and LilyPond's `-o` prefix, so anything else (`..`,
    /// a separator, an absolute path) would read or write outside them. `\` is
    /// rejected on every platform so a request means the same thing everywhere.
    pub fn check_basename(&self) -> Result<(), RenderError> {
        let b = self.basename.as_str();
        let plain = !b.is_empty() && b != "." && b != ".." && !b.contains(['/', '\\', '\0']);
        if plain {
            Ok(())
        } else {
            Err(RenderError::InvalidBasename(self.basename.clone()))
        }
    }

    /// The cache key: a hash over (source, formats, dpi, lilypond version). Public
    /// so callers and tests can reason about cache identity.
    pub fn cache_key(
        &self,
        source: &hymn_kernel::engrave::LilySource,
        version: &LilyVersionFound,
    ) -> String {
        // The layout of a cache entry: 2 since it holds every page.
        let mut buf = vec![2];
        buf.extend_from_slice(source.as_str().as_bytes());
        buf.push(0);
        buf.push(self.formats.0);
        buf.extend_from_slice(&self.resolution_dpi.unwrap_or(0).to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(version.raw.as_bytes());
        Fnv1a::hex(&buf)
    }
}

// ---------------------------------------------------------------------------
// Render
// ---------------------------------------------------------------------------

impl Lilypond {
    /// Render `src` to the requested formats. Pure inputs, impure effects: temp
    /// dir, process spawn, artifact files. Determinism of `src` (EPIC-05) makes
    /// the cache key sound.
    pub fn render(
        &self,
        src: &hymn_kernel::engrave::LilySource,
        req: &RenderRequest,
    ) -> Result<Rendered, RenderError> {
        // First, before any filesystem effect: basename is joined into paths.
        req.check_basename()?;
        if !self.version.satisfies(LilyVersionFound::pinned()) {
            return Err(RenderError::VersionMismatch {
                pinned: LilyVersionFound::pinned().to_owned(),
                found: self.version.raw.clone(),
            });
        }
        let formats = req.formats.list();
        std::fs::create_dir_all(&req.out_dir)?;
        let key = req.cache_key(src, &self.version);

        // Cache hit: copy the stored artifacts into the caller's out_dir.
        if let Some(cache_dir) = &req.cache
            && let Some(artifacts) = self.try_cache_hit(cache_dir, &key, &formats, req)?
        {
            return Ok(Rendered {
                artifacts,
                from_cache: true,
            });
        }

        let artifacts = self.run_lilypond(src, req, &formats, &key)?;

        if let Some(cache_dir) = &req.cache {
            self.populate_cache(cache_dir, &key, &artifacts)?;
        }

        Ok(Rendered {
            artifacts,
            from_cache: false,
        })
    }

    fn run_lilypond(
        &self,
        src: &hymn_kernel::engrave::LilySource,
        req: &RenderRequest,
        formats: &[Format],
        key: &str,
    ) -> Result<Vec<Artifact>, RenderError> {
        // Sandbox the input .ly in a temp dir unique to THIS render call. The
        // content key alone is not enough: two concurrent renders of the same
        // source (threads, or parallel tests) would share the dir, and the first
        // to finish would delete it out from under the other's LilyPond run.
        //
        // LilyPond writes its output into that dir too, never straight into
        // out_dir: only the requested files are moved out, so a MIDI-only run
        // leaves no stray PDF, and an old file in out_dir is never mistaken
        // for this run's output.
        static RENDER_SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = RENDER_SEQ.fetch_add(1, Ordering::Relaxed);
        let work = WorkDir::create(
            std::env::temp_dir().join(format!("hymn-render-{key}-{}-{seq}", std::process::id())),
        )?;
        let input = work.0.join(format!("{}.ly", req.basename));
        std::fs::write(&input, src.as_str())?;
        let out_base = work.0.join(&req.basename);

        // LilyPond's graphical backends are mutually exclusive per run (cairo for
        // PDF/PNG, a separate backend for SVG), so we invoke it once per vector
        // format. MIDI needs no backend — the `\midi` block writes it on any run
        // — so a MIDI-only request still needs one default invocation.
        let vector: Vec<Format> = formats
            .iter()
            .copied()
            .filter(|f| *f != Format::Midi)
            .collect();
        let runs: Vec<Option<Format>> = if vector.is_empty() {
            vec![None]
        } else {
            vector.into_iter().map(Some).collect()
        };

        for run in runs {
            let mut cmd = Command::new(&self.bin);
            // Reproducible-ish output: pin SOURCE_DATE_EPOCH so LilyPond does not
            // bake the wall-clock time into artifacts.
            cmd.env("SOURCE_DATE_EPOCH", "1420070400"); // 2015-01-01T00:00:00Z
            cmd.arg("-dno-point-and-click");
            if let Some(dpi) = req.resolution_dpi {
                cmd.arg(format!("-dresolution={dpi}"));
            }
            if let Some(format) = run {
                cmd.arg(format!("--formats={}", format.extension()));
            }
            cmd.arg("-o").arg(&out_base).arg(&input);

            let output = cmd.output()?;
            if !output.status.success() {
                let raw_stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                return Err(RenderError::Compile {
                    diagnostics: Diagnostic::parse(&raw_stderr),
                    raw_stderr,
                });
            }
        }

        // Every requested format must exist before anything is moved out.
        let produced = Artifact::collect(&work.0, &req.basename, formats)?;
        let mut artifacts = Vec::with_capacity(produced.len());
        for artifact in produced {
            let dest = req.out_dir.join(artifact.file_name(&req.basename));
            Artifact::place(&artifact.path, &dest)?;
            artifacts.push(Artifact {
                path: dest,
                ..artifact
            });
        }
        Ok(artifacts)
    }

    /// The basename of the files in a cache entry.
    const CACHED: &str = "output";

    fn try_cache_hit(
        &self,
        cache_dir: &Path,
        key: &str,
        formats: &[Format],
        req: &RenderRequest,
    ) -> Result<Option<Vec<Artifact>>, RenderError> {
        let entry = cache_dir.join(key);
        if !entry.is_dir() {
            return Ok(None);
        }
        let cached = match Artifact::collect(&entry, Self::CACHED, formats) {
            // Incomplete cache entry: treat as a miss.
            Err(RenderError::MissingOutput(_)) => return Ok(None),
            cached => cached?,
        };
        let mut artifacts = Vec::with_capacity(cached.len());
        for artifact in cached {
            let dest = req.out_dir.join(artifact.file_name(&req.basename));
            Artifact::place(&artifact.path, &dest)?;
            artifacts.push(Artifact {
                path: dest,
                ..artifact
            });
        }
        Ok(Some(artifacts))
    }

    fn populate_cache(
        &self,
        cache_dir: &Path,
        key: &str,
        artifacts: &[Artifact],
    ) -> Result<(), RenderError> {
        let entry = cache_dir.join(key);
        std::fs::create_dir_all(&entry)?;
        // Page 1 goes last: without it the entry is a miss, so a run that stops
        // halfway never leaves an entry that lacks a later page.
        for artifact in artifacts.iter().rev() {
            let dest = entry.join(artifact.file_name(Self::CACHED));
            Artifact::place(&artifact.path, &dest)?;
        }
        Ok(())
    }
}

/// A per-render temp dir, removed when dropped — on success, on a compile
/// error, and on any early `?` return alike.
struct WorkDir(PathBuf);

impl WorkDir {
    fn create(path: PathBuf) -> Result<WorkDir, RenderError> {
        std::fs::create_dir_all(&path)?;
        Ok(WorkDir(path))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// FNV-1a hashing: dependency-free and stable across platforms and versions.
struct Fnv1a;

impl Fnv1a {
    fn hash(bytes: &[u8]) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x1000_0000_01b3);
        }
        hash
    }

    fn hex(bytes: &[u8]) -> String {
        format!("{:016x}", Self::hash(bytes))
    }
}

impl Artifact {
    /// Copy `from` to `to` atomically: copy to a temp file beside `to`, then
    /// rename it into place. A reader (or a later cache lookup) sees either
    /// the old file or the whole new one, never a cut-off copy.
    fn place(from: &Path, to: &Path) -> Result<(), RenderError> {
        static PLACE_SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = PLACE_SEQ.fetch_add(1, Ordering::Relaxed);
        let name = to
            .file_name()
            .ok_or_else(|| std::io::Error::other("destination has no file name"))?;
        let tmp = to.with_file_name(format!(
            ".{}.tmp-{}-{seq}",
            name.to_string_lossy(),
            std::process::id()
        ));
        std::fs::copy(from, &tmp)?;
        std::fs::rename(&tmp, to).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        Ok(())
    }

    /// This artifact's file name under `basename`, with its page number if any.
    fn file_name(&self, basename: &str) -> String {
        let ext = self.format.extension();
        match self.page {
            Some(page) => format!("{basename}-{page}.{ext}"),
            None => format!("{basename}.{ext}"),
        }
    }

    /// Collect the artifact files LilyPond wrote for `basename`, hashing each:
    /// one file, or else every page in order. A requested format with no file,
    /// or with a page missing, is [`RenderError::MissingOutput`].
    fn collect(
        out_dir: &Path,
        basename: &str,
        formats: &[Format],
    ) -> Result<Vec<Artifact>, RenderError> {
        let mut artifacts = Vec::new();
        for &format in formats {
            let single = out_dir.join(format!("{basename}.{}", format.extension()));
            let files = if single.exists() {
                vec![(None, single)]
            } else {
                Self::pages(out_dir, basename, format)?
            };
            for (page, path) in files {
                let bytes = std::fs::read(&path)?;
                artifacts.push(Artifact {
                    path,
                    format,
                    page,
                    hash: Fnv1a::hex(&bytes),
                });
            }
        }
        Ok(artifacts)
    }

    /// The numbered page files of one format, in page order. LilyPond names them
    /// `<basename>-1.svg` but `<basename>-page1.png`.
    fn pages(
        out_dir: &Path,
        basename: &str,
        format: Format,
    ) -> Result<Vec<(Option<u32>, PathBuf)>, RenderError> {
        let mut pages: Vec<(u32, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(out_dir)? {
            let path = entry?.path();
            let number = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix(basename)?.strip_prefix('-'))
                .and_then(|name| name.strip_suffix(format.extension())?.strip_suffix('.'))
                .map(|page| page.strip_prefix("page").unwrap_or(page))
                .and_then(|page| page.parse().ok());
            if let Some(number) = number {
                pages.push((number, path));
            }
        }
        pages.sort();
        let complete = !pages.is_empty() && (1..).zip(&pages).all(|(n, (page, _))| n == *page);
        if !complete {
            return Err(RenderError::MissingOutput(format));
        }
        Ok(pages.into_iter().map(|(n, path)| (Some(n), path)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        /// A PDF request with the given basename.
        fn request_named(basename: &str) -> RenderRequest {
            RenderRequest {
                formats: Formats::PDF,
                out_dir: "out".into(),
                basename: basename.into(),
                cache: None,
                resolution_dpi: None,
            }
        }

        fn sample_source() -> hymn_kernel::engrave::LilySource {
            use hymn_kernel::engrave::{EngraveOptions, Lily};
            use hymn_kernel::hymn::{Hymn, PairingPolicy};
            // Build a minimal hymn from the codec seed so we don't reach into
            // kernel-private test fixtures.
            let text = hymn_kernel::codec::Yaml::text_from_str(
                "id: x\nincipit: X\nlanguage: en\nmeter: \"1\"\nstanzas:\n- - A\nrights: { public-domain: pre-1900 }\n",
            )
            .unwrap();
            let tune = hymn_kernel::codec::Yaml::tune_from_str(
                "id: t\nname: T\nmelody:\n- - { pitch: C4, dur: \"4\" }\nrights: { public-domain: pre-1900 }\n",
            )
            .unwrap();
            let arr = hymn_kernel::codec::Yaml::arrangement_from_str(
                "id: a\ntune: t\nkey: C major\ntime: 4/4\nvoices:\n  soprano:\n  - - { pitch: C4, dur: \"4\" }\nrights: { public-domain: pre-1900 }\n",
            )
            .unwrap();
            let hymn = Hymn::pair(
                hymn_kernel::hymn::HymnId::new("x").unwrap(),
                text,
                tune,
                arr,
                PairingPolicy::Strict,
            )
            .unwrap();
            Lily::engrave(&hymn, &EngraveOptions::default()).unwrap()
        }

        /// A fresh, empty scratch dir unique to this test and process.
        fn scratch(name: &str) -> PathBuf {
            let dir = std::env::temp_dir()
                .join(format!("hymn-render-unit-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }

        /// A fake `lilypond`: answers `--version`, and for a render writes
        /// `<-o base>.<fmt>` (PDF when no `--formats`), plus `<base>.midi` when
        /// the input has a `\midi` block — as the real binary does. Input with
        /// `pageBreak` gives two SVG and PNG pages, under LilyPond's names; with
        /// `gap` too, page 1 is missing.
        #[cfg(unix)]
        fn stub(name: &str) -> Lilypond {
            use std::os::unix::fs::PermissionsExt;
            let bin = Self::scratch(&format!("{name}-bin")).join("lilypond");
            std::fs::write(
                &bin,
                r#"#!/bin/sh
if [ "$1" = "--version" ]; then echo "GNU LilyPond 2.24.0"; exit 0; fi
fmt=pdf
while [ $# -gt 1 ]; do
  case "$1" in
    --formats=*) fmt="${1#--formats=}" ;;
    -o) shift; out="$1" ;;
  esac
  shift
done
case "$fmt" in png) p=page ;; *) p= ;; esac
if [ "$fmt" != pdf ] && grep -q 'pageBreak' "$1"; then
  echo "$fmt two" > "$out-${p}2.$fmt"
  if ! grep -q 'gap' "$1"; then echo "$fmt one" > "$out-${p}1.$fmt"; fi
else
  echo "fake $fmt" > "$out.$fmt"
fi
if grep -q 'midi' "$1"; then echo "fake midi" > "$out.midi"; fi
"#,
            )
            .unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            Lilypond::at(&bin).unwrap()
        }

        /// The file names in `dir`, sorted.
        fn names(dir: &Path) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    // --- pure tests: always run, no binary needed ---

    #[test]
    fn version_parses_from_real_banner() {
        let v = LilyVersionFound::parse("GNU LilyPond 2.24.3 (running Guile 3.0)").unwrap();
        assert_eq!((v.major, v.minor, v.patch), (2, 24, Some(3)));
        assert_eq!(v.raw, "2.24.3");
    }

    #[test]
    fn version_parses_two_component_and_junk_patch() {
        let v = LilyVersionFound::parse("GNU LilyPond 2.26 blah").unwrap();
        assert_eq!((v.major, v.minor, v.patch), (2, 26, None));
        assert!(LilyVersionFound::parse("no version here").is_none());
    }

    #[test]
    fn newer_binary_satisfies_the_pinned_floor() {
        // 2.26 renders 2.24-declared source (forward compatible).
        let found = LilyVersionFound::parse("LilyPond 2.26.0").unwrap();
        assert!(found.satisfies("2.24.0"));
        // 2.20 does not satisfy a 2.24 floor.
        let old = LilyVersionFound::parse("LilyPond 2.20.0").unwrap();
        assert!(!old.satisfies("2.24.0"));
        // exact match satisfies.
        assert!(
            LilyVersionFound::parse("LilyPond 2.24.0")
                .unwrap()
                .satisfies("2.24.0")
        );
    }

    #[test]
    fn formats_bitflags_compose_and_query() {
        let f = Formats::PDF | Formats::MIDI;
        assert!(f.contains(Formats::PDF));
        assert!(f.contains(Formats::MIDI));
        assert!(!f.contains(Formats::SVG));
        assert!(Formats(0).is_empty());
        assert_eq!(
            (Formats::PDF | Formats::SVG | Formats::MIDI).list(),
            vec![Format::Pdf, Format::Svg, Format::Midi]
        );
    }

    #[test]
    fn cache_key_is_stable_and_sensitive() {
        use hymn_kernel::engrave::LilySource;
        let version = LilyVersionFound::parse("LilyPond 2.24.0").unwrap();
        // LilySource has no public constructor; go through engrave via a hymn.
        let src = Fixture::sample_source();
        let req = |formats| RenderRequest {
            formats,
            out_dir: "out".into(),
            basename: "x".into(),
            cache: None,
            resolution_dpi: None,
        };
        let k1 = req(Formats::PDF).cache_key(&src, &version);
        let k2 = req(Formats::PDF).cache_key(&src, &version);
        let k3 = req(Formats::PDF | Formats::SVG).cache_key(&src, &version);
        assert_eq!(k1, k2, "same inputs -> same key");
        assert_ne!(k1, k3, "different formats -> different key");
        // sanity: the source really is a LilySource
        let _: &LilySource = &src;
    }

    #[test]
    fn render_request_check_basename_accepts_plain_file_names() {
        for ok in [
            "amazing-grace",
            "x",
            "hymn_001",
            "while.shepherds",
            "..hidden",
            "Ä-carol",
        ] {
            assert!(
                Fixture::request_named(ok).check_basename().is_ok(),
                "{ok:?} should be accepted"
            );
        }
    }

    #[test]
    fn render_request_check_basename_rejects_traversal_and_separators() {
        for bad in [
            "",
            ".",
            "..",
            "../../x",
            "../x",
            "a/b",
            "/etc/passwd",
            "a\\b",
            "..\\x",
            "nul\0byte",
        ] {
            match Fixture::request_named(bad).check_basename() {
                Err(RenderError::InvalidBasename(got)) => assert_eq!(got, bad),
                other => panic!("{bad:?} should be rejected, got {other:?}"),
            }
        }
    }

    // --- stub-binary tests: a fake `lilypond` shell script, Unix only ---

    #[cfg(unix)]
    #[test]
    fn lilypond_render_midi_only_writes_no_stray_pdf() {
        let ly = Fixture::stub("midi-only");
        let out = Fixture::scratch("midi-only-out");
        let req = RenderRequest {
            formats: Formats::MIDI,
            out_dir: out.clone(),
            ..Fixture::request_named("hymn")
        };
        let src = hymn_kernel::engrave::LilySource::from_raw("\\score { \\midi { } }");

        let rendered = ly.render(&src, &req).unwrap();

        assert_eq!(rendered.artifacts.len(), 1);
        assert_eq!(Fixture::names(&out), ["hymn.midi"]);
    }

    #[cfg(unix)]
    #[test]
    fn lilypond_render_refuses_to_report_a_stale_file_as_fresh() {
        // An old hymn.midi sits in out_dir; this source has no \midi block,
        // so the run produces none. The old file must not be handed back.
        let ly = Fixture::stub("stale");
        let out = Fixture::scratch("stale-out");
        std::fs::write(out.join("hymn.midi"), "old").unwrap();
        let req = RenderRequest {
            formats: Formats::PDF | Formats::MIDI,
            out_dir: out.clone(),
            ..Fixture::request_named("hymn")
        };
        let src = hymn_kernel::engrave::LilySource::from_raw("\\score { }");

        let err = ly.render(&src, &req).unwrap_err();

        assert!(
            matches!(err, RenderError::MissingOutput(Format::Midi)),
            "got {err:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn lilypond_render_second_call_is_a_clean_cache_hit() {
        let ly = Fixture::stub("cache");
        let out = Fixture::scratch("cache-out");
        let cache = Fixture::scratch("cache-store");
        let req = RenderRequest {
            formats: Formats::PDF | Formats::SVG,
            out_dir: out.clone(),
            cache: Some(cache.clone()),
            ..Fixture::request_named("hymn")
        };
        let src = hymn_kernel::engrave::LilySource::from_raw("\\score { }");

        assert!(!ly.render(&src, &req).unwrap().from_cache);
        let second = ly.render(&src, &req).unwrap();

        assert!(second.from_cache);
        assert_eq!(Fixture::names(&out), ["hymn.pdf", "hymn.svg"]);
        let entry = cache.join(req.cache_key(&src, ly.version()));
        assert_eq!(Fixture::names(&entry), ["output.pdf", "output.svg"]);
    }

    #[cfg(unix)]
    #[test]
    fn lilypond_render_gives_every_page_also_from_the_cache() {
        let ly = Fixture::stub("pages");
        let cache = Fixture::scratch("pages-store");
        let src = hymn_kernel::engrave::LilySource::from_raw("{ c \\pageBreak c }");
        for from_cache in [false, true] {
            let out = Fixture::scratch("pages-out");
            let req = RenderRequest {
                formats: Formats::PDF | Formats::SVG | Formats::PNG,
                out_dir: out.clone(),
                cache: Some(cache.clone()),
                ..Fixture::request_named("hymn")
            };
            let rendered = ly.render(&src, &req).unwrap();
            assert_eq!(rendered.from_cache, from_cache);
            let pages: Vec<_> = rendered
                .artifacts
                .iter()
                .map(|a| (a.format, a.page))
                .collect();
            assert_eq!(
                pages,
                [
                    (Format::Pdf, None),
                    (Format::Svg, Some(1)),
                    (Format::Svg, Some(2)),
                    (Format::Png, Some(1)),
                    (Format::Png, Some(2)),
                ]
            );
            assert_eq!(
                Fixture::names(&out),
                [
                    "hymn-1.png",
                    "hymn-1.svg",
                    "hymn-2.png",
                    "hymn-2.svg",
                    "hymn.pdf"
                ]
            );
            assert_eq!(
                std::fs::read_to_string(out.join("hymn-2.png")).unwrap(),
                "png two\n"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn lilypond_render_reports_a_missing_page() {
        let ly = Fixture::stub("gap");
        let req = RenderRequest {
            formats: Formats::PNG,
            out_dir: Fixture::scratch("gap-out"),
            ..Fixture::request_named("hymn")
        };
        let src = hymn_kernel::engrave::LilySource::from_raw("{ \\pageBreak gap }");
        let err = ly.render(&src, &req).unwrap_err();
        assert!(
            matches!(err, RenderError::MissingOutput(Format::Png)),
            "got {err:?}"
        );
    }

    #[test]
    fn lilypond_render_rejects_bad_basename_before_touching_disk() {
        // A fake binary path: the basename check must fire before any spawn,
        // version check, or directory creation.
        let out =
            std::env::temp_dir().join(format!("hymn-render-bad-basename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let ly = Lilypond {
            bin: "/nonexistent/lilypond".into(),
            version: LilyVersionFound::parse("LilyPond 2.24.0").unwrap(),
        };
        let req = RenderRequest {
            out_dir: out.clone(),
            ..Fixture::request_named("../escape")
        };
        let err = ly.render(&Fixture::sample_source(), &req).unwrap_err();
        assert!(
            matches!(err, RenderError::InvalidBasename(_)),
            "got {err:?}"
        );
        assert!(
            !out.exists(),
            "out_dir must not be created for a rejected request"
        );
    }
}
