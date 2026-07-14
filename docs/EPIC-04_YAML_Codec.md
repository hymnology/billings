# EPIC-04: YAML Codec & Corpus Schema (YAML)

## Context

EPICs 01–03 give the kernel its aggregates as Rust values with test-fixture
constructors. The project's stated substrate, though, is *"a yaml based file
defining the individual hymns, related reference material and their
metadata"* — the corpus is **files first**: human-authored, human-reviewed,
git-diffable. This EPIC gives every aggregate a YAML form and the kernel a
codec seam that **does not break a single purity invariant**.

The three invariants that bite here (see
`.claude/skills/domain-kernel/references/invariants.md` §§1–3):

- codec functions take `&str` and return `String` — never a path;
- no format crate appears in any public signature — an opaque `CodecError`
  owns the seam;
- `default = []` survives — serde and the YAML crate are opt-in features.

Not in scope: reading directories of files (adapters do that — EPIC-07/08),
schema *migration* tooling (deferred until a second schema version exists),
MusicXML (EPIC-07).

---

## Status

| Component | Status |
|---|---|
| Format-crate decision (serde_yaml is archived) | **Done** (`serde_yaml_ng`) |
| `serde` feature: derives on schema structs | **Done** (on `codec::form::*`, not domain types) |
| `codec-yaml` feature: from_str/to_string per aggregate | **Done** (8 functions) |
| Opaque `CodecError` | **Done** (boxed seam, `location()`) |
| Corpus schema doc (`docs/SCHEMA.md`) + on-disk conventions | **Done** |
| `full` umbrella feature + CI ripple | **Done** |
| Round-trip property tests | **Done** (unit + proptest + `include_str!` corpus) |

---

## Goals

- Every aggregate (**HymnText**, **Tune**, **Arrangement**, plus the pairing
  record) round-trips YAML ↔ value with **semantic identity**.
- A **documented schema** a human can author against — the corpus is an
  authoring format, not a serialization dump.
- The purity gates stay green **by construction**, and the CI matrix now
  proves both worlds: pure build *and* full-featured tests.

## Scope

- YAML documents are one aggregate per file. Corpus layout convention
  (consumed by EPIC-07/08, defined here):
  `corpus/texts/<slug>.yaml`, `corpus/tunes/<slug>.yaml`,
  `corpus/arrangements/<tune-slug>/<slug>.yaml`,
  `corpus/pairings/<slug>.yaml`.
- The **pairing file** stores the id-triple + policy + optional alignment
  overrides — the corpus form of EPIC-03's `pair()` inputs, realized into a
  `Hymn` at load time by adapters.
- Kebab-case keys; meters written in display form (`"CM"`, `"8.7.8.7.D"`);
  pitches in scientific notation (`"F#4"`); durations as `"4."`-style tokens —
  the schema optimizes for the *hand that types it*.
- Unknown fields are errors (typo protection for hand-authored files), with
  an explicit `x-` extension prefix escape hatch.

---

## Design

### Feature topology

`crates/hymn-kernel/Cargo.toml` gains:

```toml
[features]
default = []                       # unchanged, forever
serde = ["dep:serde"]
codec-yaml = ["serde", "dep:<yaml-crate>"]
full = ["codec-yaml"]

[dependencies]
serde = { version = "1", features = ["derive"], optional = true }
<yaml-crate> = { version = "…", optional = true }
```

**Work item 0a decides `<yaml-crate>`**: `serde_yaml` is archived upstream
(and banned in `deny.toml:15`); candidates are `serde_yaml_ng`,
`serde_norway`, and a `saphyr`-based route. Decision criteria: maintenance
signal, YAML 1.2 correctness, error spans (line/col for authoring
diagnostics). The chosen crate joins `deny.toml`'s ban list *for the default
graph* the same way — banned by name, permitted only via the feature.

> **0a decision (corrigendum).** Chosen: **`serde_yaml_ng` v0.10`**. It is the
> maintained drop-in successor to the archived `serde_yaml` — same serde data
> model, so the `codec::form` schema structs derive `Serialize`/`Deserialize`
> directly, and its `Error::location()` gives the `(line, col)` spans
> `CodecError::location()` surfaces for authoring diagnostics. `serde_norway`
> was a close second (equivalent serde fit); the `saphyr` route was declined
> for this EPIC because hand-walking YAML nodes into forms is materially more
> code for no round-trip benefit. `serde_yaml_ng` is added to `deny.toml` and
> the CI `BANNED` list so it can never enter the pure default graph — it is
> reachable only through the `codec-yaml` feature.
>
> **Note on the `serde` feature.** Per the Design (*Authoring-format
> intermediates*), serde derives live on `codec::form::*` **only**; the domain
> aggregates stay serde-free. The `serde` feature is therefore the dependency
> toggle `codec-yaml` builds on, not a set of derives on domain types — the
> Status-table phrase "derives on all aggregates" is realized as "derives on
> the schema structs that mirror the aggregates."

### The seam

`crates/hymn-kernel/src/codec/mod.rs` (new, `#[cfg(feature = "codec-yaml")]`):

