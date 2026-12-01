# EPIC-13: Associated-Function Convention (AFC)

## Context

`CLAUDE.md` (repo root, added this branch) now carries a hard convention:

> **No free functions.** Every associated ("static") function must hang off a
> specific type — a `struct`, `enum`, or trait `impl` — never a bare top-level
> `pub fn`.

The codebase does not yet obey it. A sweep of both crates
(`find crates -name '*.rs'`, functions outside any `impl`/`#[cfg(test)]` block)
finds **~90 module-level functions**. They cluster into five kinds:

- **Codec token conversions** — `codec/tokens.rs:47` `parse_pitch_class`,
  `:68` `display_pitch_class`, `:77` `parse_pitch` … `:192` `display_key`
  (10 public + 3 private helpers), all string↔domain for the LilyPond-ish token
  grammar.
- **Codec document conversions** — `codec/yaml.rs:72` `text_from_str` …
  `:118` `hymnal_plan_to_string` (10 public), plus the entire `codec/form.rs`
  serde-form layer (`:460` `text_from_form` … `:735` `hymnal_plan_to_form`,
  ~30 `pub(crate)`/private converters).
- **Engrave serializers** — `engrave/pitchname.rs:32` `pitch_class` … `:83`
  `event`; `engrave/escape.rs:7` `quoted`, `:25` `lyric_syllable`;
  `engrave/header.rs:20` `header`; `engrave/lyrics.rs:74` `lyric_definitions`;
  `engrave/score.rs:43` `voice_definitions`, `:65` `score_block`;
  `engrave/book.rs:50` `book`; `engrave/mod.rs:146` `engrave` (all render kernel
  types to LilyPond source).
- **Kernel domain logic** — `hymn/validate.rs:60` `validate`, `text/scan.rs:45`
  `scan`, `classify/texture.rs:114` `fits` / `:119` `fit_kind`,
  `classify/matching.rs:43` `match_tune`, `hymn/compat.rs:67` `refrain_counts` /
  `:89` `meter_fit`, `hymn/alignment.rs:171` `align` / `:178`
  `align_with_overrides`, `hymn/mod.rs:261` `pair`, `hymnal/mod.rs:176`
  `compose`, `hymnal/indices.rs` builders.
- **Fixtures & private helpers** — `tune/fixtures.rs` / `text/fixtures.rs`
  constructors; and one-off privates like `tune/duration.rs:8` `gcd64`,
  `hymn-render/src/lib.rs:313` `fnv1a` / `:322` `hash_hex`,
  `classify/matching.rs:36` `common_prefix_len`.

The repo *already* applies the discipline correctly where a representation is
**canonical**: `Meter`, `Slug`, `HymnClass`, `Degree`, `Contour`, `HymnId`,
`TextId` all carry `FromStr` + `Display` impls (`text/meter.rs:157`,
`common.rs:84`, `classify/code.rs:48`, …). This EPIC is that same discipline
applied to the remaining ~90 functions — **without** diluting it.

**What this EPIC does NOT do.** It does not change runtime behavior, byte output,
public *semantics*, or the corpus/golden files — every call becomes
`Type::method(args)` where it was `module::fn(args)`; the arguments and returns
are unchanged. It does not add a dependency, touch the `default = []` graph, or
alter feature gating. It does not invent new abstractions beyond the thin
namespace/impl types needed to host the moved functions. It is a **pure
mechanical + light-design refactor**, driven by the Gold Standard that a refactor
must *not* make a passing test fail.

---

## Status

**Done 2026-11-30.** All phases complete; `make no-free-fns` reports 0 in
code and 0 in tests.

| Component | Target host | Status |
|---|---|---|
| `codec/tokens.rs` (token parse/display) | `Token` codec namespace (feature-gated) | ✅ Done (Phase 1) |
| `codec/yaml.rs` (document parse/emit) | `Yaml` codec namespace | ✅ Done (Phase 2) |
| `codec/form.rs` (serde-form converters) | `to_domain`/`from_domain` on `*Form` types | ✅ Done (Phase 2) |
| `engrave/*` serializers | `Lily` engrave namespace | ✅ Done (Phase 3) |
| `hymn/validate.rs`, `text/scan.rs` | methods on `Hymn` / `HymnText` | ✅ Done (Phase 4) |
| `classify/{texture,matching}.rs` | methods on texture / tune types | ✅ Done (Phase 4) |
| `hymn/{compat,alignment,mod}.rs` | methods on the pairing aggregate | ✅ Done (Phase 4) |
| `hymnal/{mod,indices}.rs` (compose/index) | methods on `HymnalPlan` / `Hymnal` | ✅ Done (Phase 4) |
| `tune/fixtures.rs`, `text/fixtures.rs` | associated ctors on `Tune` / `HymnText` | ✅ Done (Phase 6) |
| private helpers (`gcd64`, `fnv1a`, …) | nested / assoc const fns | ✅ Done (Phase 5–6) |
| `hymn-render` (`diag.rs`, `lib.rs`) | methods on `Diagnostic` / render types | ✅ Done (Phase 5) |
| convention-guard (lint or check script) | `.claude/skills` or CI | ✅ Enforcing, `--strict` (Phase 6) |

