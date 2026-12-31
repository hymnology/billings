# Hymn — Roadmap & EPIC Numbering Policy

Hymn is the practice of hardening one domain kernel — hymns and choral
music — kata by kata. Each EPIC below is one bounded kata: name the Things,
encode the Business Requirements, drive out the Business Logic test-first.

## Heritage

The founding inspiration is **christmassongbook.net** (late 1990s): Christmas
carols on the web with playback through the Beatnik browser plugin. The plugin
is dead; the repertoire endures. Hymn inverts that failure mode: a pure kernel
owns the music, and every delivery mechanism — LilyPond, PDF, SVG, MIDI, the
web — is a replaceable adapter. EPIC-11 closes the circle by rebuilding the
songbook on the kernel, plugin-free.

## The central domain dynamic

Hymnody is **many-to-many with versions**, and hymnals carry a whole metadata
system for it:

- One **text** sings to many **tunes** ("While Shepherds Watched" → WINCHESTER
  OLD, CRANBROOK, …); one tune carries many texts (AUSTRIA → "Glorious Things
  of Thee Are Spoken" and others).
- One tune exists in many **arrangements** — a specific harmonization, key,
  and voicing by an arranger.
- A hymnal **entry** is therefore a triple: *text ⋈ tune @ arrangement*, and
  the **metrical index** is the navigation instrument for the text↔tune graph.

The kernel models this as three aggregates (HymnText, Tune, Arrangement) plus
a pairing aggregate (Hymn). Getting this triple right is EPIC-01–03's job;
everything downstream consumes it.

## EPIC Numbering Policy

Local numbering (standalone repo, cardpack.rs-style): `EPIC-NN_Title_In_Snake_Case.md`
in `docs/`, `NN` zero-padded, sequential from the frontier. 00-series =
foundational/meta. The main run (01+) is features in rough build order.
Specials (sidequests, ramblings, backlog) park in the high band (66/79/95–999).
Sub-letters (`NNa`) mark children/tangents of a base EPIC.

## The series

| EPIC | Title | Crate(s) | Kind | Status |
|---|---|---|---|---|
| [00](EPIC-00_Domain_Kernel_Charter.md) | Domain Kernel Charter & Scaffold | workspace | meta | **Complete** (scaffold) |
| [01](EPIC-01_Hymn_Text_Domain.md) | Hymn Text Domain | hymn-kernel | pure kernel | **Done** (refrain-metre deferred) |
| [02](EPIC-02_Tune_And_Arrangement.md) | Tune & Arrangement | hymn-kernel | pure kernel | **Done** |
| [03](EPIC-03_Pairing_And_Validation.md) | Pairing & Validation (the Hymn aggregate) | hymn-kernel | pure kernel | **Done** |
| [04](EPIC-04_YAML_Codec.md) | YAML Codec & Corpus Schema | hymn-kernel (feature) | pure seam | **Done** |
| [05](EPIC-05_LilyPond_Transformation.md) | LilyPond Transformation | hymn-kernel | pure kernel | **Done** (goldens compile via EPIC-06) |
| [06](EPIC-06_Render_Adapter.md) | Render Adapter (PDF/SVG/MIDI) | hymn-render | adapter | **Done** |
| [07](EPIC-07_Hymnal_Ingestion.md) | Hymnal Ingestion (scan/OMR import) | hymn-ingest (+kernel feature) | adapter | **Done** (2026-12-26; 5b alpha) |
| [08](EPIC-08_Persistence.md) | Persistence & Search | hymn-store | adapter | Planned |
| [09](EPIC-09_Hymnal_Composition.md) | Hymnal Composition & Indices | hymn-kernel | pure kernel | **Done** |
| [10](EPIC-10_WIT_Boundary.md) | WIT Boundary & WASM Component | hymn-component | boundary | Planned |
| [11](EPIC-11_Web_Hymnal_Delivery.md) | Web Hymnal Delivery (the songbook reborn) | hymn-web | adapter | 🔒 Gated (design only) |
| [12](EPIC-12_Classification_And_Identity.md) | Classification & Identity (textures, incipits) | hymn-kernel | pure kernel | **Done** (kernel; 07/08/09 ripples pending) |
| [13](EPIC-13_Associated_Function_Convention.md) | Associated-Function Convention (no free functions) | hymn-kernel, hymn-render | refactor | **Done** (guard enforcing in CI) |
| [14](EPIC-14_Corpus_Files.md) | Corpus Files (PDF, SVG, PNG, MIDI for every hymn) | hymn-render | adapter | Planned |
| [66](EPIC-66_Kernel_Error_Traits.md) | *Sidequest:* kernel error types impl `std::error::Error` | hymn-kernel | pure kernel | **Done** |

## Dependency spine

```
00 charter
└─ 01 text ──┐
   02 tune ──┼─ 03 pairing ── 04 yaml ──┬─ 05 lilypond ── 06 render ─┐
             │                          ├─ 07 ingestion             │
             │                          └─ 08 store                 │
             └──────────────────────────── 09 composition ── 10 wit ┴─ 11 web
```

Build order = number order, with 07/08 parallelizable after 04, and 09
startable any time after 03. EPIC-12 (classification) also needs only
01–03 and pays off most if it lands *before* 07/08 harvest its dedup and
texture queries — slot it anywhere after 03. EPIC-11 stays design-gated
until 05, 06, 09, and 10 have shipped. EPIC-13 (no free functions) is a
cross-cutting refactor outside the spine; it landed before 07/08/10 so those
crates start on the `Type::method` API, and `make no-free-fns` keeps it so.

## Purity ledger

Pure (subject to the kernel gates): 01, 02, 03, 05, 09, 12, and the
codec/import seams of 04/07. Impure by design (adapters; gates do not apply): 06, 07's
pipeline, 08, 11. Boundary: 10 — where purity becomes *structural* (a
no-import WASM world cannot perform I/O it is not granted).
