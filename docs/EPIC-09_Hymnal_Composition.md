# EPIC-09: Hymnal Composition & Indices (BOOK)

## Context

Everything so far handles hymns one at a time. But the project's stated end
is **hymnals** — curated books, on paper or on the web, including *custom*
hymnals a user assembles. A hymnal is not a list of hymns: it has sections,
a numbering plan, duplicate-tune policies, and above all its **indices** —
first-line, tune-name, metrical, author/composer, topical, scriptural. Those
indices *are* the hymnal metadata system this domain keeps honoring; here
they become pure functions.

This kata is pure kernel, back in `hymn-kernel` (`src/lib.rs:38`,
`pub mod hymnal` placeholder): composition consumes aggregates and pairing
records and produces a `Hymnal` **value**. Rendering that value (a LilyPond
book, a website) stays downstream (EPIC-05 extension here, EPIC-06/11
delivery).

Not in scope: persistence of hymnal definitions (they're corpus files —
one schema addition, this EPIC extends EPIC-04's schema), liturgical
calendar planning (a future EPIC if wanted), engraving page-imposition
details beyond LilyPond book structure.

---

## Status

| Component | Status |
|---|---|
| `Hymnal`/`Section`/`Entry` aggregates | Planned |
| Numbering plans | Planned |
| `compose()` + violation taxonomy | Planned |
| The six indices as pure functions | Planned |
| Hymnal definition schema (EPIC-04 extension) | Planned |
| Book engraving (EPIC-05 extension) | Planned |

---

## Goals

- **`compose(plan, entries) -> Result<Hymnal, ComposeError>`** — a total
  function from a hymnal *plan* (sections, ordering, numbering policy) and
  realized hymns to a numbered, indexed book value.
- **Numbering plans** as first-class strategy values: sequential,
  per-section blocks, preserve-source-numbers (for a facsimile-style
  re-issue of a scanned hymnal).
- **All six classic indices** generated, deterministically ordered, from
  the composed book alone.
- **Custom hymnals cheap**: the same `compose` serves the scholarly
  re-issue and a user's twelve-carol Christmas booklet (the EPIC-11 flow).

## Scope

- An `Entry` wraps a realized `Hymn` (EPIC-03) plus book-local data: number,
  section, display title override.
- Duplicate policy: same text under two tunes, or same tune under two
  texts, is *legal and common* (that's the domain dynamic) — the plan says
  whether to cross-reference ("see also No. 213") in indices.
- Index sort orders are locale-simple v1 (Unicode code-point with
  documented case/article folding — "The"/"A" dropped for first-lines);
  proper collation is an adapter concern later, noted not smuggled.
- Metrical index groups by kernel `Meter` equality (aliases collide
  correctly for free, per EPIC-01).

---

## Design

### `hymnal` module

`crates/hymn-kernel/src/hymnal/mod.rs` (new):

```rust
pub struct HymnalPlan {
    pub title: String,
    pub sections: Vec<SectionPlan>,     // name + ordered HymnIds
    pub numbering: NumberingPlan,
    pub cross_reference: XrefPolicy,
}

pub enum NumberingPlan {
    Sequential { start: u16 },
    SectionBlocks { starts: Vec<u16> },       // e.g. 1, 100, 200
    PreserveSource,                            // numbers from provenance
}

pub struct Hymnal {
    pub title: String,
    pub sections: Vec<Section>,   // Section { name, entries: Vec<Entry> }
    pub indices: Indices,
}
pub struct Entry { pub number: HymnNumber, pub hymn: Hymn, /* overrides */ }

pub struct Indices {
    pub first_line: Vec<IndexRow>,   // also covers titles
    pub tune_name: Vec<IndexRow>,
    pub metrical: Vec<MetricalRow>,  // Meter -> tune names -> numbers
    pub authors: Vec<IndexRow>,      // authors & translators
    pub composers: Vec<IndexRow>,    // composers & arrangers
    pub topical: Vec<IndexRow>,
    pub scriptural: Vec<IndexRow>,
}

pub fn compose(plan: &HymnalPlan, hymns: Vec<Hymn>)
    -> Result<Hymnal, ComposeError>;

pub enum ComposeError {
    UnknownHymn(HymnId), DuplicateNumber(HymnNumber),
    SectionEmpty(String), SourceNumberMissing(HymnId),
}
```

Rationale: indices live *inside* `Hymnal` — computed once at compose time,
part of the value — because a hymnal without its indices is not a hymnal,
and downstream renderers (print back-matter, web navigation) should never
recompute them differently.

### Schema extension (with EPIC-04's conventions)

`corpus/hymnals/<slug>.yaml`: the `HymnalPlan` in YAML — sections listing
pairing slugs, numbering plan, xref policy. Codec functions
`hymnal_plan_from_str`/`_to_string` join `codec::yaml`.

### Book engraving (EPIC-05 extension, lands here)

`engrave::book(hymnal: &Hymnal, opts: &BookOptions) -> LilySource` —
LilyPond `\book` with one `\bookpart` per entry (number + title as
headers), front matter (title page) and the indices as markup back matter.
Same purity, same golden-test regime.

---

## Work Items

### Phase 0 — Scaffold

- [ ] **0a.** Uncomment `pub mod hymnal`; ids, `HymnNumber`.

### Phase 1 — Compose

- [ ] **1a.** `HymnalPlan`/`NumberingPlan`/`compose` without indices.
      Tests: all three numbering plans; every `ComposeError` variant;
      determinism (same plan → same book).

### Phase 2 — Indices

- [ ] **2a.** first_line + tune_name + metrical. Tests: article folding
      ("A Mighty Fortress" under M), alias collision in metrical rows,
      duplicate-tune cross-references per policy.
- [ ] **2b.** authors/composers (role-merged, dated), topical, scriptural
      (book-chapter-verse ordering, not string ordering). Tests each.

### Phase 3 — Schema + book engraving

- [ ] **3a.** Hymnal plan codec (EPIC-04 pattern); seed
      `corpus/hymnals/seed-booklet.yaml` over the seed corpus.
- [ ] **3b.** `engrave::book` + goldens (booklet with 2 entries + metrical
      index page). EPIC-06's corpus example gains a `--book` mode —
      rendering the whole seed booklet to one PDF.

---

## Test Plan

- Numbering-plan matrix and error taxonomy — pins composition semantics.
- Index content tests against the seed corpus (known texts/tunes) — pins
  each index's ordering and folding rules as executable spec.
- Book golden — pins the printed shape; a layout change must flip it.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/hymnal/mod.rs` | plan, compose, Hymnal |
| `crates/hymn-kernel/src/hymnal/indices.rs` | the six index builders |
| `crates/hymn-kernel/src/engrave/book.rs` | \book emission |
| `corpus/hymnals/seed-booklet.yaml` | first composed hymnal |

## Reuse (do NOT recreate)

- `Meter` equality (EPIC-01) for metrical grouping; `Hymn` accessors
  (EPIC-03) for index rows; EPIC-05's escape/pitchname/header modules for
  book emission.

## Compatibility

- **Preserves** single-hymn engraving output byte-for-byte (book is a new
  entry point). **Adds** `hymnal` module + schema + `engrave::book`.
  **Breaks** nothing.

## Dependencies

- **Blocks:** EPIC-11 (custom-hymnal flow is `compose` in the browser).
- **Built on:** EPIC-01–05.
- **Related:** EPIC-08 (store queries help *choose* entries; composition
  itself never touches it).

## Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --lib
cargo run -p hymn-render --example render_corpus -- --book corpus/hymnals/seed-booklet.yaml
```

Exit criteria:

1. Seed booklet composes, all indices correct against hand-checked
   expectations, and renders to a single PDF with back-matter indices.
2. All numbering plans and compose errors under test.
3. Kernel purity gates still green (this EPIC adds zero dependencies).
