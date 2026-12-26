//! The hymnal inventory manifest: `hymnals/<slug>/manifest.yaml`.
//!
//! One manifest per scanned hymnal. It names the book, carries Christoph's
//! public-domain attestation, and pins the scan by hash and page count, so
//! every later stage can say exactly which bytes it read.

use std::path::{Path, PathBuf};

use hymn_kernel::common::Slug;
use serde::Deserialize;

use crate::error::IngestError;
use crate::picture::Turn;

/// A scanned hymnal and its attestation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HymnalManifest {
    /// Kebab-case id; also the folder name under `hymnals/`.
    pub slug: Slug,
    /// The title as printed.
    pub title: String,
    /// Year of first publication.
    pub year: u16,
    /// Publisher as printed.
    pub publisher: String,
    /// Christoph's public-domain attestation, in the corpus token form
    /// (`pre-1931`, `dedicated`, or a stated reason).
    pub pd_basis: String,
    /// The scan these pages come from.
    pub scan: ScanInfo,
    /// Where the book's own index is, if it has one.
    pub index: Option<IndexPages>,
}

/// The pages of the index of first lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexPages {
    /// Its first page in the scan, counted from 1.
    pub first: u32,
    /// Its last page.
    pub last: u32,
    /// How its pages must be turned to stand upright.
    #[serde(default)]
    pub turn: Turn,
}

/// Where the scan is and what it must hash to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScanInfo {
    /// Where the scan was obtained (a URL or a library shelfmark).
    pub origin: String,
    /// The scan file, relative to the manifest's folder.
    pub file: PathBuf,
    /// Scan resolution, when known. PDFs from archives often do not say.
    pub dpi: Option<u32>,
    /// Number of pages in the scan file.
    pub pages: u32,
    /// SHA-256 of the scan file, lowercase hex. A page is pinned by this hash
    /// plus its page number.
    pub sha256: String,
}

/// The YAML shape, before validation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestForm {
    slug: String,
    title: String,
    year: u16,
    publisher: String,
    #[serde(rename = "pd-basis")]
    pd_basis: String,
    scan: ScanForm,
    index: Option<IndexPages>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanForm {
    origin: String,
    file: PathBuf,
    dpi: Option<u32>,
    pages: u32,
    sha256: String,
}

impl HymnalManifest {
    /// Parse and validate a manifest from YAML text.
    pub fn from_yaml(s: &str) -> Result<HymnalManifest, IngestError> {
        let form: ManifestForm =
            serde_yaml_ng::from_str(s).map_err(|e| IngestError::ManifestSyntax {
                message: e.to_string(),
            })?;
        let slug = Slug::new(&form.slug).map_err(|e| IngestError::ManifestField {
            field: "slug",
            reason: e.to_string(),
        })?;
        Self::non_empty("title", &form.title)?;
        Self::non_empty("publisher", &form.publisher)?;
        Self::non_empty("pd-basis", &form.pd_basis)?;
        Self::non_empty("scan.origin", &form.scan.origin)?;
        if form.scan.file.as_os_str().is_empty() {
            return Err(Self::field("scan.file", "must not be empty"));
        }
        if form.scan.pages == 0 {
            return Err(Self::field("scan.pages", "must be at least 1"));
        }
        if form.scan.dpi == Some(0) {
            return Err(Self::field("scan.dpi", "must be at least 1 when given"));
        }
        if !Self::is_sha256_hex(&form.scan.sha256) {
            return Err(Self::field(
                "scan.sha256",
                "must be 64 lowercase hex digits",
            ));
        }
        if let Some(index) = form.index
            && (index.first == 0 || index.last < index.first || index.last > form.scan.pages)
        {
            return Err(Self::field("index", "must be pages of the scan"));
        }
        Ok(HymnalManifest {
            slug,
            title: form.title,
            year: form.year,
            publisher: form.publisher,
            pd_basis: form.pd_basis,
            scan: ScanInfo {
                origin: form.scan.origin,
                file: form.scan.file,
                dpi: form.scan.dpi,
                pages: form.scan.pages,
                sha256: form.scan.sha256,
            },
            index: form.index,
        })
    }

    /// Read and validate a manifest file.
    pub fn load(path: &Path) -> Result<HymnalManifest, IngestError> {
        let text = std::fs::read_to_string(path).map_err(|source| IngestError::Io {
            path: path.to_owned(),
            source,
        })?;
        Self::from_yaml(&text)
    }

