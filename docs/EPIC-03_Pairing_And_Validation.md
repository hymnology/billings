# EPIC-03: Pairing & Validation — the Hymn aggregate (PAIR)

## Context

EPIC-01 gives texts that scan; EPIC-02 gives tunes with lyric capacity and
arrangements that check. This kata is where the domain's **central dynamic**
becomes executable: the many-to-many text↔tune graph, with arrangements as
the concrete third leg. A **Hymn** — the thing a hymnal prints under a
number — is the triple *text ⋈ tune @ arrangement*, plus the syllable-to-note
**alignment** that makes it singable.

This is the heart of the kernel's transition surface, and the seam the WIT
world (EPIC-10) will expose: `pair`, `validate`, `part`.

Not in scope: where pairings are *stored* (corpus files, EPIC-04; database,
EPIC-08), which pairings are *canonical for a book* (EPIC-09), and rendering
(EPIC-05/06).

---

## Status

| Component | Status |
|---|---|
| `Hymn` aggregate + ids | **Done** |
| Meter compatibility rules | **Done** (Exact/Doubled/Refrain/Irregular) |
| `pair()` constructor | **Done** |
| Alignment (syllable→note, melisma) | **Done** (+ per-stanza overrides) |
| `validate()` violation taxonomy | **Done** (all 5 variants) |
| Part projection with lyrics | **Done** |

---

## Goals

- **`pair(text, tune, arrangement) -> Result<Hymn, PairError>`** — a hymn can
  only be constructed compatible; incompatibility is a value, not a panic.
- **Meter compatibility** encoded as explicit, testable rules, not string
  equality.
- **Alignment** as a first-class value: every syllable maps to one or more
  notes (melisma); no orphan lyric-bearing notes; refrain handled.
- **`validate(&Hymn) -> Vec<Violation>`** — the total audit function the
  ingestion pipeline (EPIC-07) and CI corpus checks will run over everything.
- **Projection composes**: `hymn.part(Voice::Alto)` = alto melody + the
  syllables it carries — the chorister's page.

## Scope

Compatibility rules, v1 (each one a named, tested rule):

- **Exact**: text meter signature == tune lyric capacity.
- **Doubled**: an `8.7.8.7.D` text sings to an `8.7.8.7` tune played twice
  per stanza (capacity repeated); the inverse is not assumed.
- **Refrain**: text refrain requires matching refrain capacity in the tune
  (or an arrangement marked as carrying the refrain).
- **Irregular**: pairs only by explicit override (`PairingPolicy::Force`
  with a recorded reason — e.g. STILLE NACHT with its text).

Alignment rules:

- Default alignment is mechanical: syllables consumed in order against
  lyric-bearing notes per phrase.
- Explicit alignment overrides allowed per stanza (for tunes that split
  syllables differently across stanzas), authored in the corpus.

---

## Design

### `hymn::pairing`

`crates/hymn-kernel/src/hymn/mod.rs` (new):

```rust
pub struct HymnId(/* slug */);

/// text ⋈ tune @ arrangement — constructed only via `pair`.
pub struct Hymn {
    id: HymnId,
    text: HymnText,
    tune: Tune,
    arrangement: Arrangement,
    alignment: Alignment,
    policy: PairingPolicy,
}

pub enum PairingPolicy { Strict, Force { reason: String } }

pub enum PairError {
    MeterMismatch { text: Meter, capacity: Vec<u8> },
    ArrangementNotOfTune { arrangement: ArrangementId, tune: TuneId },
    RefrainMismatch,
    UnalignableStanza { stanza: usize, detail: AlignError },
}

pub fn pair(
    text: HymnText, tune: Tune, arrangement: Arrangement,
    policy: PairingPolicy,
) -> Result<Hymn, PairError>;
```

Rationale: `Hymn` owns its parts by value with **private fields** — the
smart-constructor pattern makes "an incompatible Hymn exists" unrepresentable
downstream. (Id-based, lazy variants belong to the store/composition layers,
which hold `(TextId, TuneId, ArrangementId)` suggestions — see EPIC-08/09 —
and *realize* them into `Hymn` via this function.)

### `hymn::alignment`

```rust
/// Which notes each syllable of each stanza occupies.
pub struct Alignment { /* per stanza, per phrase: Vec<SyllableSpan> */ }
pub struct SyllableSpan { pub syllable: SyllableRef, pub notes: core::ops::Range<u16> }

pub fn align(text: &HymnText, melody: &Melody) -> Result<Alignment, AlignError>;
```

### `hymn::validate`

```rust
pub fn validate(hymn: &Hymn) -> Vec<Violation>;

pub enum Violation {
    Text(ScanViolation),            // EPIC-01, re-run in context
    Arrangement(ArrangementViolation), // EPIC-02
    Alignment { stanza: usize, detail: AlignError },
    ForcedPairing { reason: String }, // surfaced, not hidden
    RightsIncoherent,               // e.g. PD hymn built from non-PD arrangement
}
```

