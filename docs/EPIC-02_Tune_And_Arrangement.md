# EPIC-02: Tune & Arrangement (TUNE)

## Context

Sibling kata to EPIC-01, independent of it: the **music** side. Nothing
musical exists yet (`crates/hymn-kernel/src/lib.rs:34` — `pub mod tune` is a
commented placeholder).

The hymnal metadata system this EPIC encodes: a **tune** is a *named melodic
identity* — NICAEA, ANTIOCH, AUSTRIA, WINCHESTER OLD — traditionally set in
small caps, with its own composer/source lineage, independent of any text.
An **arrangement** is one concrete setting of that tune: a harmonization in
a key and voicing (typically SATB) by an arranger. One tune, many
arrangements; the tune is what the tune index lists, the arrangement is what
a choir actually opens. Modeling these as one blob is the classic mistake
this EPIC exists to avoid.

Not in scope: lyric alignment and text pairing (EPIC-03); LilyPond emission
(EPIC-05); anything beyond hymnodic notation — no tuplets other than none,
no grace notes, no polymeter (declared deferred, revisit if the corpus
demands them).

---

## Status

| Component | Status |
|---|---|
| Pitch/interval/key primitives | **Done** |
| Duration (rational) + time signature | **Done** |
| Melody/Phrase event model | **Done** |
| `Tune` aggregate (identity + melody + lyric capacity) | **Done** |
| `Arrangement` aggregate (voicing, key, arranger) | **Done** |
| Transposition | **Done** (pitch, melody, arrangement + key) |
| Part extraction (projection) | **Done** |

---

## Goals

- Model **Tune** (identity + canonical melody) and **Arrangement** (a
  harmonized setting) as separate aggregates with a one-to-many relation.
- **Notation primitives** sufficient for hymnody, exact and deterministic:
  spelled pitches, rational durations, keys, simple meters.
- **Transposition** as a pure total function that preserves spelling
  (D→E♭ moves G♯ to A♭-side correctly), not semitone arithmetic.
- **Part extraction** — the kernel's projection invariant:
  `arrangement.part(Voice::Tenor)` yields the tenor's melody.
- **Lyric capacity**: a tune knows how many syllables each phrase carries
  (notes minus melisma continuations), so EPIC-03 can check meter
  compatibility mechanically.

## Scope

- Pitch = letter step + alteration + octave; interval = (generic degree,
  chroma) so transposition is spelling-correct by construction.
- Durations are exact rationals (`num/den` in u32); no floats anywhere.
- A melody is phrases of events; events are notes/rests with tie/slur/fermata
  flags. Slur groups define **melisma**: one syllable spanning several notes.
- Voicing SATB first; the model admits unison/two-part (voice set is a map,
  not four hard fields).
- Tune names are their own type (uppercase display convention), distinct from
  ids.

---

## Design

### `tune::pitch`, `tune::duration`

`crates/hymn-kernel/src/tune/pitch.rs`, `duration.rs` (new):

```rust
pub enum Step { C, D, E, F, G, A, B }
pub struct Pitch { pub step: Step, pub alter: i8 /* -2..=2 */, pub octave: i8 }

/// Spelled interval: generic size + chromatic size, e.g. m3 = (2, 3).
pub struct Interval { pub generic: i8, pub chroma: i8 }
impl Pitch { pub fn transpose(&self, by: Interval) -> Pitch; }

pub struct Dur { num: u32, den: u32 }   // reduced; 1/4 = quarter
pub struct TimeSig { pub beats: u8, pub unit: u8 }
pub struct Key { pub tonic: PitchClass, pub mode: Mode } // Major/Minor first
```

### `tune::melody`

```rust
pub enum Event {
    Note { pitch: Pitch, dur: Dur, tie: bool, slur: SlurFlag, fermata: bool },
    Rest { dur: Dur },
}
pub struct Phrase { pub events: Vec<Event> }
pub struct Melody { pub phrases: Vec<Phrase> }

impl Melody {
    /// Syllable-bearing note count per phrase: notes minus slur/tie continuations.
    pub fn lyric_capacity(&self) -> Vec<u8>;
    pub fn transpose(&self, by: Interval) -> Melody;
}
```

Rationale: `lyric_capacity()` is the bridge to the text domain — it returns
exactly the shape `MeterSignature::stanza_counts()` returns (EPIC-01), so
meter compatibility in EPIC-03 is `Vec<u8>` equality plus documented
compat rules. The two katas meet at a pair of humble `Vec<u8>`s.

### `tune::{Tune, Arrangement}`

