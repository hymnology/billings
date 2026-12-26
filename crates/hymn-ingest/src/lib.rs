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
//! Status: Phase 3c. The [`Pipeline`] checks the scan, reads its words, finds
//! the hymns, reads the book's own index ([`BookIndex`]), reads the music,
//! writes a [`Draft`] of each hymn, and makes review
//! pages with the scan beside the music. Run it with
//! `hymn-ingest run <manifest.yaml>`. When a person has corrected a draft,
//! `hymn-ingest promote <book>-<number>` moves it into `corpus/` ([`Promotion`]).
//! `hymn-ingest review <manifest.yaml>` makes the same pages for hymns that are in
//! `corpus/`. Each page plays its music ([`Player`]).
//! `hymn-ingest score <manifest.yaml>` compares what was read with the hymns of
//! the book that are in `corpus/` already ([`Score`]).

pub mod columns;
pub mod draft;
pub mod error;
pub mod index;
pub mod inventory;
pub mod lyrics;
pub mod manifest;
pub mod phrases;
pub mod picture;
pub mod pipeline;
pub mod player;
pub mod promote;
pub mod review;
pub mod roman;
pub mod score;
pub mod segment;
pub mod syllables;
pub mod tool;
pub mod toolbox;
pub mod verses;

pub use columns::Columns;
pub use draft::{Draft, Source};
pub use error::IngestError;
pub use index::{BookIndex, IndexEntry};
pub use inventory::{Inventory, InventoryReport, Mismatch, Pdfinfo, ScanFacts};
pub use lyrics::Lyrics;
pub use manifest::{HymnalManifest, IndexPages, ScanInfo};
pub use phrases::PhraseCutter;
pub use picture::{Picture, Turn};
pub use pipeline::{Pipeline, RunReport, Stage, StageReport};
pub use player::Player;
pub use promote::Promotion;
pub use review::Review;
pub use roman::Roman;
pub use score::{Ends, Golden, HymnScore, Score, Tally};
pub use segment::{PageHead, PageLook, Segment, SegmentOverride, SegmentPlan};
pub use syllables::Syllables;
pub use tool::{Tool, ToolOutput};
pub use toolbox::{MusicReader, Toolbox};
pub use verses::Verses;
