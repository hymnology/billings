# EPIC-02 Tune & Arrangement — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Model the music side of hymnody — spelled pitches, rational durations, melodies with lyric capacity, and the `Tune`/`Arrangement` aggregates — as a pure kernel module, sharing EPIC-01's provenance vocabulary through a new `common` module.

**Architecture:** A new `tune` module under `crates/hymn-kernel/src`, mirroring `text`'s shape (submodules + aggregate root). The provenance types EPIC-01 defined in `text` (`Credit`, `CreditRole`, `YearRange`, `PdBasis`, `Rights`, `SourceRef`) and a new generic `Slug` primitive are hoisted into a `common` module and **re-exported from `text`** so EPIC-01's public paths keep working. `TextId`, `TuneId`, `ArrangementId` all wrap `common::Slug`. Transposition is spelling-correct interval arithmetic (letter + alteration + octave), never semitone math.

**Tech Stack:** Rust (edition 2024), `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, `proptest` (dev-only). No runtime dependencies — the default dependency graph must stay a single node.

## Global Constraints

- **Purity:** every operation is a total function from values to values. No filesystem, network, clock, randomness, or environment access. No `Path`/`PathBuf` in any signature. (EPIC-00 gate)
- **No panics in library code:** no `unwrap`/`expect`/`panic!`/panicking index outside `#[cfg(test)]`/`fixtures`. Validation *reports* (returns `Result`/`Vec`), never throws.
- **No floats anywhere:** durations are exact rationals in `u32`.
- **Docs:** every public item carries a `///` doc (crate sets `#![warn(missing_docs)]`; CI runs `clippy -D warnings`).
- **`proptest` stays `[dev-dependencies]`** — it must not appear in `cargo tree --no-default-features`.
- **Verification per phase:** `cargo test && cargo clippy --all-targets -- -D warnings && python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel`.
- **Reuse, do NOT recreate:** provenance types and slug validation have exactly one definition (in `common`).
- **Git:** the operator runs all state-changing git commands; the "Commit" steps below are suggestions to hand to them, not commands this plan's executor runs.

---

## File Structure

| File | Responsibility | This session |
|---|---|---|
| `crates/hymn-kernel/src/common.rs` | **New.** `Slug` + `SlugError`; hoisted `Credit`, `CreditRole`, `YearRange`, `PdBasis`, `Rights`, `SourceRef`. | Phase 0 |
| `crates/hymn-kernel/src/lib.rs` | Add `pub mod common;`, uncomment `pub mod tune;`. | Phase 0 |
| `crates/hymn-kernel/src/text/mod.rs` | Remove hoisted defs; `pub use crate::common::{…}`; `TextId` wraps `Slug`; `TextIdError` alias. | Phase 0 |
| `crates/hymn-kernel/src/tune/mod.rs` | **New.** Module root; `TuneId`, `ArrangementId`, `TuneName`; later `Tune`, `Arrangement`, `Voicing`. | Phase 0 (ids), Phase 3 (aggregates) |
| `crates/hymn-kernel/src/tune/pitch.rs` | **New.** `Step`, `Pitch`, `Interval`, `PitchClass`, `Pitch::transpose`. | Phase 1 |
| `crates/hymn-kernel/src/tune/duration.rs` | **New.** `Dur` (reduced rational), `TimeSig`, `Key`, `Mode`. | Phase 1 |
| `crates/hymn-kernel/src/tune/melody.rs` | **New.** `Event`, `SlurFlag`, `Phrase`, `Melody`, `lyric_capacity`, `Melody::transpose`. | Phase 2 |
| `crates/hymn-kernel/src/tune/fixtures.rs` | **New.** `#[cfg(test)]` PD fixtures: `azmon()`, `winchester_old()`, SATB arrangement. | Phase 3 |

---

## Task 0.1: `common` module — generic `Slug` + hoisted provenance vocabulary

**Files:**
- Create: `crates/hymn-kernel/src/common.rs`
- Modify: `crates/hymn-kernel/src/lib.rs` (add `pub mod common;` after the doc header, before `pub mod text;`)
- Modify: `crates/hymn-kernel/src/text/mod.rs` (delete hoisted definitions; add re-exports; rewrite `TextId` to wrap `Slug`)

