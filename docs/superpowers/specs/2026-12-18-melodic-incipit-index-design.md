# Melodic-incipit index — design (EPIC-12 Phase 4c)

Short design. Size: a small change, in `hymn-kernel` only.

## Intent

People use the index to find and classify hymn tunes by their opening notes.
One tune often exists in many versions; the index puts those versions near
each other so they are easy to organize.

## Goals

- A melodic-incipit index in every composed `Hymnal`: each row is a
  transposed scale-degree incipit (`DegreeIncipit`) and the tunes that have it.
- An optional printed page in the `\book` output, after the metrical index.
- Off by default in print. Existing books engrave the same as before.

## Non-goals

- No fuzzy or prefix grouping of near-versions (decided: sort only, for now).
- No interval strings, no Parsons-contour index.
- No change to `match_tune` or to the empty-incipit matching bug (tracked
  separately in `docs/TECHNICAL_DEBT.md`).

## Anti-goals

- Two different tunes must never merge into one row because they look alike.

## Approaches

- **A. Build the index only when the plan asks.** Matches the EPIC wording.
  But search and the web hymnal get no data unless the plan opted in.
- **B. Always build the index; the plan switch only adds the printed page.**
  Picked. The point is finding and classifying, so EPIC-08 (search) and
  EPIC-11 (web) always have the data. Cost is tiny. The book is unchanged
  unless asked. EPIC-12 4c's wording is updated to match.

Grouping (decided): **sort only.** Rows sort by incipit, note by note, so
versions that share their opening notes sit side by side. Identical incipits
share one row. Nothing else merges.

## Design

- `hymnal/indices.rs`: new `MelodicRow { incipit: DegreeIncipit, tunes: Vec<IndexRow> }`
  and a new field `Indices::melodic: Vec<MelodicRow>`, built in `Indices::build`.
  - One row per distinct `DegreeIncipit`; under it, tune names with their
    hymn numbers (`IndexRow`, via `build_rows`).
  - Honors `XrefPolicy` the same way the tune-name index does.
  - Sort key, per note: degree number (1–7), then octave (`D` < plain < `U`);
    a shorter incipit that is a prefix of a longer one sorts first.
    *(Builder's call; matches Hymn Tune Index practice.)*
  - Tunes whose incipit is empty (no lyric-bearing notes) are left out.
    *(Builder's call; avoids a meaningless empty row.)*
- `hymnal/mod.rs`: `HymnalPlan::print_melodic_index: bool` (default `false`),
  copied onto `Hymnal::print_melodic_index` by `Hymnal::compose` so the
  engraver can read it.
- `codec/form.rs`: `HymnalPlanForm` gets `print-melodic-index`, `#[serde(default)]`.
  Existing YAML plans parse unchanged; round-trip stays exact.
- `engrave/book.rs`: when `hymnal.print_melodic_index` is true, append a
  `\bookpart` after the metrical index: each row's incipit in human form
  (`5 1 7 6 5 …`), then tune name and numbers. Text goes through the existing
  escape helpers.

## Constraints

- Pure kernel: no I/O, no new dependencies.
- No free functions; every helper on a type (`make no-free-fns`).
- Unit tests in the file under test, named after the module path.
- `HymnalPlan`, `Hymnal` and `Indices` have public fields, so the new fields
  break struct-literal construction: note it in `CHANGELOG.md` `[Unreleased]`.

## Tests

- `indices.rs`: ordering (sort key incl. octave marks and prefixes), identical
  incipits share a row, `XrefPolicy` honored, empty incipits skipped, seed
  corpus rows.
- `form.rs`: plan YAML with and without `print-melodic-index` round-trips.
- `book.rs`: golden with the switch on (page present) and off (output
  unchanged from today).

## Left to the builder

- Exact page layout and markup of the printed index.
- Field and helper names beyond those above.
