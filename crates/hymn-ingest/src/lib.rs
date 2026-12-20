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
//! Status: scaffold only (EPIC-07 Phase 0a). The manifest and inventory
//! command arrive in Phase 0b.