**Interfaces:**
- Produces:
  - `common::Slug` — `Slug::new(&str) -> Result<Slug, SlugError>`, `Slug::as_str(&self) -> &str`, `impl FromStr + Display + Clone + PartialEq + Eq + Hash + PartialOrd + Ord + Debug`.
  - `common::SlugError` — enum `{ Empty, LeadingChar(char), TrailingHyphen, DoubleHyphen, InvalidChar(char) }`.
  - `common::{Credit, CreditRole, YearRange, PdBasis, Rights, SourceRef}` — moved verbatim from `text` (same fields, derives, and `Display` impls).
  - `text::TextId` unchanged in public behavior; `text::TextIdError` becomes `pub type TextIdError = crate::common::SlugError;`.
- Consumes: nothing (foundational).

- [ ] **Step 1: Write the failing `Slug` test**

Create `crates/hymn-kernel/src/common.rs` with only a test module (no impl yet), so the test compiles against a missing symbol:

```rust
//! Cross-domain vocabulary shared by every kernel module: validated slugs and
//! the provenance types (credits, sources, rights) that texts and tunes share.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_kebab_slug_and_rejects_edges() {
        assert_eq!(Slug::new("winchester-old").unwrap().as_str(), "winchester-old");
        assert_eq!(Slug::new(""), Err(SlugError::Empty));
        assert_eq!(Slug::new("1st"), Err(SlugError::LeadingChar('1')));
        assert_eq!(Slug::new("a--b"), Err(SlugError::DoubleHyphen));
        assert_eq!(Slug::new("nope-"), Err(SlugError::TrailingHyphen));
        assert_eq!(Slug::new("caf\u{e9}"), Err(SlugError::InvalidChar('\u{e9}')));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p hymn-kernel --lib common::`
Expected: FAIL to compile — `cannot find type Slug` / `SlugError` in this scope.

- [ ] **Step 3: Implement `Slug` + `SlugError` (logic lifted from `TextId::new`)**

Prepend to `common.rs` (above the test module):

```rust
use core::fmt;
use core::str::FromStr;

/// A human-meaningful, validated slug identifier, e.g. `winchester-old`.
///
/// Grammar (deliberately narrow — stable, URL-safe, unambiguous):
/// non-empty; only lowercase ASCII letters, ASCII digits, and `-`; must begin
/// with a lowercase letter; must not end with `-`; no two `-` in a row.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Slug(String);

/// Why a candidate string is not a valid [`Slug`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum SlugError {
    /// The slug was empty.
    Empty,
    /// The first character was not a lowercase ASCII letter.
    LeadingChar(char),
    /// The slug ended with `-`.
    TrailingHyphen,
    /// Two `-` appeared in a row.
    DoubleHyphen,
    /// A character outside `[a-z0-9-]` appeared.
    InvalidChar(char),
}

impl Slug {
    /// Validate `s` as a slug and construct a [`Slug`].
    pub fn new(s: &str) -> Result<Self, SlugError> {
        let mut chars = s.chars();
        match chars.next() {
            None => return Err(SlugError::Empty),
            Some(first) if !first.is_ascii_lowercase() => {
                return Err(SlugError::LeadingChar(first));
            }
            Some(_) => {}
        }
        let mut prev_hyphen = false;
        for c in chars {
            match c {
                'a'..='z' | '0'..='9' => prev_hyphen = false,
                '-' if prev_hyphen => return Err(SlugError::DoubleHyphen),
                '-' => prev_hyphen = true,
                other => return Err(SlugError::InvalidChar(other)),
            }
        }
        if prev_hyphen {
            return Err(SlugError::TrailingHyphen);
        }
        Ok(Slug(s.to_owned()))
    }

    /// The slug as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Slug {
    type Err = SlugError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for Slug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
```

- [ ] **Step 4: Register the module**

In `crates/hymn-kernel/src/lib.rs`, add above `pub mod text;`:

```rust
pub mod common; //       shared vocabulary: Slug, Credit, SourceRef, Rights
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test -p hymn-kernel --lib common::`
Expected: PASS (`accepts_kebab_slug_and_rejects_edges`).

- [ ] **Step 6: Hoist the provenance types into `common`**

