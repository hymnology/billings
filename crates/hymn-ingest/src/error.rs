//! The one error type of the ingestion pipeline.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// Everything that can stop an ingestion command.
#[derive(Debug)]
pub enum IngestError {
    /// A file could not be read.
    Io {
        /// The file that failed.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// The manifest is not valid YAML for the manifest schema.
    ManifestSyntax {
        /// What the YAML parser reported, with its location.
        message: String,
    },
    /// The manifest parsed, but a field breaks a rule.
    ManifestField {
        /// The field, as written in the YAML (`scan.sha256`).
        field: &'static str,
        /// What is wrong with it.
        reason: String,
    },
    /// The scan is not a kind the pipeline reads yet.
    UnsupportedScan(PathBuf),
    /// `pdfinfo` (poppler) is not on `PATH`.
    PdfinfoMissing,
    /// `pdfinfo` ran but did not give a page count.
    PdfinfoFailed {
        /// The scan it ran on.
        path: PathBuf,
        /// Its stderr, or why its output was not usable.
        detail: String,
    },
    /// The scan on disk is not the one the manifest pins.
    ScanMismatch(String),
    /// The music that was read cannot be used.
    BadMusic(String),
    /// A file of the corpus is not valid.
    BadCorpusFile {
        /// The file.
        path: PathBuf,
        /// What the codec said.
        why: String,
    },
    /// A draft file could not be made.
    BadDraft(String),
    /// An outside program is not installed.
    ToolMissing {
        /// Its name.
        tool: &'static str,
        /// How to get it.
        install: &'static str,
    },
    /// An outside program ran and failed.
    ToolFailed {
        /// Its name.
        tool: &'static str,
        /// What it said.
        detail: String,
    },
    /// An outside program took too long and was stopped.
    ToolTimeout {
        /// Its name.
        tool: &'static str,
        /// The time it had.
        limit: Duration,
    },
}

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IngestError::Io { path, source } => write!(f, "{}: {source}", path.display()),
            IngestError::ManifestSyntax { message } => write!(f, "manifest: {message}"),
            IngestError::ManifestField { field, reason } => {
                write!(f, "manifest field `{field}`: {reason}")
            }
            IngestError::UnsupportedScan(path) => {
                write!(f, "{}: only PDF scans are supported so far", path.display())
            }
            IngestError::PdfinfoMissing => {
                f.write_str("pdfinfo not found on PATH (install poppler: `brew install poppler`)")
            }
            IngestError::PdfinfoFailed { path, detail } => {
                write!(f, "pdfinfo failed on {}: {detail}", path.display())
            }
            IngestError::ScanMismatch(what) => {
                write!(f, "the scan does not match its manifest: {what}")
            }
            IngestError::BadMusic(why) => write!(f, "the music is not usable: {why}"),
            IngestError::BadCorpusFile { path, why } => write!(f, "{}: {why}", path.display()),
            IngestError::BadDraft(why) => write!(f, "no draft: {why}"),
            IngestError::ToolMissing { tool, install } => {
                write!(f, "{tool} not found (install it: {install})")
            }
            IngestError::ToolFailed { tool, detail } => write!(f, "{tool} failed: {detail}"),
            IngestError::ToolTimeout { tool, limit } => {
                write!(f, "{tool} stopped after {} seconds", limit.as_secs())
            }
        }
    }
}

impl std::error::Error for IngestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            IngestError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_the_field_and_reason() {
        let e = IngestError::ManifestField {
            field: "scan.pages",
            reason: "must be at least 1".into(),
        };
        assert_eq!(
            e.to_string(),
            "manifest field `scan.pages`: must be at least 1"
        );
    }

    #[test]
    fn io_error_exposes_its_source() {
        use std::error::Error;
        let e = IngestError::Io {
            path: "x.pdf".into(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "gone"),
        };
        assert!(e.source().is_some());
        assert_eq!(e.to_string(), "x.pdf: gone");
    }
}
