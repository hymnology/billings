# EPIC-07: Hymnal Ingestion — scan & import (INGEST)

## Context

The corpus has to come from somewhere. Christoph collects **public-domain
hymnals** — physical books and scans — and each one is a trove of exactly the
triple this kernel models: texts, tunes, arrangements, already paired and
indexed by the hymnal's own metadata system. This EPIC builds the road from
*scanned page* to *reviewed YAML corpus files*.

Honesty up front: **OMR (optical music recognition) on 19th-century
engravings is imperfect**, and OCR on fraktur-adjacent or worn type is too.
This pipeline is therefore designed around a human review loop, provenance
on every emitted file, and a measured triage rate — not around pretending
automation will be clean.

Split of concerns (the purity seam inside this EPIC):

- **Pure, in the kernel** (feature `import-musicxml`): MusicXML *string* →
  `Tune`/`Arrangement` mapping. Bytes in, values out, opaque errors — the
  same seam pattern as EPIC-04.
- **Impure, in `crates/hymn-ingest`**: scanning, OMR/OCR tool orchestration,
  file wrangling, review queue, YAML emission.

Not in scope: copyright *clearance tooling* (policy lives in EPIC-00 2b;
this EPIC records provenance and PD basis per item), a review web UI
(v1 review is filesystem + rendered PDFs side-by-side; EPIC-11 may grow a
UI later), audio.

---

## Status

| Component | Status |
|---|---|
| Kernel `import-musicxml` feature (pure mapping) | Planned |
| hymn-ingest crate + pipeline skeleton | Planned |
| Hymnal inventory manifest format | Planned |
| OMR stage (Audiveris orchestration) | Planned |
| OCR stage (texts & hymnal indices) | Planned |
| Review queue & triage metrics | Planned |
| Golden set: 10 hand-verified hymns | Planned |

---

## Goals

- **A repeatable pipeline**: hymnal scans in → candidate YAML + review
  artifacts out, idempotent per (hymnal, page, tool-versions).
- **Provenance on everything**: every emitted corpus file carries which
  hymnal, which page, which scan (hash), which tool produced it, and its PD
  basis — machine-checkable by EPIC-03's `validate` (`RightsIncoherent`).
- **The hymnal's own metadata harvested**: its indices (first-line, tune,
  metrical) are *data about pairings* — OCR them into candidate pairing
  records, not just the music pages.
- **Measured quality**: a triage metric (% of items needing hand-correction,
  by stage) reported per hymnal run, so effort goes where the numbers say.

## Scope

- Input: PDF or per-page image scans of hymnals whose PD status Christoph
  attests in the inventory manifest.
- OMR tool v1: **Audiveris** (best open-source option; emits MusicXML).
  The pipeline treats OMR as a replaceable stage — tool name + version are
  pipeline config and provenance fields, not code assumptions.
- OCR tool v1: **tesseract** for text blocks and index pages.
- Every automated emission lands in `corpus-incoming/`, never `corpus/`.
  Promotion to `corpus/` is a human act, recorded in the file's provenance
  (`reviewed-by`, date).
- The **golden set**: the first 10 hymns of the first hymnal are done fully
  by hand to calibrate — they become both corpus seed and the pipeline's
  accuracy benchmark.

---

## Design

### Kernel side: `import::musicxml` (feature-gated, pure)

`crates/hymn-kernel/src/import/musicxml.rs` (new):

```rust
pub fn tune_from_musicxml(xml: &str) -> Result<ImportedSetting, ImportError>;

/// OMR output rarely separates tune-identity from arrangement; the mapper
/// returns both candidates and lets review decide the split.
pub struct ImportedSetting {
    pub melody: Melody,               // top voice
    pub voicing: Option<Voicing>,     // if multi-voice recognized
    pub key: Option<Key>, pub time: Option<TimeSig>,
    pub confidence: ImportNotes,      // warnings, ambiguities — data, not logs
}
pub struct ImportError(/* opaque, same pattern as CodecError */);
```