Cut these items **verbatim** (definitions + their `impl fmt::Display`) from `text/mod.rs` and paste them into `common.rs` (above the test module): `YearRange`, `CreditRole`, `Credit`, `PdBasis`, `Rights`, `SourceRef`. Leave `TextAttribution` in `text` (it is text-specific). The moved items are unchanged in every field, derive, and doc.

- [ ] **Step 7: Rewire `text` to re-export and wrap**

In `text/mod.rs`:

1. Replace the now-deleted definitions' location with a re-export near the top of the module (after `use` lines):

```rust
pub use crate::common::{Credit, CreditRole, PdBasis, Rights, SourceRef, YearRange};
```

2. Replace the `TextId` struct + `TextIdError` enum + `impl TextId`/`FromStr`/`Display` block with a thin wrapper over `Slug`:

```rust
use crate::common::{Slug, SlugError};

/// A human-meaningful, validated slug identifying a [`HymnText`],
/// e.g. `while-shepherds-watched`. See [`Slug`] for the grammar.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TextId(Slug);

/// Why a candidate string is not a valid [`TextId`]. Alias of [`SlugError`].
pub type TextIdError = SlugError;

impl TextId {
    /// Validate `s` as a slug and construct a [`TextId`].
    pub fn new(s: &str) -> Result<Self, TextIdError> {
        Ok(TextId(Slug::new(s)?))
    }
    /// The slug as a string slice.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl FromStr for TextId {
    type Err = TextIdError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for TextId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}
```

Note: EPIC-01's `TextId` tests (`rejects_multibyte_interior_char` etc.) reference `TextIdError::InvalidChar('é')` — these keep compiling because `TextIdError` now aliases `SlugError`, whose variants share those names.

- [ ] **Step 8: Run the full suite to verify nothing regressed**

Run: `cargo test -p hymn-kernel`
Expected: PASS, **40 tests** (the EPIC-01 count is preserved; the move is behavior-neutral, plus the one new `common` test → 41). Confirm no `text::` test failed.

- [ ] **Step 9: Verify gates**

Run: `cargo clippy --all-targets -- -D warnings && python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel`
Expected: clippy clean; purity report "No purity violations detected."

- [ ] **Step 10: Commit (hand to operator)**

```bash
git add crates/hymn-kernel/src/common.rs crates/hymn-kernel/src/lib.rs crates/hymn-kernel/src/text/mod.rs
git commit -m "EPIC-02 0a: hoist provenance vocab + generic Slug into common"
```

---

## Task 0.2: `tune` module scaffold — `TuneId`, `ArrangementId`, `TuneName`

**Files:**
- Create: `crates/hymn-kernel/src/tune/mod.rs`
- Modify: `crates/hymn-kernel/src/lib.rs` (uncomment `pub mod tune;`)

**Interfaces:**
- Consumes: `common::{Slug, SlugError}`.
- Produces:
  - `tune::TuneId`, `tune::ArrangementId` — newtypes over `Slug`; each `::new(&str) -> Result<Self, SlugError>`, `as_str`, `FromStr`, `Display`.
  - `tune::TuneName` — `TuneName::new(impl Into<String>) -> Self`, `as_str`, `Display`. Free string (display convention is uppercase, not enforced).

- [ ] **Step 1: Write the failing test**

Create `crates/hymn-kernel/src/tune/mod.rs`:

```rust
//! # `tune` — the music side of hymnody (EPIC-02)
//!
//! A [`Tune`] is a named melodic identity (NICAEA, WINCHESTER OLD); an
//! `Arrangement` is one harmonized setting of it. Aggregates reference each
//! other by id, never by value, so each is independently loadable.

use core::fmt;
use core::str::FromStr;

use crate::common::{Slug, SlugError};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tune_id_wraps_slug_grammar() {
        assert_eq!(TuneId::new("winchester-old").unwrap().as_str(), "winchester-old");
        assert_eq!(TuneId::new("NICAEA"), Err(SlugError::LeadingChar('N')));
    }

    #[test]
    fn tune_name_displays_verbatim() {
        assert_eq!(TuneName::new("WINCHESTER OLD").as_str(), "WINCHESTER OLD");
        assert_eq!(TuneName::new("NICAEA").to_string(), "NICAEA");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p hymn-kernel --lib tune::`
Expected: FAIL to compile — `tune` module not registered / `TuneId` not found.

