# Melodic-Incipit Index Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every composed `Hymnal` carries a melodic-incipit index (scale-degree code → tunes, each with its contour), and `Lily::book` prints it as a page when the plan sets `print-melodic-index: true`.

**Architecture:** Pure `hymn-kernel` change. `Indices::build` derives the new index from each entry's tune melody using the existing `DegreeIncipit::of` and `Contour::of`. A plan flag is copied onto `Hymnal` and read by the book engraver. The YAML plan form learns one optional key.

**Tech Stack:** Rust 2024 workspace, `serde` / `serde_yaml` (codec feature), LilyPond text output.

**Spec:** `docs/superpowers/specs/2026-12-18-melodic-incipit-index-design.md`

## Global Constraints

- Pure kernel: no I/O, no new dependencies.
- No free functions: every function in an `impl` block, helpers called as `Self::name` (`make no-free-fns` must pass).
- Unit tests live in the file they test (`#[cfg(test)] mod tests`). Name new tests after the module path of the element under test, e.g. `hymnal_indices_build_melodic_…`.
- Print switch is off by default; with it off, `Lily::book` output is byte-identical to today (`tests/golden/seed_booklet.ly` unchanged).
- Existing YAML plans (`corpus/hymnals/seed-booklet.yaml`) parse unchanged and re-serialize without the new key.
- The executor never runs a state-changing git command. Each "Commit" step means: stop and hand the user the exact `git add <files>` + `git commit -m "…"` block (ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).
- Gate for every task: `make ci` green.

## Review Focus

1. Two *different* tunes with identical incipits → one row, both tunes listed separately, never merged into one tune (anti-goal). Test in Task 2.
2. A melody shorter than 15 lyric notes → row prints only the notes it has; no empty trailing group. Test in Task 2.
3. Phrase lengths summing past the incipit length → last group is cut at the incipit's end. Test in Task 2.
4. One tune used by two hymns under `XrefPolicy::CrossReference` vs `Omit` → one tune entry; numbers `[1, 2]` vs `[1]`. Test in Task 2.
5. A tune name with quotes/backslashes on the printed page → escaped through `Lily::quoted`, page still well-formed. Test in Task 3.

---

### Task 1: The plan switch

**Files:**
- Modify: `crates/hymn-kernel/src/hymnal/mod.rs:72-81` (`HymnalPlan`), `:121-128` (`Hymnal`), `:235` (`Hymnal::compose` return)
- Modify: `crates/hymn-kernel/src/codec/form.rs:640-705` (`HymnalPlanForm`)
- Modify (struct literals gain the field): `hymnal/indices.rs:339`, `hymnal/mod.rs:278,329,381`, `codec/yaml.rs:198`, `engrave/book.rs:167`
- Modify: `CHANGELOG.md` `[Unreleased]`

**Interfaces:**
- Produces: `HymnalPlan::print_melodic_index: bool`; `Hymnal::print_melodic_index: bool` (copied from the plan by `compose`); YAML key `print-melodic-index` (kebab-case, optional, default `false`, omitted when `false`).

- [ ] **Step 1: Write the failing tests**

In `hymnal/mod.rs` tests:

```rust
#[test]
fn hymnal_compose_copies_print_melodic_index() {
    // Build a plan with print_melodic_index: true (reuse the file's fixture plan).
    // assert!(hymnal.print_melodic_index);
    // And with false: assert!(!hymnal.print_melodic_index);
}
```

In `codec/yaml.rs` tests:

```rust
#[test]
fn codec_yaml_hymnal_plan_print_melodic_index_round_trips() {
    // "…\ncross-reference: omit\nprint-melodic-index: true\n" parses to a plan
    // with print_melodic_index == true, and Yaml::hymnal_plan_to_string of it
    // contains "print-melodic-index: true".
}

#[test]
fn codec_yaml_hymnal_plan_without_print_melodic_index_defaults_off() {
    // The seed-booklet YAML text (no key) parses with print_melodic_index == false,
    // and re-serializes with no "print-melodic-index" substring.
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p hymn-kernel --all-features print_melodic_index`
Expected: compile error, no field `print_melodic_index`.

- [ ] **Step 3: Implement**

