# EPIC-01: Hymn Text Domain (TEXT)

## Context

The kernel is an empty scaffold: `crates/hymn-kernel/src/lib.rs:32-38` lists
`pub mod text` as a commented-out placeholder and nothing else. This EPIC is
the first domain kata: the **words** side of hymnody, modeled without any
reference to tunes, files, or formats.

The one dynamic that shapes everything (see `docs/ROADMAP.md`, "central
domain dynamic"): texts and tunes are independent, many-to-many-related
aggregates. So `HymnText` must stand entirely alone — addressable, meterable,
scannable — with pairing deferred to EPIC-03.

This EPIC does **not** model music (EPIC-02), does not serialize anything
(EPIC-04), and does not compute syllabification: **syllable breaks are data**,
authored in the corpus, because hyphenation is a locale/dictionary concern —
an adapter's job, not a total function of a string.

---

## Status

| Component | Status |
|---|---|
| `text` module scaffold + ids | **Done** — `TextId` slug validation, 11 tests |
| `Meter` (parse/display/aliases) | **Done** — CM/LM/SM/CMD/DCM, dotted, `Irregular`; alias-blind equality; parse∘display proptest. *Gap:* `MeterSignature.refrain` / "with refrain" parse forms deferred (see note) |
| Text structure (Stanza/Line/Syllable/Refrain) | **Done** — syllable-based lines, `Line::text()` fold |
| Attribution & provenance types | **Done** — role-tagged `TextAttribution` (author/translator/versifier), `Rights`/`PdBasis` |
| Reference material (scripture, topics, languages) | **Done** — `Language`, `Topic`, `SourceRef`, `ScriptureRef` |
| Metrical scanning validation | **Done** — `scan()`, 4 violation variants, both fixtures scan clean |

> **Two implementation notes (deviations from the sketch above):**
> 1. **Attribution** is modeled as a single role-tagged `credits: Vec<Credit>`
>    with `authors()`/`translators()`/`versifiers()` accessors, not the two
>    parallel vecs the Design sketch shows — this gives *versifier* (named in
>    Scope) a home. Same information, cleaner for hymnody.
> 2. **Refrain metre is deferred.** The structural `Refrain` type (lines) is
>    implemented on `HymnText`, but `MeterSignature.refrain: Option<Vec<u8>>`
>    and the "with refrain" parse/display/scan paths are **not** yet built.
>    Texts with refrains model the refrain's lines but the refrain is not
>    metrically scanned. Tracked as remaining EPIC-01 work.

---

## Goals

- Model the **HymnText** aggregate: a poem with explicit **syllabification**,
  a declared **meter**, **attribution**, and reference metadata — independent
  of any tune.
- Make **Meter** a real type with the hymnal metadata system's vocabulary:
  dotted syllable-count form, the classic aliases, doubling, refrains,
  and `Irregular`.
- Ship **scanning** as the first total validation function:
  `scan(&HymnText) -> Vec<ScanViolation>`.

## Scope

- A meter is a sequence of per-line syllable counts (`8.7.8.7`), optionally
  doubled (`8.7.8.7.D`), possibly with a refrain, or `Irregular`.
- Aliases parse and display: `CM` = 8.6.8.6, `LM` = 8.8.8.8, `SM` = 6.6.8.6,
  `CMD`/`DCM` = CM doubled, plus `with refrain` forms.
- Every stanza must scan: line count and per-line syllable counts match the
  declared meter. Scanning **reports** violations; it never panics and never
  "fixes".
- Refrains are structural, not a stanza that happens to repeat.
- Attribution distinguishes author, translator, and versifier, each with
  optional dates; rights state PD status + provenance.
- Ids are human-meaningful slugs (`while-shepherds-watched`), newtyped.

---

## Design

### `text::meter`

`crates/hymn-kernel/src/text/meter.rs` (new):

```rust
/// Per-line syllable counts, e.g. 8.7.8.7.D or CM.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Meter {
    Measured(MeterSignature),
    Irregular,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MeterSignature {
    lines: Vec<u8>,          // non-empty; each 1..=20
    doubled: bool,           // the "D" suffix
    refrain: Option<Vec<u8>>,
}

impl MeterSignature {
    /// The counts a stanza must scan to (doubling expanded).
    pub fn stanza_counts(&self) -> Vec<u8>;
    /// Canonical dotted form: "8.7.8.7.D".
    pub fn dotted(&self) -> String;
    /// Alias if this signature has one: CM, LM, SM, CMD…
    pub fn alias(&self) -> Option<MeterAlias>;
}

impl core::str::FromStr for Meter { /* accepts dotted + aliases */ }
impl core::fmt::Display for Meter { /* prefers alias, else dotted */ }
```

Rationale: aliases are *display/parse sugar over one canonical signature*,
not separate variants — otherwise `CM == 8.6.8.6` comparisons fracture the
metrical index (EPIC-09) that depends on signature equality.

### `text` structure

`crates/hymn-kernel/src/text/mod.rs` (new):

```rust
pub struct TextId(/* validated slug */);

pub struct HymnText {
    pub id: TextId,
    pub incipit: String,          // first line, the hymnal's primary key for humans
    pub title: Option<String>,    // when distinct from incipit
    pub language: Language,       // BCP-47-ish tag, newtyped, no locale I/O
    pub meter: Meter,
    pub stanzas: Vec<Stanza>,     // non-empty
    pub refrain: Option<Refrain>,
    pub attribution: TextAttribution,
    pub origin: Vec<SourceRef>,   // which hymnal/collection, year, page
    pub topics: Vec<Topic>,
    pub scripture: Vec<ScriptureRef>,
    pub rights: Rights,
}

pub struct Stanza { pub lines: Vec<Line> }
pub struct Line   { pub syllables: Vec<Syllable> }
/// One sung syllable; the corpus authors the break, the kernel trusts it.
pub struct Syllable { pub text: String }

pub struct TextAttribution {
    pub authors: Vec<Credit>,      // Credit { name, years: Option<YearRange>, role }
    pub translators: Vec<Credit>,
}

pub enum Rights { PublicDomain { basis: PdBasis }, Copyrighted { holder: String } }
```

Rationale: `Line` stores `Vec<Syllable>`, not a string — the syllable is the
unit the tune alignment (EPIC-03) and LilyPond lyric mode (EPIC-05, `--`
separators) both consume. Reconstructing display text is a pure fold;
recovering syllables from display text would be I/O-flavored guesswork.

### `text::scan`

```rust
pub fn scan(text: &HymnText) -> Vec<ScanViolation>;

pub enum ScanViolation {
    LineCount   { stanza: usize, expected: usize, found: usize },
    Syllables   { stanza: usize, line: usize, expected: u8, found: u8 },
    EmptyStanza { stanza: usize },
    IrregularUnchecked, // declared Irregular: scanning is vacuous, say so
}
```

---

## Work Items

### Phase 0 — Module scaffold

- [x] **0a.** Uncomment `pub mod text` in `src/lib.rs:33`; submodules
      `meter`, `scan`; `TextId` slug validation (lowercase, `-`, no leading
      digit) with unit tests. Green: `cargo test`.

### Phase 1 — Meter

- [x] **1a.** `MeterSignature` + `Meter`; `FromStr`/`Display`; alias table.
      Tests: `parses_dotted`, `parses_cm_alias`, `display_prefers_alias`,
      `doubled_expands_stanza_counts`, `rejects_zero_and_empty`.
- [x] **1b.** Property test (`proptest` as dev-dependency only): parse∘display
      = identity over valid signatures.
- [ ] **1c.** *(Added.)* `MeterSignature.refrain` + "with refrain" parse /
      display / scan paths — deferred from 1a. See Status note.

### Phase 2 — Text structure

- [x] **2a.** `HymnText`, `Stanza`, `Line`, `Syllable`, `Refrain`; display-text
      fold `Line::text() -> String`. Tests on a hand-authored fixture module
      `fixtures::amazing_grace()` (PD, CM) — fixtures are Rust constructors,
      not files, until EPIC-04.
- [x] **2b.** `TextAttribution`, `Credit`, `Rights`, `SourceRef`, `Topic`,
      `ScriptureRef`, `Language`. Tests: construction + display forms.
      *(Attribution uses one role-tagged vec, not two — see Status note.)*

### Phase 3 — Scanning

- [x] **3a.** `scan()` with the violation taxonomy. Tests:
      `amazing_grace_scans_clean`, `seven_syllable_line_in_cm_reported`,
      `stanza_count_mismatch_reported`, `irregular_reports_unchecked`.
- [x] **3b.** Second fixture: `while_shepherds_watched()` (CM — feeds the
      EPIC-03 many-tunes story). Green-check:
      `cargo clippy --all-targets -- -D warnings && cargo test`.

---

## Test Plan

- Meter round-trip + alias equivalence (`CM` parses equal to `8.6.8.6`) —
  pins the metrical-index equality requirement.
- `scan` fixtures above — pins "validation reports, never panics".
- Purity: `check_purity.py` stays clean; no new default dependencies
  (`proptest` is `[dev-dependencies]` only).

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/text/mod.rs` | aggregate + structure types |
| `crates/hymn-kernel/src/text/meter.rs` | Meter/MeterSignature/aliases |
| `crates/hymn-kernel/src/text/scan.rs` | scanning validation |
| `crates/hymn-kernel/src/text/fixtures.rs` | `#[cfg(test)]` PD fixtures |

## Reuse (do NOT recreate)

- Invariant definitions: `.claude/skills/domain-kernel/references/invariants.md`
  (esp. §1 — no `Path` in signatures; fixtures as constructors keep this EPIC
  file-free).

## Compatibility

- **Preserves** the empty-crate purity gates. **Adds** the `text` module.
  **Breaks** nothing (no consumers yet).

## Dependencies

- **Blocks:** EPIC-03, EPIC-04, EPIC-09.
- **Built on:** EPIC-00.
- **Related:** EPIC-02 (independent sibling kata — can proceed in parallel).

## Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --lib
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria:

1. Both fixtures scan clean; all violation variants exercised by a failing
   fixture mutation (Gold Standard: each new check makes a mutated fixture
   fail).
2. Default dependency graph still empty.
3. `Meter` equality is signature equality (alias-blind), proven by test.