- [ ] **Step 3: Register module + implement ids and name**

In `lib.rs`, replace the commented placeholder `// pub mod tune;` with:

```rust
pub mod tune; //         EPIC-02: Tune, Arrangement, notation, transposition
```

In `tune/mod.rs`, insert above the test module:

```rust
/// A validated slug identifying a [`Tune`], e.g. `winchester-old`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TuneId(Slug);

/// A validated slug identifying an arrangement, e.g. `winchester-old-satb`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ArrangementId(Slug);

macro_rules! slug_newtype {
    ($ty:ident) => {
        impl $ty {
            /// Validate `s` as a slug and construct.
            pub fn new(s: &str) -> Result<Self, SlugError> {
                Ok($ty(Slug::new(s)?))
            }
            /// The slug as a string slice.
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }
        impl FromStr for $ty {
            type Err = SlugError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.0.as_str())
            }
        }
    };
}
slug_newtype!(TuneId);
slug_newtype!(ArrangementId);

/// A tune's traditional name, displayed in small caps by convention
/// (NICAEA, WINCHESTER OLD). A free string; the uppercase convention is not
/// enforced here.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TuneName(String);

impl TuneName {
    /// Wrap a name string.
    pub fn new(name: impl Into<String>) -> Self {
        TuneName(name.into())
    }
    /// The name as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TuneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p hymn-kernel --lib tune::`
Expected: PASS (`tune_id_wraps_slug_grammar`, `tune_name_displays_verbatim`).

- [ ] **Step 5: Verify gates + commit (hand to operator)**

Run: `cargo clippy --all-targets -- -D warnings`
Expected: clean.

```bash
git add crates/hymn-kernel/src/lib.rs crates/hymn-kernel/src/tune/mod.rs
git commit -m "EPIC-02 0a: tune module scaffold + slug-based ids"
```

---

## Task 1.1: `tune::pitch` — spelled `Pitch`, `Interval`, spelling-correct `transpose`

**Files:**
- Create: `crates/hymn-kernel/src/tune/pitch.rs`
- Modify: `crates/hymn-kernel/src/tune/mod.rs` (add `pub mod pitch;`)

**Interfaces:**
- Produces:
  - `enum Step { C, D, E, F, G, A, B }` — `Step::index(self) -> i8` (C=0..B=6), `Step::natural_semitone(self) -> i8` (C=0,D=2,E=4,F=5,G=7,A=9,B=11), `Step::from_index(i8) -> Step` (caller passes `rem_euclid(7)`).
  - `struct Pitch { pub step: Step, pub alter: i8, pub octave: i8 }` — `Pitch::transpose(&self, by: Interval) -> Pitch`, `Pitch::abs_semitone(&self) -> i32`.
  - `struct Interval { pub generic: i8, pub chroma: i8 }` — generic = 0-based diatonic step count (m3 up = 2), chroma = signed semitones (m3 = 3).
  - `enum PitchClass` — reuse `Step` + `alter`; expose `struct PitchClass { pub step: Step, pub alter: i8 }` for `Key` (Task 1.2).
- Consumes: nothing.

**Algorithm (spelling-correct transposition):** new letter index = `step.index() + generic`; the new `Step` is `from_index(idx.rem_euclid(7))` and the octave delta is `idx.div_euclid(7)` (Euclidean division so downward intervals carry correctly). The new alteration is whatever makes the absolute semitone land on `old_abs + chroma`: `new_alter = (old_abs + chroma) - (new_octave*12 + new_step.natural_semitone())`. This never does semitone-only math on the letter, so `G♯ +dim2 → A♭` (not A♮).

- [ ] **Step 1: Write the failing tests**

Create `crates/hymn-kernel/src/tune/pitch.rs`:

```rust
//! Spelled pitches and intervals. Transposition preserves spelling by working
//! on (letter, alteration, octave), never on semitones alone.

#[cfg(test)]
mod tests {
    use super::*;

    fn p(step: Step, alter: i8, octave: i8) -> Pitch {
        Pitch { step, alter, octave }
    }

    #[test]
    fn m3_up_from_d_is_f() {
        // D4 + minor third (2 diatonic steps, 3 semitones) = F4 natural.
        let out = p(Step::D, 0, 4).transpose(Interval { generic: 2, chroma: 3 });
        assert_eq!(out, p(Step::F, 0, 4));
    }

    #[test]
    fn transpose_preserves_spelling_gs_to_ab_case() {
        // G#4 + diminished second (1 step, 0 semitones) = A♭4, NOT A♮4.
        let out = p(Step::G, 1, 4).transpose(Interval { generic: 1, chroma: 0 });
        assert_eq!(out, p(Step::A, -1, 4));
    }

    #[test]
    fn octave_carry() {
        // B4 + minor second (1 step, 1 semitone) = C5.
        let out = p(Step::B, 0, 4).transpose(Interval { generic: 1, chroma: 1 });
        assert_eq!(out, p(Step::C, 0, 5));
    }

    #[test]
    fn octave_carry_downward() {
        // C4 - minor second (generic -1, chroma -1) = B3.
        let out = p(Step::C, 0, 4).transpose(Interval { generic: -1, chroma: -1 });
        assert_eq!(out, p(Step::B, 0, 3));
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p hymn-kernel --lib tune::pitch`
Expected: FAIL to compile — `Step`, `Pitch`, `Interval` not found.

- [ ] **Step 3: Implement pitch, interval, transpose**

Prepend to `pitch.rs`:

```rust
/// A diatonic letter step.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    /// C.
    C,
    /// D.
    D,
    /// E.
    E,
    /// F.
    F,
    /// G.
    G,
    /// A.
    A,
    /// B.
    B,
}

impl Step {
    /// Diatonic index, C=0 … B=6.
    pub fn index(self) -> i8 {
        match self {
            Step::C => 0,
            Step::D => 1,
            Step::E => 2,
            Step::F => 3,
            Step::G => 4,
            Step::A => 5,
            Step::B => 6,
        }
    }

    /// The letter for a diatonic index already reduced into `0..=6`.
    pub fn from_index(i: i8) -> Step {
        match i.rem_euclid(7) {
            0 => Step::C,
            1 => Step::D,
            2 => Step::E,
            3 => Step::F,
            4 => Step::G,
            5 => Step::A,
            _ => Step::B,
        }
    }

    /// Semitones above C for the natural of this letter.
    pub fn natural_semitone(self) -> i8 {
        match self {
            Step::C => 0,
            Step::D => 2,
            Step::E => 4,
            Step::F => 5,
            Step::G => 7,
            Step::A => 9,
            Step::B => 11,
        }
    }
}

/// A spelled pitch: letter + alteration (−2..=2) + octave (C4 = middle C).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Pitch {
    /// Letter name.
    pub step: Step,
    /// Chromatic alteration in semitones: −1 = flat, +1 = sharp, etc.
    pub alter: i8,
    /// Octave number (scientific pitch notation; C4 is middle C).
    pub octave: i8,
}

/// A spelled interval: generic size (0-based diatonic steps) + chromatic size.
///
/// A minor third up is `{ generic: 2, chroma: 3 }`; downward intervals use
/// negative values in both fields.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Interval {
    /// Diatonic step count (0 = unison, 2 = a third, …). Signed for direction.
    pub generic: i8,
    /// Chromatic size in semitones. Signed for direction.
    pub chroma: i8,
}

/// A pitch without an octave: letter + alteration. Used by keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PitchClass {
    /// Letter name.
    pub step: Step,
    /// Chromatic alteration in semitones.
    pub alter: i8,
}

impl Pitch {
    /// Absolute semitone from C0, spelling included.
    pub fn abs_semitone(&self) -> i32 {
        i32::from(self.octave) * 12
            + i32::from(self.step.natural_semitone())
            + i32::from(self.alter)
    }

    /// Transpose by a spelled interval, preserving letter spelling.
    pub fn transpose(&self, by: Interval) -> Pitch {
        let raw_index = self.step.index() + by.generic;
        let step = Step::from_index(raw_index);
        let octave = self.octave + i8::try_from(raw_index.div_euclid(7)).unwrap_or(0);
        let target_abs = self.abs_semitone() + i32::from(by.chroma);
        let natural = i32::from(octave) * 12 + i32::from(step.natural_semitone());
        let alter = i8::try_from(target_abs - natural).unwrap_or(0);
        Pitch { step, alter, octave }
    }
}
```

