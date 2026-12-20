//! # hymn-ingest — the hymnal ingestion pipeline (EPIC-07)
//!
//! A **deliberately impure** adapter crate. It turns scans of public-domain
//! hymnals into candidate corpus files: inventory, segment, OMR (Audiveris),
//! OCR (tesseract), map, emit, review. Every emitted file lands in
//! `corpus-incoming/`; promotion to `corpus/` is a human act.
//!
//! No music logic lives here. MusicXML → tune mapping is the kernel's
//! `import-musicxml` feature; YAML emission is the kernel's `codec-yaml`
//! feature; review PDFs come from `hymn-render`.
//!
//! Status: Phase 0b. The [`HymnalManifest`] (`hymnals/<slug>/manifest.yaml`)
//! and the Inventory stage, which checks that a scan is the one its manifest
//! pins. Run it with `hymn-ingest inventory <manifest.yaml>`.

pub mod error;
pub mod inventory;
pub mod manifest;

pub use error::IngestError;
pub use inventory::{Inventory, InventoryReport, Mismatch, Pdfinfo, ScanFacts};
pub use manifest::{HymnalManifest, ScanInfo};