- Add `pub print_melodic_index: bool` to `HymnalPlan` (doc: "Print the melodic-incipit index page in the book. The index data is always built.") and to `Hymnal`; `compose` copies it.
- In `HymnalPlanForm`: `#[serde(default, skip_serializing_if = "core::ops::Not::not")] print_melodic_index: bool`, mapped both ways in `to_domain` / `from_domain`.
- Add `print_melodic_index: false` to every other struct literal listed above.
- `CHANGELOG.md` `[Unreleased]`: add an "Added — EPIC-12 4c: melodic-incipit index" heading with a "Breaking" note: `HymnalPlan`, `Hymnal` (and in Task 2, `Indices`) gain public fields, so struct-literal construction must add them.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p hymn-kernel --all-features` then `make ci`
Expected: all pass; `corpus_roundtrip` and `golden_seed_booklet` unchanged.

- [ ] **Step 5: Commit** (hand the user the block)

`git add crates/hymn-kernel/src/hymnal/mod.rs crates/hymn-kernel/src/hymnal/indices.rs crates/hymn-kernel/src/codec/form.rs crates/hymn-kernel/src/codec/yaml.rs crates/hymn-kernel/src/engrave/book.rs CHANGELOG.md` — message: "Add print-melodic-index switch to hymnal plans".

---

### Task 2: The melodic index data

**Files:**
- Modify: `crates/hymn-kernel/src/hymnal/indices.rs` (types next to `MetricalRow`; field on `Indices`; build in `Indices::build`; helpers in the second `impl Indices`; tests)
- Modify: `CHANGELOG.md` (add `Indices::melodic` to the Task 1 note)

**Interfaces:**
- Consumes: `crate::classify::identity::{DegreeIncipit, Degree, Contour}` (`DegreeIncipit::of(&Melody)`, `.degrees() -> &[Degree]`, `Degree { degree: u8, octave: i8 }`, `Contour::of(&Melody)`); `Melody::lyric_capacity() -> Vec<u8>`; `e.hymn.tune().melody`, `e.hymn.tune().name`.
- Produces:

```rust
pub struct MelodicRow {
    pub incipit: DegreeIncipit,
    /// Lyric notes per phrase of the row's lowest-numbered tune (for print grouping).
    pub phrase_lengths: Vec<u8>,
    pub tunes: Vec<MelodicTune>,
}
pub struct MelodicTune {
    pub name: String,
    pub contour: Contour,
    pub numbers: Vec<HymnNumber>,
}
impl MelodicRow { pub fn grouped(&self) -> String }
// Indices gains: pub melodic: Vec<MelodicRow>
```

All derive `Clone, PartialEq, Eq, Debug` like `MetricalRow`.

- [ ] **Step 1: Write the failing tests** (in `indices.rs` tests; build synthetic incipits with `"…".parse::<DegreeIncipit>()`)

```rust
#[test]
fn hymnal_indices_incipit_cmp_orders_degree_then_octave_then_prefix() {
    // "1-2" < "1-3"; "5D" < "5" < "5U"; "1-2" < "1-2-3"; "2" > "1-7-7".
}

#[test]
fn hymnal_indices_melodic_row_grouped_splits_by_phrase() {
    // incipit "1-1-2-3-1-3-4-5-5-4", phrase_lengths [5, 5] → "11231 34554"
    // incipit "5-1-7D-6",            phrase_lengths [3, 4] → "517D 6"   (Review Focus 2)
    // incipit "1-2-3",               phrase_lengths [2, 8, 8] → "12 3"  (Review Focus 3)
    // phrase_lengths [0, 3] skips the empty phrase → "123"
}

#[test]
fn hymnal_indices_build_melodic_lists_seed_tunes_in_incipit_order() {
    // Fixture::book_two(): two rows; each row.incipit == DegreeIncipit::of(&tune.melody)
    // for AZMON / WINCHESTER OLD; rows are in incipit_cmp order; each
    // tune.contour == Contour::of(&tune.melody); phrase_lengths == melody.lyric_capacity().
}

#[test]
fn hymnal_indices_build_melodic_keeps_distinct_tunes_with_equal_incipits() {
    // Review Focus 1: a second Tune = Tune::azmon() with name changed to "AZMON II"
    // (paired with HymnText::amazing_grace()) → one row, tunes ["AZMON", "AZMON II"].
}

#[test]
fn hymnal_indices_build_melodic_honors_xref_policy() {
    // Review Focus 4: two hymns on AZMON (Fixture::ag("a"), ag("b")).
    // CrossReference → the AZMON tune's numbers == [1, 2]; Omit → [1].
}