Note on `try_from(...).unwrap_or(0)`: the octave carry (`raw_index.div_euclid(7)`) and the alteration delta are tiny for any real hymn interval; `unwrap_or(0)` keeps the function total (no panic) for absurd inputs rather than introducing a `Result` the domain never needs. If a future case needs to distinguish, revisit — for now totality beats a spurious error type.

- [ ] **Step 4: Register the submodule**

In `tune/mod.rs`, add near the top (below the module doc):

```rust
pub mod pitch;
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p hymn-kernel --lib tune::pitch`
Expected: PASS — all four (`m3_up_from_d_is_f`, `transpose_preserves_spelling_gs_to_ab_case`, `octave_carry`, `octave_carry_downward`).

- [ ] **Step 6: Verify gates + commit (hand to operator)**

Run: `cargo clippy --all-targets -- -D warnings`
Expected: clean.

```bash
git add crates/hymn-kernel/src/tune/mod.rs crates/hymn-kernel/src/tune/pitch.rs
git commit -m "EPIC-02 1a: spelled Pitch/Interval + spelling-correct transpose"
```

---

## Task 1.2: `tune::duration` — rational `Dur`, `TimeSig`, `Key`

**Files:**
- Create: `crates/hymn-kernel/src/tune/duration.rs`
- Modify: `crates/hymn-kernel/src/tune/mod.rs` (add `pub mod duration;`)

**Interfaces:**
- Consumes: `tune::pitch::PitchClass`.
- Produces:
  - `struct Dur` — private `num`/`den` (`u32`, reduced, `den` ≥ 1); `Dur::new(num: u32, den: u32) -> Option<Dur>` (None if `den == 0`), `Dur::quarter()`/`Dur::whole()` helpers, `Dur::num()`/`Dur::den()`, `impl Add<Output = Dur>` (exact, reduced) and `impl PartialOrd + Ord`.
  - `struct TimeSig { pub beats: u8, pub unit: u8 }`.
  - `enum Mode { Major, Minor }`.
  - `struct Key { pub tonic: PitchClass, pub mode: Mode }`.

- [ ] **Step 1: Write the failing tests**

Create `crates/hymn-kernel/src/tune/duration.rs`:

```rust
//! Exact rational note durations (no floats), time signatures, and keys.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_quarter_is_3_8() {
        // quarter + eighth = 3/8, exactly.
        let dotted = Dur::new(1, 4).unwrap() + Dur::new(1, 8).unwrap();
        assert_eq!((dotted.num(), dotted.den()), (3, 8));
    }

    #[test]
    fn dur_reduces_on_construction() {
        let d = Dur::new(2, 8).unwrap();
        assert_eq!((d.num(), d.den()), (1, 4));
    }

    #[test]
    fn dur_sum_exact_no_floats() {
        // four quarters sum to exactly one whole.
        let q = Dur::new(1, 4).unwrap();
        let sum = q + q + q + q;
        assert_eq!(sum, Dur::whole());
    }

    #[test]
    fn dur_rejects_zero_denominator() {
        assert_eq!(Dur::new(1, 0), None);
    }

    #[test]
    fn dur_orders_by_value() {
        assert!(Dur::new(1, 8).unwrap() < Dur::new(1, 4).unwrap());
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p hymn-kernel --lib tune::duration`
Expected: FAIL to compile — `Dur` not found.

- [ ] **Step 3: Implement `Dur`, `TimeSig`, `Key`, `Mode`**

Prepend to `duration.rs`:

```rust
use core::cmp::Ordering;
use core::ops::Add;

use super::pitch::PitchClass;

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

/// An exact rational note duration, in whole-note units (`1/4` = quarter).
/// Always stored reduced with a non-zero denominator.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Dur {
    num: u32,
    den: u32,
}

impl Dur {
    /// Construct a reduced duration; `None` if `den == 0`.
    pub fn new(num: u32, den: u32) -> Option<Dur> {
        if den == 0 {
            return None;
        }
        if num == 0 {
            return Some(Dur { num: 0, den: 1 });
        }
        let g = gcd(num, den);
        Some(Dur { num: num / g, den: den / g })
    }

    /// A whole note, `1/1`.
    pub fn whole() -> Dur {
        Dur { num: 1, den: 1 }
    }

    /// A quarter note, `1/4`.
    pub fn quarter() -> Dur {
        Dur { num: 1, den: 4 }
    }

    /// The reduced numerator.
    pub fn num(&self) -> u32 {
        self.num
    }

    /// The reduced denominator (≥ 1).
    pub fn den(&self) -> u32 {
        self.den
    }
}

impl Add for Dur {
    type Output = Dur;
    fn add(self, rhs: Dur) -> Dur {
        // a/b + c/d = (a*d + c*b) / (b*d), then reduce. u64 intermediates avoid
        // overflow for any realistic hymn duration.
        let num = u64::from(self.num) * u64::from(rhs.den) + u64::from(rhs.num) * u64::from(self.den);
        let den = u64::from(self.den) * u64::from(rhs.den);
        let g = gcd(
            u32::try_from(num % u64::from(u32::MAX).max(1)).unwrap_or(0).max(1),
            0,
        ); // placeholder guard; replaced below
        let _ = g;
        let g = {
            // reduce with u64 gcd then narrow
            let mut a = num;
            let mut b = den;
            while b != 0 {
                let t = b;
                b = a % b;
                a = t;
            }
            a.max(1)
        };
        Dur {
            num: u32::try_from(num / g).unwrap_or(u32::MAX),
            den: u32::try_from(den / g).unwrap_or(1),
        }
    }
}

impl PartialOrd for Dur {
    fn partial_cmp(&self, other: &Dur) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Dur {
    fn cmp(&self, other: &Dur) -> Ordering {
        // a/b vs c/d  ->  a*d vs c*b (den > 0, so direction preserved).
        (u64::from(self.num) * u64::from(other.den))
            .cmp(&(u64::from(other.num) * u64::from(self.den)))
    }
}

/// A simple time signature, e.g. 4/4 or 6/8.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimeSig {
    /// Beats per bar (numerator).
    pub beats: u8,
    /// Beat unit as a note-value denominator (4 = quarter).
    pub unit: u8,
}

/// Major or minor mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    /// Major.
    Major,
    /// Minor.
    Minor,
}

/// A key: a tonic pitch class plus a mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    /// The tonic (letter + alteration).
    pub tonic: PitchClass,
    /// Major or minor.
    pub mode: Mode,
}
```

> **Implementer note:** the `Add` impl above contains a deliberately-ugly `gcd` inline because `gcd` takes `u32` but the intermediate is `u64`. Clean it during Step 5's refactor: add a `fn gcd64(a: u64, b: u64) -> u64` helper and use it directly, deleting the placeholder guard block. Keep tests green across the refactor.

- [ ] **Step 4: Register the submodule**

In `tune/mod.rs`, add:

```rust
pub mod duration;
```

- [ ] **Step 5: Run tests, then refactor `Add` clean**

Run: `cargo test -p hymn-kernel --lib tune::duration`
Expected: PASS (all five). Then replace the messy inline reduction in `Add` with a `gcd64` helper:

```rust
fn gcd64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

impl Add for Dur {
    type Output = Dur;
    fn add(self, rhs: Dur) -> Dur {
        let num = u64::from(self.num) * u64::from(rhs.den) + u64::from(rhs.num) * u64::from(self.den);
        let den = u64::from(self.den) * u64::from(rhs.den);
        let g = gcd64(num, den).max(1);
        Dur {
            num: u32::try_from(num / g).unwrap_or(u32::MAX),
            den: u32::try_from(den / g).unwrap_or(1),
        }
    }
}
```

Re-run: `cargo test -p hymn-kernel --lib tune::duration` → still PASS.

- [ ] **Step 6: Verify gates + commit (hand to operator)**

Run: `cargo clippy --all-targets -- -D warnings && python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel`
Expected: clippy clean, purity clean.

```bash
git add crates/hymn-kernel/src/tune/mod.rs crates/hymn-kernel/src/tune/duration.rs
git commit -m "EPIC-02 1b: rational Dur (+/Ord), TimeSig, Key"
```

---

## Phase 0 + 1 exit check (run before stopping this session)