The XML crate (e.g. `roxmltree` — small, no-copy, well-maintained; decided
at 0a like EPIC-04's crate decision) is optional, feature-only, banned from
the default graph.

### `crates/hymn-ingest`: the pipeline

```rust
pub struct HymnalManifest {       // hymnals/<slug>/manifest.yaml
    pub slug: String, pub title: String, pub year: u16,
    pub publisher: String, pub pd_basis: String,   // Christoph's attestation
    pub scan: ScanInfo,           // source, dpi, page count, sha256 per page
}

pub enum Stage { Inventory, Segment, Omr, Ocr, Map, Emit, Review }
pub struct StageReport { pub stage: Stage, pub ok: u32, pub flagged: u32, /* … */ }

pub fn run(manifest: &HymnalManifest, cfg: &PipelineCfg)
    -> Result<Vec<StageReport>, PipelineError>;
```

Stage sketch: **Segment** (split pages into hymn-numbered regions — hymnals
are blessedly regular; heuristics + manual override map),
**Omr** (Audiveris per region → MusicXML), **Ocr** (tesseract per text/index
region), **Map** (kernel import + text assembly → candidate aggregates),
**Emit** (EPIC-04 codec → `corpus-incoming/`, provenance attached, plus an
EPIC-06 rendered PDF of the *recognized* music for side-by-side review),
**Review** (triage list sorted by confidence; promotion tooling:
`hymn-ingest promote <id> --reviewed-by cd`).

Rationale for the side-by-side render: the fastest OMR check a musician can
do is *look at the two scores*. The pipeline mass-produces that comparison —
scanned original next to re-engraved recognition — which is also, quietly,
the whole system's first end-to-end exercise (scan → kernel → LilyPond →
PDF).

### Index harvesting

Hymnal index pages OCR into **candidate pairing records** (text-incipit ↔
tune-name ↔ hymn-number) and metrical-index entries. These cross-check the
per-page recognition ("page 213's tune should be AZMON per the index") —
the hymnal's own metadata system audits our recognition of it.

---

## Work Items

### Phase 0 — Decisions & scaffold

- [ ] **0a.** Choose XML crate for the kernel mapper; record decision;
      update `deny.toml` bans accordingly. Crate scaffold + workspace
      membership for `hymn-ingest`.
- [ ] **0b.** `HymnalManifest` + inventory command over the first real
      hymnal from the collection (Christoph picks — ideally the Christmas
      one, for the EPIC-11 story).

### Phase 1 — The golden set (by hand)

- [ ] **1a.** Hand-author 10 hymns from that hymnal into `corpus/` (schema
      from EPIC-04), full provenance. These are the benchmark and the demo
      corpus.

### Phase 2 — Pure mapper

- [ ] **2a.** `tune_from_musicxml` against MusicXML fixtures (checked-in
      strings, including Audiveris-flavored quirks). Tests: melody, SATB
      voicing, key/time; ambiguity lands in `ImportNotes`, not errors.

### Phase 3 — Pipeline stages

- [ ] **3a.** Segment + Omr + Ocr orchestration (process spawning lives
      here; tool presence detected, skipped-loudly like EPIC-06).
- [ ] **3b.** Map + Emit with provenance; side-by-side review PDF via
      hymn-render.
- [ ] **3c.** Index harvesting → candidate pairings; cross-check report.

### Phase 4 — Measurement

- [ ] **4a.** Run the full pipeline over the golden-set pages; score
      recognition against the hand-authored truth; publish the triage
      metric in this EPIC's corrigendum. **The number decides Phase 5**
      (tune thresholds / swap tools / accept manual-heavy flow).

---

## Test Plan

- Pure mapper: fixture-driven, always-on, in the kernel's suite.
- Pipeline: stage-level tests with tool stubs; integration behind tool
  detection.
- The golden set as ground truth — recognition accuracy is a *reported
  metric*, not a pass/fail test (honesty rule: publish the real number).

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/import/musicxml.rs` | pure MusicXML mapping |
| `crates/hymn-ingest/src/*` | manifest, stages, review queue |
| `hymnals/<slug>/manifest.yaml` | per-hymnal inventory + attestation |
| `corpus-incoming/` vs `corpus/` | machine output vs reviewed truth |

## Reuse (do NOT recreate)

- EPIC-04 codec for all emission; EPIC-06 render for review PDFs; EPIC-03
  `validate` as the promotion gate (`RightsIncoherent`, alignment checks).

## Compatibility

- **Preserves** kernel purity (mapper is feature-gated, string-in).
  **Adds** `import-musicxml` feature + hymn-ingest crate. **Breaks** nothing.

## Dependencies

- **Blocks:** corpus growth for EPIC-08/09/11.
- **Built on:** EPIC-02, EPIC-03, EPIC-04, EPIC-06.
- **Related:** hymnary.org's DNAH metadata conventions — a manual
  cross-reference source during review, not an API dependency.

## Verification

```bash
cargo test --features import-musicxml          # pure mapper
cargo check --no-default-features --lib        # feature stays out of default
cargo test -p hymn-ingest
cargo run -p hymn-ingest -- run hymnals/<first>/manifest.yaml --through map
```

Exit criteria:

1. Golden set: 10 reviewed hymns in `corpus/`, validating clean.
2. Pipeline runs end-to-end on the first hymnal; triage metric published.
3. Every `corpus/` file names its page, scan hash, PD basis, and reviewer.
