# EPIC-08: Persistence & Search — hymn-store (STORE)

## Context

The corpus (EPIC-04/07) is YAML files in git: canonical, reviewable,
diffable. That is the **source of truth and it stays that way**. What files
can't do is answer questions fast: *every CM text*, *all texts sung to
AUSTRIA*, *full-text search over incipits*, *the metrical index as a query*.
This EPIC adds `crates/hymn-store` — a database **index derived from the
corpus, rebuildable at any time, authoritative for nothing**.

That one design decision (files canonical, DB derived) dissolves the classic
sync problem: there is no write-back, no migration anxiety, no dual-truth.
`hymn-store rebuild` from a corpus checkout is always correct.

The kernel is untouched: no repository trait lives in it. A port trait in
the kernel would grow the pure surface to serve one adapter — backwards.
`hymn-store` defines its own API *in terms of kernel types*.

Not in scope: Postgres (schema kept portable, but v1 is SQLite only),
storing rendered artifacts (re-render from domain data, EPIC-06), sync/CRDT
anything, a server (EPIC-11 embeds or wraps this).

---

## Status

| Component | Status |
|---|---|
| Crate scaffold + rusqlite ban scoping | Planned |
| Schema: aggregates + relations + provenance | Planned |
| `rebuild` (corpus → DB) | Planned |
| Typed queries (by meter, tune, topic, scripture) | Planned |
| FTS5 full-text (incipits, lyrics, names) | Planned |
| The metrical index as a query | Planned |
| Staleness detection (corpus hash) | Planned |

---

## Goals

- **`rebuild(corpus_dir) -> StoreReport`**: parse every corpus file with the
  EPIC-04 codec, `validate` with EPIC-03, load; report (not silently skip)
  invalid files.
- **The hymnal metadata system as queries**: text↔tune graph traversal both
  directions, arrangements per tune, metrical lookup (`texts_in(meter)`,
  `tunes_with_capacity(meter)` — the *pairing suggestion* query), topical
  and scriptural lookup.
- **Search**: FTS5 over incipits, full lyric text, tune names, credits.
- **Staleness honesty**: the DB records the corpus content hash it was built
  from; queries can assert freshness.

## Scope

