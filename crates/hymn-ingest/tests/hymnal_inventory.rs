//! Inventory of every real hymnal under `hymnals/` (EPIC-07 Phase 0b). Each
//! manifest must load. Each scan must match its manifest; that part needs
//! `pdfinfo`, and when it is absent the test **skips loudly** (prints a named
//! reason and passes).

use std::path::{Path, PathBuf};

use hymn_ingest::{BookIndex, HymnalManifest, IngestError, Inventory, SegmentOverride};

const HYMNALS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../hymnals");

/// Every `hymnals/<slug>/` folder that holds a `manifest.yaml`.
struct Hymnals;

impl Hymnals {
    fn dirs() -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(HYMNALS)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.join("manifest.yaml").is_file())
            .collect();
        dirs.sort();
        dirs
    }
}

#[test]
fn every_manifest_is_valid_and_named_for_its_folder() {
    let dirs = Hymnals::dirs();
    assert!(!dirs.is_empty(), "no manifests under {HYMNALS}");
    for dir in dirs {
        let m = HymnalManifest::load(&dir.join("manifest.yaml")).unwrap();
        assert_eq!(
            Some(m.slug.as_str()),
            dir.file_name().and_then(|n| n.to_str())
        );
    }
}

#[test]
fn every_correction_file_is_valid_and_inside_its_scan() {
    for dir in Hymnals::dirs() {
        let pages = HymnalManifest::load(&dir.join("manifest.yaml"))
            .unwrap()
            .scan
            .pages;
        for o in SegmentOverride::load(&dir).unwrap() {
            assert!(
                o.last.unwrap_or(o.first) <= pages,
                "{}: {o:?}",
                dir.display()
            );
        }
        let entries = BookIndex::corrections(&dir).unwrap();
        assert!(
            entries.is_sorted_by(|a, b| a.number < b.number),
            "{}: index.yaml has a number twice or out of order",
            dir.display()
        );
        for entry in entries {
            assert!(
                !entry.first_line.is_empty() && entry.page.is_none_or(|p| p <= pages),
                "{}: {entry:?}",
                dir.display()
            );
        }
    }
}

#[test]
fn the_first_hymnal_is_the_christmas_carols() {
    let dir = Path::new(HYMNALS).join("christmas-carols-new-and-old");
    let m = HymnalManifest::load(&dir.join("manifest.yaml")).unwrap();
    assert_eq!(m.scan.pages, 196);
}

#[test]
fn every_scan_matches_its_manifest() {
    for dir in Hymnals::dirs() {
        let m = HymnalManifest::load(&dir.join("manifest.yaml")).unwrap();
        match Inventory::take(&m, &dir) {
            Ok(report) => assert!(
                report.is_clean(),
                "{}: {:?}",
                dir.display(),
                report.mismatches
            ),
            Err(IngestError::PdfinfoMissing) => {
                eprintln!("SKIP (pdfinfo unavailable)");
                return;
            }
            Err(e) => panic!("{}: {e}", dir.display()),
        }
    }
}