---

## Goals

- Bring **every associated function** in `hymn-kernel` and `hymn-render` under a
  named **type** — struct, enum, or trait `impl` — so the codebase matches the
  `CLAUDE.md` convention.
- Preserve the **domain-kernel purity** guarantee: no output format becomes the
  canonical `Display`/`FromStr` of a domain type, and the `default = []` graph
  stays format-free.
- Reserve `FromStr`/`Display`/`TryFrom` for **canonical** representations only;
  route format-specific conversions through **feature-gated namespace types**.
- Land a **convention guard** so the rule is enforced by tooling, not vigilance.
- Zero behavioral change — the existing test suite and goldens pass **unchanged**.

## Scope

The concrete rules this refactor must obey:

- A function moves to `Type::method` where the argument it "belongs to" is
  obvious (`scan(text)` → `HymnText::scan`, `validate(hymn)` → `Hymn::validate`).
- A function that is a **format serializer** (YAML/token/LilyPond) hangs off a
  **codec/engrave namespace type** (e.g. `Yaml`, `Token`, `Lily`) under its
  existing feature gate — it does **not** become a `Display`/`FromStr` on the
  domain type. Rationale: LilyPond and YAML are two of many possible outputs;
  neither is "the" string form of a `Pitch`.
- Promote to a **trait impl** (`FromStr`/`Display`/`TryFrom`/`From`) **only** when
  the representation is the type's single canonical form — matching how `Meter`,
  `Slug`, `HymnClass` already work.
- **Byte-for-byte identical** output. Call sites change shape only.
- **Private-helper policy (decided):** the convention applies to associated
  functions of *all* visibilities, but private one-off helpers are the **lowest
  priority** (Phase 6) and may be hosted as `impl`-nested `fn`s or `const fn`
  associated items rather than forced into contrived public types. Where a private
  helper is genuinely generic (`common_prefix_len<T>`), a free `fn` nested *inside*
  the calling method body is an acceptable terminal state (it is then not a
  module-level item). This resolves the `CLAUDE.md` headline ("no free functions")
  vs. clause ("never a bare top-level `pub fn`") ambiguity in favor of: **no
  module-level `fn` of any visibility**, private helpers last.

---

## Domain map

| Convention concept | Code construct | Status |
|---|---|---|
| Canonical string form | `impl FromStr`/`Display` on the domain type | ✅ already used (Meter, Slug, …) |
| Format serializer (YAML) | `Yaml::*` namespace, `#[cfg(feature = "codec-yaml")]` | ❌ today free fns in `codec/yaml.rs` |
| Format serializer (token) | `Token::*` namespace | ❌ today free fns in `codec/tokens.rs` |
| Format serializer (LilyPond) | `Lily::*` namespace | ❌ today free fns in `engrave/*` |
| Domain operation on an aggregate | method on that aggregate | ❌ today free fns (`validate`, `pair`, …) |
| Test fixture constructor | associated ctor (`Tune::azmon`) | ❌ today free fns in `*/fixtures.rs` |

---

## Design

The unifying move: introduce **zero-sized namespace structs** for each format
seam, and **methods** for each domain operation. A zero-sized `struct Yaml;` with
inherent associated functions is idiomatic Rust for "a bag of related functions
that share a domain but no state" — it satisfies the convention, keeps the
functions grouped, and (unlike a trait impl) makes no claim that the format is
canonical. It also reads well at call sites: `Yaml::text_from_str(s)` says *which*
codec, where the free `yaml::text_from_str` relied on the `use` path.

### `Token` — token codec namespace

`crates/hymn-kernel/src/codec/tokens.rs`:

```rust
/// Namespace for the LilyPond-ish token grammar used by the YAML codec.
/// Zero-sized; groups the string↔domain token conversions.
pub struct Token;

impl Token {
    pub fn parse_pitch_class(s: &str) -> Result<PitchClass, String> { … }
    pub fn display_pitch_class(pc: &PitchClass) -> String { … }
    pub fn parse_pitch(s: &str) -> Result<Pitch, String> { … }
    pub fn display_pitch(p: &Pitch) -> String { … }
    pub fn parse_dur(s: &str) -> Result<Dur, String> { … }
    pub fn display_dur(d: &Dur) -> String { … }
    pub fn parse_time_sig(s: &str) -> Result<TimeSig, String> { … }
    pub fn display_time_sig(t: &TimeSig) -> String { … }
    pub fn parse_key(s: &str) -> Result<Key, String> { … }
    pub fn display_key(k: &Key) -> String { … }

    // private helpers become nested / private associated fns:
    fn parse_step(c: char) -> Result<Step, String> { … }
    fn step_letter(step: Step) -> char { … }
    fn accidentals(alter: i8) -> String { … }
}
```

**Why not `impl FromStr for Pitch` / `impl Display for Pitch`?** Because the token
grammar is *the codec's* representation, not the pitch's canonical identity. A
`Pitch` has no single "true" string form — LilyPond spells it one way, the codec
another, a future MusicXML adapter a third. Binding one of them to the type's
`Display` would (a) leak a format into the always-on kernel API the EPIC-00
charter keeps pure, and (b) mislead every future reader into thinking it is
canonical. The namespace keeps the pairing (`Token::parse_pitch` /
`Token::display_pitch`) legible without that claim.

### `Yaml` — document codec namespace

`crates/hymn-kernel/src/codec/yaml.rs`:

```rust
pub struct Yaml;

impl Yaml {
    pub fn text_from_str(s: &str) -> Result<HymnText, CodecError> { … }
    pub fn text_to_string(t: &HymnText) -> Result<String, CodecError> { … }
    // … tune / arrangement / pairing / hymnal_plan pairs …

    fn parse_form<F: DeserializeOwned>(s: &str) -> Result<F, CodecError> { … }
    fn emit<T: Serialize>(value: &T) -> Result<String, CodecError> { … }
    fn has_extension_keys(v: &Value) -> bool { … }
    fn strip_extension_keys(v: Value) -> Value { … }
}
```

The `codec/form.rs` converters (`text_from_form`, `event_to_form`, …) are the
serde DTO ⇄ domain mapping. These become **`impl` methods on the `*Form`
structs** — `TextForm::into_domain()` / `TextForm::from_domain(&HymnText)` — or,
where the shape fits, `impl TryFrom<&TextForm> for HymnText` /
`impl From<&HymnText> for TextForm`. `TryFrom`/`From` **is** appropriate here (it
is a total, canonical conversion between the form and the domain), so the form
layer is the one place trait impls are the right target rather than a namespace.

### `Lily` — engrave namespace

`crates/hymn-kernel/src/engrave/` (across `pitchname.rs`, `escape.rs`,
`header.rs`, `lyrics.rs`, `score.rs`, `book.rs`, `mod.rs`):

```rust
pub struct Lily;

impl Lily {
    pub fn pitch(p: &Pitch) -> String { … }
    pub fn key(k: &Key) -> String { … }
    pub fn event(e: &Event, slur_closes_here: bool) -> String { … }
    pub fn quoted(s: &str) -> String { … }
    pub fn header(hymn: &Hymn, opts: &EngraveOptions) -> String { … }
    pub fn engrave(hymn: &Hymn, opts: &EngraveOptions) -> LilySource { … }
    pub fn book(hymnal: &Hymnal, opts: &BookOptions) -> LilySource { … }
    // …score/lyric builders…
}
```

Same rationale as `Token`: LilyPond is an output *format*, so it is a namespace,
never a `Display`. `engrave(hymn, opts)` reads as `Lily::engrave(hymn, opts)`.

### Domain operations → methods on their aggregate

These are **not** format concerns — they are business logic that already takes the
aggregate as its first argument, so they become inherent methods:

| Free fn today | Becomes |
|---|---|
| `validate(hymn)` (`hymn/validate.rs:60`) | `Hymn::validate(&self) -> Vec<Violation>` |
| `scan(text)` (`text/scan.rs:45`) | `HymnText::scan(&self) -> Vec<ScanViolation>` |
| `pair(...)` (`hymn/mod.rs:261`) | `Hymn::pair(id, text, tune, arr, policy)` (assoc. ctor) |
| `align(text, melody)` (`hymn/alignment.rs:171`) | `Alignment::of(text, melody)` |
| `compose(plan, hymns)` (`hymnal/mod.rs:176`) | `Hymnal::compose(plan, hymns)` (assoc. ctor) |
| `fits` / `fit_kind` (`classify/texture.rs`) | methods on `TextTexture` (`self.fits(&tune)`) |
| `match_tune(...)` (`classify/matching.rs:43`) | assoc. fn on the match-result type |
| `refrain_counts` / `meter_fit` (`hymn/compat.rs`) | methods on `HymnText` / `Meter` |

`pair` and `compose` keep their current free-function ergonomics as **associated
constructors** (`Hymn::pair`, `Hymnal::compose`) — idiomatic, and they already
*produce* that aggregate.

### Fixtures → associated constructors

`tune/fixtures.rs::azmon()` → `Tune::azmon()`; `text/fixtures.rs::amazing_grace()`
→ `HymnText::amazing_grace()`, all under the existing `#[cfg(any(test, feature
= "fixtures"))]` gate. They already build the type they name.

### Convention guard

There is **no built-in clippy lint** for "no module-level functions." Two viable
guards, cheapest first:

1. A small **check script** (`.claude/skills/domain-kernel/scripts/` already hosts
   `check_purity.py`; add `check_no_free_fns.py`) that greps for module-level
   `fn`/`pub fn` outside `impl`/`mod tests` and exits non-zero — wired into the
   `Verification` block and CI. Pragmatic, no new deps.
2. A `clippy.toml` + `#![deny]` approach is **not** available for this rule
   without a custom dylint lint; deferred unless (1) proves too coarse.

Phase 0 lands guard (1) *disabled/reporting-only*, so each later phase can flip a
subsystem to clean and watch the count fall to zero.

---

## Work Items

### Phase 0 — Guard & baseline