```rust
pub struct TuneId(/* slug */);
pub struct TuneName(String);   // display: NICAEA, WINCHESTER OLD

pub struct Tune {
    pub id: TuneId,
    pub name: TuneName,
    pub melody: Melody,             // canonical (usually soprano) line
    pub composer: Vec<Credit>,
    pub origin: Vec<SourceRef>,     // reuse EPIC-01's provenance types
    pub rights: Rights,
}

pub struct ArrangementId(/* slug */);
pub struct Arrangement {
    pub id: ArrangementId,
    pub tune: TuneId,               // one tune -> many arrangements
    pub key: Key,
    pub time: TimeSig,
    pub voices: Voicing,            // map Voice -> Melody
    pub arranger: Vec<Credit>,
    pub rights: Rights,
}

pub enum Voice { Soprano, Alto, Tenor, Bass }
pub struct Voicing(/* ordered map Voice -> Melody */);

impl Arrangement {
    pub fn transpose(&self, by: Interval) -> Arrangement;
    /// The projection invariant: one chorister's view of the setting.
    pub fn part(&self, voice: Voice) -> Option<&Melody>;
    /// Validation: all voices agree on total duration & phrase count.
    pub fn check(&self) -> Vec<ArrangementViolation>;
}
```

Rationale: `Arrangement` holds `TuneId`, not `Tune` — aggregates reference
each other by id, the pairing/wiring lives in EPIC-03's and EPIC-09's hands.
This keeps every aggregate independently loadable from the corpus and
independently addressable in the metrical/tune indices.

---

## Work Items

### Phase 0 — Module scaffold

- [x] **0a.** Uncomment `pub mod tune` (`src/lib.rs:34`); submodules; ids.

### Phase 1 — Primitives

- [x] **1a.** `Pitch`/`Step`/`Interval` with `transpose`. Tests:
      `m3_up_from_d_is_f`, `transpose_preserves_spelling_gs_to_ab_case`,
      `octave_carry`.
- [x] **1b.** `Dur` (reduced rationals, `+`/`Ord`), `TimeSig`, `Key`. Tests:
      `dotted_quarter_is_3_8`, `dur_sum_exact_no_floats`.

### Phase 2 — Melody

- [x] **2a.** `Event`/`Phrase`/`Melody`; `lyric_capacity()` with slur/tie
      rules. Tests: `capacity_counts_notes_not_rests`,
      `melisma_two_notes_one_syllable`, `tied_note_is_continuation`.
- [x] **2b.** `Melody::transpose`. Test: capacity invariant under
      transposition (proptest property `transpose_preserves_lyric_capacity`).

### Phase 3 — Aggregates

- [x] **3a.** `Tune` + fixture `fixtures::azmon()` (PD, 8.6.8.6). Test:
      `azmon_capacity_is_cm`.
- [x] **3b.** `Arrangement` + `Voicing` + `check()` + `part()` + fixture
      SATB setting of AZMON. Tests: `voices_duration_agreement_violation`,
      `part_projects_tenor`, `transpose_arrangement_moves_all_voices`.
- [x] **3c.** Second tune fixture `winchester_old()` (CM — the many-tunes
      side of the EPIC-03 story), test `winchester_old_is_also_cm`.
      Green-check: `cargo test && cargo clippy --all-targets -- -D warnings`
      pass; `cargo check --no-default-features` and the purity script are
      clean.

---

## Test Plan

- Spelling-correct transposition cases (the classic enharmonic traps) — pins
  "intervals, not semitones".
- `lyric_capacity` under melisma/tie — pins the EPIC-03 bridge.
- `Arrangement::check` duration-agreement — pins the SATB well-formedness rule.
- Purity: default graph still empty; no `Path`, no I/O (gates from EPIC-00).

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/tune/pitch.rs` | spelled pitch + interval |
| `crates/hymn-kernel/src/tune/duration.rs` | rational durations, time, key |
| `crates/hymn-kernel/src/tune/melody.rs` | events, phrases, capacity |
| `crates/hymn-kernel/src/tune/mod.rs` | Tune, Arrangement, Voicing, ids |

## Reuse (do NOT recreate)

- EPIC-01's `Credit`, `SourceRef`, `Rights`, slug-id validation — shared
  provenance vocabulary, one definition (`src/text/mod.rs` per EPIC-01; hoist
  to `src/common.rs` in this EPIC's 0a if both modules need them).

## Compatibility

- **Preserves** the `text` module untouched. **Adds** `tune`. **Breaks**
  nothing.

## Dependencies

- **Blocks:** EPIC-03, EPIC-05, EPIC-07.
- **Built on:** EPIC-00; shares provenance types with EPIC-01.
- **Related:** EPIC-01 (parallel kata).

## Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --lib
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria:

1. AZMON fixture: capacity == CM's stanza counts, transposition
   spelling-verified, tenor part extraction exact.
2. Every `ArrangementViolation` variant demonstrated by a mutated fixture.
3. Default dependency graph still empty.