#[test]
fn hymnal_indices_build_melodic_skips_empty_incipits() {
    // A tune whose melody has no lyric-bearing notes yields no row.
    // If no such hymn can pass Hymn::pair, test the helper that collects rows
    // with a hand-built entry list instead, and say so in a comment.
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p hymn-kernel hymnal_indices_`
Expected: compile errors (`MelodicRow`, `incipit_cmp`, `melodic` unknown).

- [ ] **Step 3: Implement**

- `fn incipit_cmp(a: &DegreeIncipit, b: &DegreeIncipit) -> core::cmp::Ordering` on `Indices`: compare the slices of `(degree, octave)` lexicographically (slice ordering already puts a prefix first).
- In `Indices::build`: for each entry compute `DegreeIncipit::of`; skip if `degrees()` is empty; collect `(incipit, tune name, contour, number, lyric_capacity)`. Group by equal incipit; inside a row, group by tune name (sorted with `Self::sort_key`, then name, numbers ascending, de-duplicated — same rules as `build_rows`); a tune's `contour` comes from its first occurrence. `phrase_lengths` comes from the lowest-numbered entry in the row. Under `XrefPolicy::Omit` truncate each tune's `numbers` to 1. Sort rows with `incipit_cmp`.
- `MelodicRow::grouped`: walk `phrase_lengths`, taking that many degrees (as `Degree::to_string`, concatenated) per group until the degrees run out; skip empty groups; join groups with one space.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p hymn-kernel hymnal_indices_` then `make ci`
Expected: PASS; `golden_seed_booklet` still unchanged (data only, no print yet).

- [ ] **Step 5: Commit** (hand the user the block)

`git add crates/hymn-kernel/src/hymnal/indices.rs CHANGELOG.md` — message: "Build melodic-incipit index with contours in every hymnal".

---

### Task 3: The printed page, docs

**Files:**
- Modify: `crates/hymn-kernel/src/engrave/book.rs:101` (call site), `:109-134` (share the tune-line helper), tests
- Create: `crates/hymn-kernel/tests/golden/seed_booklet_melodic.ly`
- Modify: `docs/EPIC-12_Classification_And_Identity.md` (tick 4c), `BACKLOG.md` (EPIC-12 row and "Chore / deferred phases": 4c done; note Phase 5 backlog 5a–5r), `CHANGELOG.md`

**Interfaces:**
- Consumes: `Hymnal::print_melodic_index` (Task 1); `Indices::melodic`, `MelodicRow::grouped`, `MelodicTune { name, numbers }` (Task 2); `Lily::quoted`.
- Produces: private `Lily::melodic_index_bookpart(hymnal: &Hymnal) -> String`; private `Lily::index_tune_line(label: &str, numbers: &[HymnNumber]) -> String` used by both index pages.

- [ ] **Step 1: Write the failing tests** (in `book.rs` tests; add a fixture `Fixture::seed_booklet_melodic()` = seed booklet with `print_melodic_index: true`)

```rust
#[test]
fn engrave_book_melodic_index_page_only_when_switched_on() {
    // off: !src.contains("Melodic Index")
    // on:  src.contains("title = \"Melodic Index\""), and the page comes after
    //      "Metrical Index" (index_of comparison), and contains
    //      format!("\\bold {}", Lily::quoted(&row.grouped())) for each row.
}

#[test]
fn engrave_book_melodic_index_escapes_tune_names() {
    // Review Focus 5: a hymnal whose AZMON tune is renamed `AZ"MON\` with the
    // switch on → the page contains Lily::quoted(r#"AZ"MON\"#) and no raw `AZ"MON\`.
}

#[test]
fn engrave_book_golden_seed_booklet_melodic() {
    let golden = include_str!("../../tests/golden/seed_booklet_melodic.ly");
    let src = Lily::book(&Fixture::seed_booklet_melodic(), &BookOptions::default());
    assert_eq!(src.as_str().trim_end(), golden.trim_end());
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p hymn-kernel engrave_book_`
Expected: FAIL (no page; golden file missing).

- [ ] **Step 3: Implement**

- `metrical_index_bookpart` keeps its exact output, but builds tune lines with `Self::index_tune_line`.
- `melodic_index_bookpart`: same frame as the metrical page with `title = "Melodic Index"`; per row `\line { \bold <quoted grouped> }`, then one `index_tune_line` per tune. Contours are not printed.
- In `Lily::book`, after the metrical bookpart: append the melodic bookpart only if `hymnal.print_melodic_index`.
- Write the golden: print `Lily::book(&seed_booklet_melodic, &default)` to the golden path once, read it, check it equals `seed_booklet.ly` plus only the new page. If `lilypond` is installed, run `lilypond -o "$SCRATCH" crates/hymn-kernel/tests/golden/seed_booklet_melodic.ly` and expect exit 0; if not, say it was skipped.
- Docs: tick EPIC-12 4c (`- [x]`); update `BACKLOG.md` as listed; finish the CHANGELOG entry.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p hymn-kernel engrave_book_` then `make ci`
Expected: PASS; `golden_seed_booklet` still byte-identical.

- [ ] **Step 5: Commit** (hand the user the block)

`git add crates/hymn-kernel/src/engrave/book.rs crates/hymn-kernel/tests/golden/seed_booklet_melodic.ly docs/EPIC-12_Classification_And_Identity.md BACKLOG.md CHANGELOG.md` — message: "Print melodic-incipit index page when the plan asks (EPIC-12 4c)".