- [x] **0a.** Add `check_no_free_fns.py` (report-only): prints every module-level
  `fn` outside `impl`/`#[cfg(test)]`, with a current baseline count (~90). Target:
  `.claude/skills/domain-kernel/scripts/check_no_free_fns.py`.
  *Done:* tests in `test_check_no_free_fns.py` (15). Real baseline is **142**
  in code + **32** helpers in test code (the ~90 estimate missed examples,
  `classify/identity.rs`, `classify/code.rs`, `text/meter.rs`, …). Test-code
  helpers are in scope too (owner's global rule: "test modules follow the same
  rule"); Phase 6 flips the guard to `--strict`.
- [x] **0b.** Confirm `cargo test --all-features` and the render goldens are green
  at HEAD — this is the frozen reference the refactor must not disturb.

### Phase 1 — Token codec (`codec/tokens.rs`)

- [x] **1.** Introduce `pub struct Token;`; move the 10 `parse_*`/`display_*` and 3
  private helpers into `impl Token`. Update call sites in `codec/form.rs`.
- [x] **2.** Tests unchanged; `mod tests` in `tokens.rs` re-points to `Token::*`.
  Assert round-trips still hold. *Done:* the one test helper
  (`pitch_roundtrips`) is inlined into its only test. Guard: 142 → 129 code,
  32 → 31 test.

### Phase 2 — Document codec (`codec/yaml.rs`, `codec/form.rs`)

- [x] **3.** `pub struct Yaml;`; move the 10 document `*_from_str`/`*_to_string`
  and the private `parse_form`/`emit`/extension-key helpers into `impl Yaml`.
- [x] **4.** Convert `codec/form.rs` converters to `From`/`TryFrom` impls (or
  `*Form` methods where the pair is not total). Update `Yaml` to call them.
- [x] **5.** `tests/corpus_roundtrip.rs` updates `yaml::` → `Yaml::`; assertions
  unchanged.
  *Done:* every `*Form` got `to_domain(&self)` / `from_domain(&T)` methods
  (not `TryFrom`/`From`: that would add trait impls to public domain types
  naming crate-private form types). The year, public-domain-basis and
  lyric-line grammars moved into `Token`. `Yaml` is re-exported as
  `codec::Yaml`; callers in `hymn-render` (lib, example, tests) updated. The
  `arb_tune` proptest helper moved onto a test-only `Gen` type. Guard:
  129 → 83 code, 31 → 30 test.

### Phase 3 — Engrave (`engrave/*`)

- [x] **6.** `pub struct Lily;`; move `pitchname`, `escape`, `header`, `lyrics`,
  `score`, `book`, and `engrave/mod.rs::engrave`/`book` into `impl Lily`
  (private helpers as private assoc. fns).
- [x] **7.** Golden LilyPond output byte-identical (`cargo test -p hymn-kernel`
  engrave goldens + `hymn-render` integration).
  *Done:* `Lily` is declared in `engrave/mod.rs`; each submodule keeps its
  functions in its own `impl Lily` block, at the same visibility as before.
  `engrave::book` and `engrave::engrave` are now `Lily::book` /
  `Lily::engrave`. Goldens unchanged. Guard: 83 → 59 code.

### Phase 4 — Kernel domain operations

- [x] **8.** `Hymn::validate`, `HymnText::scan`, `Hymn::pair` (assoc. ctor),
  `Alignment::of`, `align_with_overrides` → method.
- [x] **9.** `TextTexture::fits`/`fit_kind`, `match_tune` → assoc.,
  `refrain_counts`/`meter_fit` → methods.
- [x] **10.** `Hymnal::compose` (assoc. ctor); `hymnal/indices.rs` builders →
  assoc. fns on the index/`Hymnal` types.
  *Done:* `hymn.validate()`, `text.scan()`, `Hymn::pair(…)`,
  `Alignment::of` / `Alignment::of_with_overrides`, `text.refrain_counts()`,
  `meter.fit(refrain, capacity)` (was `meter_fit`), `texture.fits(&tune)` /
  `fit_kind`, `Match::rank` (was `match_tune`), `Hymnal::compose`. Private
  helpers went onto the same types (`Hymn::rights_coherent`,
  `Alignment::align_stanza`, `Indices::sort_key`, …). Doc links updated.
  Guard: 59 → 37 code.

### Phase 5 — `hymn-render`

- [x] **11.** `diag.rs::parse` → `Diagnostic::parse` (or `Diagnostics::parse`);
  `severity_of`/`parse_line` → private assoc. fns.
- [x] **12.** `lib.rs::cache_key`/`requested_formats`/`collect_artifacts` →
  methods/assoc. fns on the render request/result types.
  *Done:* `Diagnostic::parse` / `Diagnostic::parse_line`, `Severity::of`;
  `req.cache_key(src, version)` (was `cache_key(src, req, version)`),
  `formats.list()`, `Artifact::collect`, `LilyVersionFound::pinned()`, and a
  private `Fnv1a` type for `hash` / `hex` (Phase 6's `fnv1a`/`hash_hex` item,
  done here). The `render_corpus` example's helpers moved onto `SeedCorpus`;
  the integration tests' helpers onto `Fixture`. `hymn-render` now has no free
  functions. Guard: 37 → 24 code, 30 → 28 test.

### Phase 6 — Private helpers & guard flip

- [x] **13.** `gcd64` → assoc. `const fn` on the duration/ratio type; `fnv1a` /
  `hash_hex` → assoc. on a cache-key type; `common_prefix_len` → nested fn inside
  its caller or generic assoc. fn.
- [x] **14.** Flip `check_no_free_fns.py` to **enforcing** (exit non-zero on any
  finding); wire into `Verification` + CI. Baseline count must be **0**.
  *Done:* fixtures are now `HymnText::amazing_grace()`, `Tune::azmon()`,
  `Arrangement::azmon_satb()`, … (builders on private `Notes` / `Words`);
  `Dur::gcd64`, `MeterSignature::of`, `MeterAlias::from_token`,
  `HymnClass::{join,parse}_dotted`, `TextKey::fold_*`, and private
  `Melody::{lyric_pitches,final_note}` in `classify/identity.rs`. The
  `hymn_text_tour` example's helpers are on `Tour`. Every test-module helper
  is on a test-only `Fixture` type (`#[test]` fns stay free — the harness
  needs them). New `make no-free-fns` runs the guard's tests and then the
  guard with `--strict`; it is part of `make purity` and `make ayce`, and CI
  runs it in a new `conventions` job. Count: **0** in code, **0** in tests.

### Phase 7 — Docs

- [x] **15.** Add this EPIC's row to `docs/ROADMAP.md`; note the convention +
  guard in `docs/TECHNICAL_DEBT.md` (close the item this EPIC pays down).
  *Done:* ROADMAP row + spine note; TECHNICAL_DEBT closing note; BACKLOG row.

---

## Test Plan

No new *behavioral* tests — the whole point is that the existing suite proves the
refactor inert. The guard is the one new assertion:

- `check_no_free_fns.py` — exits 0 iff no module-level `fn` remains outside
  `impl`/`#[cfg(test)]`. Pins the convention.
- **Existing suites, unchanged assertions:** `codec` round-trips
  (`tokens.rs`/`yaml.rs` `mod tests`, `tests/corpus_roundtrip.rs`), engrave
  goldens, `hymn-render/tests/integration.rs`. Any diff in their *expected values*
  is a bug in the refactor, not the test.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/codec/tokens.rs` | → `impl Token` |
| `crates/hymn-kernel/src/codec/yaml.rs` | → `impl Yaml` |
| `crates/hymn-kernel/src/codec/form.rs` | → `From`/`TryFrom` on `*Form` |
| `crates/hymn-kernel/src/engrave/*.rs` | → `impl Lily` |
| `crates/hymn-kernel/src/hymn/{validate,alignment,compat,mod}.rs` | → methods on `Hymn`/`Alignment` |
| `crates/hymn-kernel/src/text/scan.rs` | → `HymnText::scan` |
| `crates/hymn-kernel/src/classify/{texture,matching}.rs` | → methods/assoc. |
| `crates/hymn-kernel/src/hymnal/{mod,indices}.rs` | → `Hymnal::compose`, index assoc. fns |
| `crates/hymn-kernel/src/{tune,text}/fixtures.rs` | → assoc. constructors |
| `crates/hymn-render/src/{diag,lib}.rs` | → methods/assoc. |
| `.claude/skills/domain-kernel/scripts/check_no_free_fns.py` | convention guard (new) |

## Reuse (do NOT recreate)

- `crates/hymn-kernel/src/text/meter.rs:157` (`impl FromStr for Meter`) +
  `:201` (`impl Display`) — the **canonical-representation pattern** to copy when
  a conversion truly is canonical (form layer), and the counter-example for when
  it is not (token/YAML/LilyPond serializers).
- `crates/hymn-kernel/src/common.rs:84` (`impl FromStr for Slug`) — same.
- `.claude/skills/domain-kernel/scripts/check_purity.py` — the existing guard
  script to mirror for `check_no_free_fns.py` (same invocation shape, same CI slot).
- `crates/hymn-kernel/src/tune/mod.rs:47` — the `FromStr`/`Display` **macro**
  already used for token-ish types; reuse rather than hand-rolling if the form
  conversions want it.

## Compatibility

- **Preserves** all runtime behavior, byte output, corpus/goldens, feature gating,
  and the `default = []` pure graph. **Adds** the namespace types (`Token`,
  `Yaml`, `Lily`) and moves functions onto types. **Breaks** the *call syntax*
  (`module::fn` → `Type::method`) — an internal, compile-checked change; no
  published crate consumes this API yet (pre-1.0, no downstream pin), so no
  external breakage. Re-exports may be kept as `#[deprecated]` thin wrappers if a
  gentler internal migration is wanted (optional; default is a clean cut).

## Dependencies

- **Blocks:** nothing hard. Lightly eases EPIC-10 (WIT boundary) — a kernel whose
  operations are already `Type::method` maps more cleanly to component exports.
- **Built on:** EPIC-04 (YAML codec), EPIC-05 (engrave), EPIC-06 (render),
  EPIC-09 (composition), EPIC-12 (classify) — this refactors what they built.
- **Related:** EPIC-00 (Domain Kernel Charter — the purity guarantee this EPIC
  must not violate); EPIC-66 (prior cross-cutting kernel-wide tidy, same spirit).

## Verification

```bash
# behavior frozen — every existing test passes with UNCHANGED expectations
cargo test --all-features
cargo test --doc --all-features

# purity + no-free-fn guard both clean
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
make no-free-fns   # guard tests + check_no_free_fns.py --strict on both crates

# lints clean, default graph still format-free
cargo clippy --all-targets --all-features -- -D warnings
cargo check -p hymn-kernel --no-default-features --lib

# render goldens byte-identical (LilyPond output must not move)
cargo test -p hymn-render
```

Exit criteria:

1. `check_no_free_fns.py` reports **0** module-level functions across both crates.
2. Every pre-existing test passes with its **original** expected values — no golden
   or corpus round-trip value changed (the Gold-Standard proof the refactor is
   behavior-preserving).
3. No domain type gained a `Display`/`FromStr` for a *format* (YAML/token/
   LilyPond); those live on `Token`/`Yaml`/`Lily`. `cargo check
   --no-default-features` still builds a format-free kernel.
4. `docs/ROADMAP.md` carries the EPIC-13 row; `docs/TECHNICAL_DEBT.md` item closed.