```rust
/// Opaque: the format crate never crosses the public API.
pub struct CodecError(Box<dyn core::error::Error + Send + Sync>);
impl CodecError {
    /// Best-effort location for authoring diagnostics.
    pub fn location(&self) -> Option<(usize, usize)>;
}

pub mod yaml {
    pub fn text_from_str(s: &str) -> Result<HymnText, CodecError>;
    pub fn text_to_string(t: &HymnText) -> Result<String, CodecError>;
    pub fn tune_from_str(s: &str) -> Result<Tune, CodecError>;
    pub fn tune_to_string(t: &Tune) -> Result<String, CodecError>;
    pub fn arrangement_from_str(s: &str) -> Result<Arrangement, CodecError>;
    pub fn arrangement_to_string(a: &Arrangement) -> Result<String, CodecError>;
    pub fn pairing_from_str(s: &str) -> Result<PairingRecord, CodecError>;
    pub fn pairing_to_string(p: &PairingRecord) -> Result<String, CodecError>;
}
```

The single place the format crate's error type may appear is the internal
`From<<yaml-crate>::Error> for CodecError` impl that boxes it — the adapter
seam, per invariants.md §2.

### Authoring-format intermediates

Serde derives target **schema structs** (`codec::form::*`), not the domain
types directly, converted via `TryFrom` both ways. Rationale: the domain
types stay free of serde attributes and schema politics (`Syllable` as a
plain string with `-` splits in YAML vs. a struct in the kernel; `"F#4"` vs.
`Pitch { .. }`), and schema evolution never forces a domain-type change.
This costs a mapping layer; it buys the kernel's independence from its own
authoring format — which is the whole point of this repo.

### Schema sketch (full grammar in `docs/SCHEMA.md`, work item 3a)

```yaml
# corpus/texts/while-shepherds-watched.yaml
id: while-shepherds-watched
incipit: While shepherds watched their flocks by night
language: en
meter: CM
attribution:
  authors: [{ name: Nahum Tate, years: 1652-1715 }]
rights: { public-domain: pre-1929 }
stanzas:
  - - While shep-herds watched their flocks by night   # `-` marks syllable breaks
    - All seat-ed on the ground
    - …
```

---

## Work Items

### Phase 0 — Decisions & gating

- [x] **0a.** Chose `serde_yaml_ng` (corrigendum note above); `deny.toml` gains
      the ban (default-graph only).
- [x] **0b.** Feature topology (`serde`/`codec-yaml`/`full`) + optional deps;
      **CI ripple**: `kernel-purity.yml` keeps the no-default job, adds
      `serde_yaml_ng` to `BANNED`, and the `lints` job now runs
      `cargo test --features full` and `clippy --features full`.

### Phase 1 — Forms & derives

- [x] **1a.** `codec::form` schema structs for text/tune/arrangement/pairing +
      the `codec::tokens` scalar grammar (`"F#4"`, `"4."`, keys, time sigs —
      reusing EPIC-01/02 `FromStr`s); conversions both directions.
- [x] **1b.** Deny-unknown-fields + `x-` escape. Test
      `unknown_field_is_rejected_with_a_location` (typo `incipt:`),
      `x_prefixed_extension_fields_are_ignored`,
      `unknown_field_alongside_extension_still_rejected`.

### Phase 2 — Codec functions

- [x] **2a.** The eight `yaml::*` functions + opaque `CodecError`. Round-trip
      semantic-identity tests for all four aggregates.
- [x] **2b.** Property round-trip over generated tunes
      (`tune_yaml_round_trip_is_identity`, proptest, dev-only).

### Phase 3 — Schema documentation & seed corpus

- [x] **3a.** `docs/SCHEMA.md`: full grammar, every field, authoring
      conventions, worked text/tune/arrangement/pairing examples.
- [x] **3b.** Seeded `corpus/` with the EPIC-01/02/03 fixtures as real YAML;
      `tests/corpus_roundtrip.rs` (feature = full) `include_str!`s them and
      realizes the pairing into a validated `Hymn` — path-free.

---

## Test Plan

- Round-trip identity per aggregate (unit + property) — pins fidelity.
- Unknown-field rejection with location — pins authoring safety.
- `include_str!` corpus tests — pins schema-doc ↔ code agreement.
- Purity: `cargo check --no-default-features` green **and**
  `cargo tree --no-default-features` free of serde + YAML crate — pins
  invariant 3.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/codec/mod.rs` | CodecError + yaml functions |
| `crates/hymn-kernel/src/codec/form.rs` | schema structs + TryFrom |
| `docs/SCHEMA.md` | the human authoring contract |
| `corpus/**` | seed corpus (fixtures as YAML) |
| `.github/workflows/kernel-purity.yml` | gains the `--features full` test leg |

## Reuse (do NOT recreate)

- `FromStr`/`Display` on `Meter` (EPIC-01) and pitch/duration tokens
  (EPIC-02) — the schema's scalar grammar is those impls; forms call them.

## Compatibility

- **Preserves** the pure default build byte-for-byte. **Adds** three features
  and the codec module. **Breaks** nothing.

## Dependencies

- **Blocks:** EPIC-07, EPIC-08 (both consume the codec + schema), EPIC-05
  (uses seed corpus for golden tests).
- **Built on:** EPIC-01, EPIC-02, EPIC-03.
- **Related:** EPIC-10 (the WIT boundary reuses this codec as its transport).

## Verification

```bash
cargo check --no-default-features --lib
cargo tree --no-default-features --edges normal   # no serde, no yaml crate
cargo test --features full
cargo clippy --all-targets --features full -- -D warnings
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria:

1. All aggregates round-trip semantically; seed corpus parses via
   `include_str!` tests.
2. Pure graph contains neither serde nor the YAML crate; full graph passes
   the same clippy wall.
3. `docs/SCHEMA.md` suffices to hand-author a new hymn text without reading
   Rust.