    /// The scan file's path, resolved against the manifest's folder.
    pub fn scan_path(&self, manifest_dir: &Path) -> PathBuf {
        manifest_dir.join(&self.scan.file)
    }

    fn non_empty(field: &'static str, value: &str) -> Result<(), IngestError> {
        if value.trim().is_empty() {
            Err(Self::field(field, "must not be empty"))
        } else {
            Ok(())
        }
    }

    fn field(field: &'static str, reason: &str) -> IngestError {
        IngestError::ManifestField {
            field,
            reason: reason.to_owned(),
        }
    }

    fn is_sha256_hex(s: &str) -> bool {
        s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "\
slug: alleluia-1915
title: Alleluia
year: 1915
publisher: The Westminster Press
pd-basis: pre-1931
scan:
  origin: https://archive.org/details/alleluiahymnalfo1915pres
  file: ../../docs/pdfs/alleluia.pdf
  pages: 374
  sha256: d3188144683414fd5598b91383f4ce1a8418a7e790f2e3c69db49f9d7af4960b
";

    struct Fixture;

    impl Fixture {
        fn field_of(yaml: &str) -> &'static str {
            match HymnalManifest::from_yaml(yaml) {
                Err(IngestError::ManifestField { field, .. }) => field,
                other => panic!("expected a field error, got {other:?}"),
            }
        }
    }

    #[test]
    fn parses_a_good_manifest() {
        let m = HymnalManifest::from_yaml(GOOD).unwrap();
        assert_eq!(m.slug.as_str(), "alleluia-1915");
        assert_eq!(m.year, 1915);
        assert_eq!(m.pd_basis, "pre-1931");
        assert_eq!(m.scan.pages, 374);
        assert_eq!(m.scan.dpi, None);
    }

    #[test]
    fn scan_path_is_relative_to_the_manifest_folder() {
        let m = HymnalManifest::from_yaml(GOOD).unwrap();
        assert_eq!(
            m.scan_path(Path::new("hymnals/alleluia-1915")),
            Path::new("hymnals/alleluia-1915/../../docs/pdfs/alleluia.pdf")
        );
    }

    #[test]
    fn rejects_a_bad_slug() {
        assert_eq!(
            Fixture::field_of(&GOOD.replace("alleluia-1915", "Alleluia")),
            "slug"
        );
    }

    #[test]
    fn rejects_empty_text_fields() {
        assert_eq!(
            Fixture::field_of(&GOOD.replace("title: Alleluia", "title: ' '")),
            "title"
        );
        assert_eq!(
            Fixture::field_of(&GOOD.replace("pre-1931", "''")),
            "pd-basis"
        );
    }

    #[test]
    fn rejects_zero_pages_and_zero_dpi() {
        assert_eq!(
            Fixture::field_of(&GOOD.replace("pages: 374", "pages: 0")),
            "scan.pages"
        );
        assert_eq!(
            Fixture::field_of(&GOOD.replace("pages: 374", "pages: 374\n  dpi: 0")),
            "scan.dpi"
        );
    }

    #[test]
    fn rejects_a_malformed_hash() {
        assert_eq!(
            Fixture::field_of(&GOOD.replace("d318", "D318")),
            "scan.sha256"
        );
        assert_eq!(
            Fixture::field_of(&GOOD.replace("d318", "d31")),
            "scan.sha256"
        );
    }

    #[test]
    fn index_pages_are_optional_and_must_be_in_the_scan() {
        assert_eq!(HymnalManifest::from_yaml(GOOD).unwrap().index, None);
        let with = |index: &str| format!("{GOOD}index: {index}\n");
        let good = HymnalManifest::from_yaml(&with("{first: 370, last: 374, turn: right}"));
        let index = good.unwrap().index.unwrap();
        assert_eq!(
            (index.first, index.last, index.turn),
            (370, 374, Turn::Right)
        );
        let upright = HymnalManifest::from_yaml(&with("{first: 1, last: 1}")).unwrap();
        assert_eq!(upright.index.unwrap().turn, Turn::None);
        for bad in [
            "{first: 0, last: 3}",
            "{first: 4, last: 3}",
            "{first: 4, last: 375}",
        ] {
            assert_eq!(Fixture::field_of(&with(bad)), "index", "{bad}");
        }
    }

    #[test]
    fn rejects_unknown_fields() {
        let yaml = GOOD.replace("year: 1915", "year: 1915\nyera: 1916");
        assert!(matches!(
            HymnalManifest::from_yaml(&yaml),
            Err(IngestError::ManifestSyntax { .. })
        ));
    }
}