- SQLite via `rusqlite` (bundled); one file DB; schema versioned by an
  integer pragma — a version bump means *rebuild*, not migrate (derived
  data's privilege).
- Ids are the corpus slugs (EPIC-01/02 newtypes at the API, TEXT in SQL).
- Row → value goes through the same YAML codec (store the canonical YAML
  per aggregate alongside indexed columns): one deserialization path, zero
  drift between file-loaded and DB-loaded values.

---

## Design

### Gate ripple (`deny.toml`)

`rusqlite` is on the banned list (`deny.toml:26`) to keep it out of the
*kernel's* graph. Scope the ban so `hymn-store` may use it:

```toml
deny = [
  { name = "rusqlite", wrappers = ["hymn-store"] },
  # …
]
```

The kernel-purity CI job (`--no-default-features -p hymn-kernel`) is
unaffected; the tree assertion still proves the kernel's graph is clean.

### API sketch

`crates/hymn-store/src/lib.rs` (new):

```rust
pub struct Store { /* rusqlite::Connection */ }

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError>;
    pub fn rebuild(&mut self, corpus: &CorpusSnapshot) -> Result<StoreReport, StoreError>;

    // The metadata system, as queries:
    pub fn texts_in_meter(&self, m: &Meter) -> Result<Vec<TextSummary>, StoreError>;
    pub fn tunes_for_text(&self, id: &TextId) -> Result<Vec<TuneSummary>, StoreError>;
    pub fn texts_for_tune(&self, id: &TuneId) -> Result<Vec<TextSummary>, StoreError>;
    pub fn arrangements_of(&self, id: &TuneId) -> Result<Vec<ArrangementSummary>, StoreError>;
    pub fn pairing_candidates(&self, id: &TextId) -> Result<Vec<TuneSummary>, StoreError>;
    pub fn search(&self, q: &str) -> Result<Vec<Hit>, StoreError>;

    pub fn text(&self, id: &TextId) -> Result<Option<HymnText>, StoreError>;
    // …tune(), arrangement(), pairing() — full values via stored YAML
}
```

`CorpusSnapshot` (a listing of relative-path → content string) is built by
the caller — the store consumes *strings*, so its own tests run on in-memory
snapshots and the corpus-directory walking lives in one small helper.

### Schema sketch

Tables: `texts`, `tunes`, `arrangements`, `pairings` (each: slug PK, indexed
metadata columns, `yaml` TEXT canonical), `meters` (signature → normalized
key so CM and 8.6.8.6 collide correctly, reusing kernel equality),
`credits`, `topics`, `scripture_refs` (join tables), `fts` (FTS5 virtual
table), `meta` (schema version, corpus hash, built-at).

---

## Work Items

### Phase 0 — Scaffold & ban scoping

- [ ] **0a.** Crate + membership; `deny.toml` wrappers scoping; CI proves
      both (deny check green *and* kernel tree still clean).

### Phase 1 — Schema & rebuild

- [ ] **1a.** Schema DDL + `open`/version pragma. Tests: fresh open, wrong
      version refuses with `RebuildRequired`.
- [ ] **1b.** `rebuild` over an in-memory snapshot of the seed corpus.
      Tests: counts match, invalid file lands in `StoreReport::rejected`
      with its `validate` violations, corpus hash recorded.

### Phase 2 — Queries

- [ ] **2a.** Graph + metrical queries (the six above). Tests against the
      seed corpus: `texts_in_meter(CM)` finds both fixtures;
      `pairing_candidates` excludes already-paired; meter-alias collision
      test (query by `8.6.8.6`, find `CM`-declared).
- [ ] **2b.** FTS5 search. Tests: incipit hit, lyric-body hit, tune-name
      hit, ranking sane (incipit > body).

### Phase 3 — Freshness & CLI

- [ ] **3a.** Staleness check + `hymn-store` bin (`rebuild`, `search`,
      `stats`). Integration: rebuild twice → idempotent.

---

## Test Plan

- Everything runs on in-memory SQLite + in-memory snapshots — fast, no
  fixtures-on-disk beyond the seed corpus already in git.
- Rejection path exercised with a deliberately broken YAML — pins "report,
  don't skip".
- Kernel-tree cleanliness after ban scoping — pins the gate ripple.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-store/src/lib.rs` | Store API |
| `crates/hymn-store/src/schema.rs` | DDL + version |
| `crates/hymn-store/src/bin/hymn-store.rs` | CLI |
| `deny.toml` | scoped rusqlite ban |

## Reuse (do NOT recreate)

- EPIC-04 codec — the *only* (de)serialization path, including row
  hydration.
- EPIC-03 `validate` — the rebuild gate; kernel `Meter` equality for the
  meter-key normalization.

## Compatibility

- **Preserves** kernel + corpus formats untouched. **Adds** hymn-store.
  **Breaks** nothing (derived data).

## Dependencies

- **Blocks:** EPIC-11 (the web queries this), EPIC-09's composition tooling
  ergonomics (optional — composition itself is pure).
- **Built on:** EPIC-04, EPIC-03; corpus seeded by EPIC-07.
- **Related:** EPIC-06 (artifacts deliberately not stored).

## Verification

```bash
cargo test -p hymn-store
cargo deny check bans                                    # scoped, still enforced
cargo tree --no-default-features -p hymn-kernel | grep -c rusqlite  # 0
cargo run -p hymn-store -- rebuild corpus/ && cargo run -p hymn-store -- search "shepherds"
```

Exit criteria:

1. Seed corpus rebuilds; all six query families proven against it.
2. Kernel graph provably rusqlite-free while hymn-store uses it.
3. A corrupted corpus file is reported with kernel violations, never
   half-loaded.
