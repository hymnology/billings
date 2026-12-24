//! The Inventory stage: check that a hymnal's scan is the one its manifest
//! pins, before any later stage reads it.

use std::fmt;
use std::io::Read;
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::error::IngestError;
use crate::manifest::{HymnalManifest, ScanInfo};

/// What the scan file on disk actually is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScanFacts {
    /// SHA-256 of the file, lowercase hex.
    pub sha256: String,
    /// Page count, as `pdfinfo` reports it.
    pub pages: u32,
}

/// One way the scan on disk differs from the manifest.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Mismatch {
    /// The file's hash is not the pinned hash.
    Sha256 {
        /// From the manifest.
        expected: String,
        /// From the file.
        actual: String,
    },
    /// The file's page count is not the pinned count.
    Pages {
        /// From the manifest.
        expected: u32,
        /// From the file.
        actual: u32,
    },
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mismatch::Sha256 { expected, actual } => {
                write!(f, "sha256 is {actual}, manifest says {expected}")
            }
            Mismatch::Pages { expected, actual } => {
                write!(f, "{actual} pages, manifest says {expected}")
            }
        }
    }
}

/// The result of inventorying one hymnal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InventoryReport {
    /// What the file on disk is.
    pub facts: ScanFacts,
    /// Every difference from the manifest. Empty means the scan is the one
    /// the manifest pins.
    pub mismatches: Vec<Mismatch>,
}

impl InventoryReport {
    /// Compare a manifest's pins with the facts of the file on disk.
    pub fn compare(pinned: &ScanInfo, facts: ScanFacts) -> InventoryReport {
        let mut mismatches = Vec::new();
        if pinned.sha256 != facts.sha256 {
            mismatches.push(Mismatch::Sha256 {
                expected: pinned.sha256.clone(),
                actual: facts.sha256.clone(),
            });
        }
        if pinned.pages != facts.pages {
            mismatches.push(Mismatch::Pages {
                expected: pinned.pages,
                actual: facts.pages,
            });
        }
        InventoryReport { facts, mismatches }
    }

    /// True when the scan matches every pin.
    pub fn is_clean(&self) -> bool {
        self.mismatches.is_empty()
    }
}

/// The Inventory stage.
pub struct Inventory;

impl Inventory {
    /// Hash and count the scan a manifest names, and compare with its pins.
    /// `manifest_dir` is the folder the manifest file sits in.
    pub fn take(
        manifest: &HymnalManifest,
        manifest_dir: &Path,
    ) -> Result<InventoryReport, IngestError> {
        let path = manifest.scan_path(manifest_dir);
        let facts = Self::facts(&path)?;
        Ok(InventoryReport::compare(&manifest.scan, facts))
    }

    /// Hash and count one scan file. Only PDFs are read so far.
    pub fn facts(path: &Path) -> Result<ScanFacts, IngestError> {
        let is_pdf = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !is_pdf {
            return Err(IngestError::UnsupportedScan(path.to_owned()));
        }
        let sha256 = Self::sha256_of(path)?;
        let pages = Pdfinfo::page_count(path)?;
        Ok(ScanFacts { sha256, pages })
    }

    /// SHA-256 of a file, lowercase hex, read in chunks.
    pub fn sha256_of(path: &Path) -> Result<String, IngestError> {
        let io = |source| IngestError::Io {
            path: path.to_owned(),
            source,
        };
        let mut file = std::fs::File::open(path).map_err(io)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf).map_err(io)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    }
}

/// The `pdfinfo` tool from poppler, used to count PDF pages.
pub struct Pdfinfo;

impl Pdfinfo {
    /// Run `pdfinfo` on a PDF and read its `Pages:` line.
    pub fn page_count(path: &Path) -> Result<u32, IngestError> {
        let out = Command::new("pdfinfo").arg(path).output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                IngestError::PdfinfoMissing
            } else {
                IngestError::Io {
                    path: path.to_owned(),
                    source: e,
                }
            }
        })?;
        if !out.status.success() {
            return Err(IngestError::PdfinfoFailed {
                path: path.to_owned(),
                detail: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Self::parse_pages(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| {
            IngestError::PdfinfoFailed {
                path: path.to_owned(),
                detail: "no usable `Pages:` line in its output".to_owned(),
            }
        })
    }

    /// Read the page count from `pdfinfo` output. `None` when the line is
    /// missing, not a number, or zero.
    pub fn parse_pages(stdout: &str) -> Option<u32> {
        stdout
            .lines()
            .find_map(|line| line.strip_prefix("Pages:"))
            .and_then(|v| v.trim().parse().ok())
            .filter(|&n| n > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture;

    impl Fixture {
        fn pinned() -> ScanInfo {
            ScanInfo {
                origin: "test".into(),
                file: "x.pdf".into(),
                dpi: None,
                pages: 3,
                sha256: "a".repeat(64),
            }
        }

        fn scratch(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!(
                "hymn-ingest-inventory-{}-{name}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }
    }

    #[test]
    fn compare_is_clean_when_every_pin_matches() {
        let r = InventoryReport::compare(
            &Fixture::pinned(),
            ScanFacts {
                sha256: "a".repeat(64),
                pages: 3,
            },
        );
        assert!(r.is_clean());
    }

    #[test]
    fn compare_reports_each_mismatch() {
        let r = InventoryReport::compare(
            &Fixture::pinned(),
            ScanFacts {
                sha256: "b".repeat(64),
                pages: 4,
            },
        );
        assert_eq!(r.mismatches.len(), 2);
        assert_eq!(
            r.mismatches[1],
            Mismatch::Pages {
                expected: 3,
                actual: 4
            }
        );
        assert_eq!(r.mismatches[1].to_string(), "4 pages, manifest says 3");
    }

    #[test]
    fn sha256_of_matches_the_known_digest() {
        let path = Fixture::scratch("sha").join("abc.txt");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            Inventory::sha256_of(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_of_a_missing_file_is_an_io_error() {
        let path = Fixture::scratch("missing").join("nope.pdf");
        assert!(matches!(
            Inventory::sha256_of(&path),
            Err(IngestError::Io { .. })
        ));
    }

    #[test]
    fn facts_refuses_a_non_pdf_scan() {
        assert!(matches!(
            Inventory::facts(Path::new("page-001.png")),
            Err(IngestError::UnsupportedScan(_))
        ));
    }

    #[test]
    fn parse_pages_reads_the_pages_line() {
        let out = "Title: Alleluia\nPages:           374\nEncrypted: no\n";
        assert_eq!(Pdfinfo::parse_pages(out), Some(374));
    }

    #[test]
    fn parse_pages_refuses_missing_bad_and_zero_counts() {
        assert_eq!(Pdfinfo::parse_pages("Title: x\n"), None);
        assert_eq!(Pdfinfo::parse_pages("Pages: many\n"), None);
        assert_eq!(Pdfinfo::parse_pages("Pages: 0\n"), None);
    }
}
