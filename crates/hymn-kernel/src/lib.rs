//! # hymn-kernel
//!
//! The **pure domain kernel** for hymns and other choral music.
//!
//! One domain's logic — hymn texts, tunes, arrangements, the pairings between
//! them, and the hymnals composed from them — isolated so that it is:
//!
//! 1. **Pure** — every operation is a total function from values to values.
//!    No filesystem, network, clock, randomness, or environment access.
//! 2. **Delivery-agnostic** — the same kernel backs a CLI, a web hymnal,
//!    a database indexer, and a test harness, unchanged.
//! 3. **Pure by default** — `default = []`; serialization and convenience
//!    are opt-in features.
//! 4. **Narrow-boundaried** — a small transition surface that maps cleanly
//!    to a WIT world for cross-language use.
//!
//! The design and build order live in `docs/ROADMAP.md` and the `docs/EPIC-*`
//! series. Nothing is implemented yet beyond this scaffold: the modules below
//! arrive kata by kata (EPIC-01 text, EPIC-02 tune & arrangement, EPIC-03
//! pairing, …).
//!
//! ## The founding constraint
//!
//! This project descends from `christmassongbook.net` (late 1990s), whose
//! music playback died with the proprietary Beatnik browser plugin. The
//! kernel exists so that the *music* — the domain — outlives every renderer,
//! plugin, format, and framework it is ever delivered through.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

// Modules land with their EPICs:
pub mod classify;
pub mod common; //       shared vocabulary: Slug, Credit, SourceRef, Rights
pub mod engrave; //      EPIC-05: pure Hymn -> LilyPond source
pub mod hymn; //         EPIC-03: pairing (text ⋈ tune @ arrangement), validation
pub mod text; //         EPIC-01: HymnText, Meter, Stanza, attribution
pub mod tune; //         EPIC-02: Tune, Arrangement, notation, transposition //     EPIC-12: textures, incipit/contour identity, matching

pub mod hymnal; //       EPIC-09: composition, numbering plans, indices

#[cfg(feature = "codec-yaml")]
pub mod codec; //        EPIC-04: YAML codec (feature-gated, opaque errors)

#[cfg(feature = "import-musicxml")]
pub mod import; //       EPIC-07: MusicXML -> melody and voices (feature-gated)