```bash
cargo test                                   # all pass; text 40 + new tune/common tests
cargo clippy --all-targets -- -D warnings    # clean
cargo check --no-default-features --lib      # compiles pure
cargo tree --no-default-features --edges normal --prefix none | sort -u  # single node
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Stop here for review before Phase 2.

---

## Later phases (build in a follow-up session; detail on reaching)

These are specified at task+test level here; expand to bite-sized TDD steps when
starting them, exactly as Phase 0–1 above. Each references the EPIC-02 work items.

### Task 2.1 — `tune::melody`: `Event`, `SlurFlag`, `Phrase`, `Melody`, `lyric_capacity`
- Types per EPIC Design (`melody.rs`): `Event::Note { pitch, dur, tie, slur, fermata } | Event::Rest { dur }`, `SlurFlag` (Start/Inside/Stop/None), `Phrase { events }`, `Melody { phrases }`.
- `Melody::lyric_capacity(&self) -> Vec<usize>` — per phrase, count syllable-bearing notes = notes minus slur/tie *continuations* (a slurred/tied group is one syllable). **Returns `Vec<usize>` to match EPIC-01's scan counts** (note: EPIC-01 sketched `Vec<u8>`, but Task 1's debt fix made scan counts `usize`; align on `usize` so the EPIC-03 bridge is a clean `Vec<usize>` comparison).
- Tests (from EPIC): `capacity_counts_notes_not_rests`, `melisma_two_notes_one_syllable`, `tied_note_is_continuation`.

### Task 2.2 — `Melody::transpose(&self, by: Interval) -> Melody`
- Maps `Pitch::transpose` over every `Note`; rests unchanged.
- Property test: `lyric_capacity` is invariant under transposition.

### Task 3.1 — `Tune` aggregate + `fixtures::azmon()` (PD, CM)
- `Tune { id: TuneId, name: TuneName, melody: Melody, composer: Vec<Credit>, origin: Vec<SourceRef>, rights: Rights }` (provenance types now from `common`).
- Test: `azmon_capacity_is_cm` — `azmon().melody.lyric_capacity()` equals CM's `stanza_counts()` cast to `Vec<usize>`.

### Task 3.2 — `Arrangement` + `Voicing` + `check()` + `part()`
- `Voice { Soprano, Alto, Tenor, Bass }`, `Voicing` (ordered map `Voice -> Melody`), `Arrangement { id, tune: TuneId, key: Key, time: TimeSig, voices: Voicing, arranger: Vec<Credit>, rights: Rights }`.
- `Arrangement::part(&self, Voice) -> Option<&Melody>`; `Arrangement::transpose(&self, Interval) -> Arrangement`; `Arrangement::check(&self) -> Vec<ArrangementViolation>` (variants: `DurationDisagreement { .. }`, `PhraseCountDisagreement { .. }`, at minimum).
- Fixture: SATB setting of AZMON. Tests: `voices_duration_agreement_violation`, `part_projects_tenor`, `transpose_arrangement_moves_all_voices`.

### Task 3.3 — Second tune fixture `winchester_old()` (CM), full green-check
- Feeds the EPIC-03 "many tunes, one meter" story. Run the full EPIC-02 Verification block and confirm every `ArrangementViolation` variant is reachable from a mutated fixture.

---

## Self-Review

**Spec coverage:** Pitch/interval/key (1.1, 1.2) ✓; Duration+TimeSig (1.2) ✓; Melody/capacity/transpose (2.1, 2.2) ✓; Tune aggregate (3.1) ✓; Arrangement/voicing/part/check (3.2) ✓; transposition spelling-correct (1.1) ✓; part extraction (3.2) ✓; lyric capacity bridge (2.1) ✓; reuse of provenance + slug via `common` (0.1, 0.2) ✓. Deferred-by-spec (no tuplets/grace/polymeter) — not tasked, correct.

**Placeholder scan:** Phase 0–1 steps carry complete code. The `Add`-impl "placeholder guard" is intentional and explicitly refactored away in Task 1.2 Step 5 (not a lingering TODO). Later-phase tasks are deliberately at task level with a note to expand — flagged, not hidden.

**Type consistency:** `Slug`/`SlugError` names match across `common`, `text`, `tune`. `lyric_capacity` returns `Vec<usize>` and the plan flags the deliberate `u8→usize` divergence from the EPIC sketch (justified by Task-1 debt fix). `Interval`/`Pitch`/`Step` signatures used in 1.1 match their definitions.