Rationale: `validate` re-runs the component audits *plus* the cross-cutting
ones only the triple can see (rights coherence; forced pairings surfaced for
review). It is the one function corpus CI calls on every hymn file.

### Projection

```rust
pub struct PartView<'a> { /* melody + aligned syllables for one voice */ }
impl Hymn { pub fn part(&self, voice: Voice) -> Option<PartView<'_>>; }
```

---

## Work Items

### Phase 0 — Scaffold

- [x] **0a.** Uncomment `pub mod hymn` (`src/lib.rs`); `HymnId`.

### Phase 1 — Compatibility

- [x] **1a.** Rule functions over `(Meter, refrain, capacity)` with the four v1
      rules (`hymn::compat::meter_fit`), each with pass/fail tests named for the
      rule (`doubled_text_over_single_tune_ok`, `refrain_missing_rejected`,
      `irregular_needs_force`, `doubled_inverse_not_assumed`, …).

### Phase 2 — Alignment

- [x] **2a.** `align()` mechanical path. Tests: exact CM fit; melisma span
      >1 note; syllable surplus/deficit → `SyllableCountMismatch`.
- [x] **2b.** Per-stanza overrides (`align_with_overrides`). Test: override
      consumed, mechanical fallback elsewhere.

### Phase 3 — The aggregate

- [x] **3a.** `pair()` + `Hymn` (private fields) + `PairError`. Tests:
      `amazing_grace_to_azmon_pairs` (CM⋈CM),
      `while_shepherds_to_azmon_pairs` (the many-texts-one-tune case),
      `full_two_by_two_matrix_all_pair`, `arrangement_not_of_tune_is_error`,
      `mismatch_is_error_not_panic`, `force_records_reason`.
- [x] **3b.** `validate()` full taxonomy; every variant mutation-tested
      (`Text`, `Arrangement`, `Alignment`, `ForcedPairing`, `RightsIncoherent`).
- [x] **3c.** `part()` composing EPIC-02 projection + alignment. Test:
      `alto_part_carries_stanza_one_syllables_exactly`.

---

## Notes on the implementation (vs. the Design sketch)

- `pair()` takes an explicit `id: HymnId` first argument — a hymn is an
  addressable corpus entity, so its identity is supplied, not derived.
- `meter_fit(meter, refrain, capacity)` carries the refrain counts explicitly
  (the sketch's `(Meter, Vec<u8>)`); the refrain rule is defined over the
  text's *own* refrain line-counts rather than a tune-side refrain flag, so no
  new EPIC-02 modeling was needed.
- `PairingPolicy::Force` bypasses **both** the meter gate and an alignment
  failure (storing an empty `Alignment`); the problem is then *surfaced* by
  `validate`, matching the "forced, not hidden" philosophy.
- `RightsIncoherent` (v1) flags a **mixed** public-domain / copyrighted triple
  for human review — the common legitimate case (a copyrighted harmonization of
  a PD tune) is surfaced, not rejected.
- `ArrangementNotOfTune` additionally records the arrangement's actual
  `arrangement_tune` alongside the supplied `tune`, for a clearer diagnostic.

## Test Plan

- The rule table (Phase 1) is the spec — one test per rule per polarity.
- Cross-fixture matrix: 2 texts × 2 tunes from EPIC-01/02 fixtures; the
  matrix result (which pair, which error) is asserted exhaustively — this
  *is* the many-to-many dynamic under test.
- `validate` never panics on adversarial fixtures (empty stanza, zero-note
  phrase).

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/hymn/mod.rs` | Hymn, pair, PairError, part |
| `crates/hymn-kernel/src/hymn/compat.rs` | the compatibility rule table |
| `crates/hymn-kernel/src/hymn/alignment.rs` | align + overrides |
| `crates/hymn-kernel/src/hymn/validate.rs` | Violation taxonomy |

## Reuse (do NOT recreate)

- `MeterSignature::stanza_counts()` (EPIC-01) and `Melody::lyric_capacity()`
  (EPIC-02) — compatibility is defined over these two; do not re-derive
  counts here.
- `scan`/`check` component audits — `validate` wraps, never reimplements.

## Compatibility

- **Preserves** `text` and `tune` modules' public APIs. **Adds** `hymn`.
  **Breaks** nothing.

## Dependencies

- **Blocks:** EPIC-04 (schema needs the triple), EPIC-05, EPIC-09.
- **Built on:** EPIC-01, EPIC-02.
- **Related:** EPIC-10 (this surface becomes the WIT world's core).

## Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --lib
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria:

1. The 2×2 fixture matrix asserts the full pairing behavior.
2. No public constructor besides `pair` can produce a `Hymn`.
3. Default dependency graph still empty; kernel purity gates green.
