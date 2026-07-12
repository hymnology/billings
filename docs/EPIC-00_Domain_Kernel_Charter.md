# EPIC-00: Domain Kernel Charter & Scaffold (CHARTER)

## Context

Greenfield. Before this EPIC there was a claude.ai Project description and a
website from the late 1990s. This EPIC plants the seed: it names the domain,
commits the project to the kernel constraint, and lands the workspace scaffold
with the constraint already machine-enforced.

The heritage matters because it *is* the argument. christmassongbook.net
presented Christmas carols with in-browser playback via the proprietary
Beatnik plugin. The plugin died with the NPAPI plugin era; the site's musical
content — public-domain carols, arranged and paired with texts — was coupled
to its renderer and rotted with it. Hymn is the same repertoire ambition with
the coupling inverted: **the domain is pure and permanent; every renderer is a
disposable adapter.** (Details of the original site to be filled in from the
Wayback Machine — the 2004-01-02 snapshot — which was unreachable from the
authoring environment; see Work Item 2c.)

This EPIC does **not** implement any domain type. `hymn-kernel` ships empty on
purpose (`crates/hymn-kernel/src/lib.rs:32-39` — module list is commented
out); the domain arrives kata by kata starting at EPIC-01.

---

## Status

As of the initial scaffold commit, 2026-07-12:

| Component | Status |
|---|---|
| Cargo workspace + empty pure kernel crate (`Cargo.toml:1-3`, `crates/hymn-kernel/`) | **Complete** |
| Pure-by-default feature policy (`crates/hymn-kernel/Cargo.toml:13`, `default = []`) | **Complete** |
| Kernel-scoped clippy purity lints (`crates/hymn-kernel/clippy.toml`) | **Complete** |
| cargo-deny bans on format/runtime/transport/storage crates (`deny.toml:13-28`) | **Complete** |
| CI purity workflow (`.github/workflows/kernel-purity.yml`) | **Complete** (both jobs green on GitHub — run `29210243700`, 2026-07-12) |
| Governing skills committed (`.claude/skills/domain-kernel/`, `.claude/skills/epic/`) | **Complete** |
| Charter (this document) + `docs/ROADMAP.md` + EPIC series 00–12 | **Complete** |
| Corpus licensing policy (public-domain provenance rules) | Planned (deepened in EPIC-07) |

---

## Goals

- Name the **domain kernel**: hymn **texts**, **tunes**, **arrangements**,
  their **pairings**, and composed **hymnals** — pure, delivery-agnostic,
  narrow-boundaried.
- Make the purity constraint **enforceable from day zero**, not aspirational:
  lints, dependency bans, and CI land before the first domain type does.
- Fix the **build order** (ROADMAP) and the **methodology** (EPICs as domain
  katas, test-obsessed, honesty rules).

## Scope

The kernel constraint, stated as the invariants this repo enforces:

- **Pure**: every public kernel operation is a total function — values in,
  values out. No fs/net/env/process/clock/randomness. Kernel functions take
  `&str`/bytes, never `Path`.
- **No format crate in the public API**: `serde` traits allowed; concrete
  format crates (YAML libs etc.) never appear in public signatures — opaque
  error types own the seam (EPIC-04).
- **Pure by default**: `default = []` forever. Convenience is opt-in.
- **Delivery-agnostic**: no CLI/HTTP/UI/DB awareness in the kernel.
- **Projection, not secrecy**: hymnody has no hidden information between
  adversaries, so the classic `view_for(state, actor)` invariant maps here to
  **part extraction** — `part(hymn, voice)` projects a chorister's view (the
  tenor line with its lyrics) out of the full arrangement (EPIC-02/03).
- **Narrow boundary**: the kernel surface stays small enough to state as a
  WIT world (EPIC-10).

---

## Design

### Workspace shape

One kernel crate, adapters as siblings, the boundary as a component:

| Crate | EPIC | Purity |
|---|---|---|
| `crates/hymn-kernel` | 01–05, 09 | pure; all three gates apply |
| `crates/hymn-render` | 06 | impure by design (spawns `lilypond`) |
| `crates/hymn-ingest` | 07 | impure pipeline; pure MusicXML mapping lives in the kernel as a feature |
| `crates/hymn-store` | 08 | impure (SQLite) |
| `crates/hymn-component` | 10 | pure guest; purity structurally enforced by a no-import world |
| `hymn-web` (repo TBD) | 11 | delivery |

### Gate placement (the one non-obvious choice)

`clippy.toml` lives at `crates/hymn-kernel/clippy.toml`, **not** the workspace
root: clippy resolves config from the crate directory upward, so the
disallowed-types/methods lists bind the kernel while future adapter crates —
whose whole job is `std::fs`, `std::process::Command`, and sockets — lint
clean without blanket `#![allow]`s. `deny.toml` stays at the root because the
dependency-graph ban is workspace-wide policy; when adapters legitimately need
banned crates, the ban gets *scoped* (per EPIC-06/08), never deleted.

### Methodology binding

The committed skills govern the work: `.claude/skills/domain-kernel/` defines
and enforces the kernel constraint; `.claude/skills/epic/` defines this
document form. Every EPIC names its Things, Requirements, and Business Logic,
and drives them out test-first — *"write a test that fails testing one
individual scenario, make it pass, refactor, repeat."* Status tables report
only landed, cited code. The Gold Standard holds: a real behavioral change
must make a previously passing test fail.

---

## Work Items

### Phase 0 — Scaffold (landed with this EPIC)

- [x] **0a.** Cargo workspace with `crates/hymn-kernel`, `default = []`,
      empty lib compiling under `#![forbid(unsafe_code)]` +
      `#![warn(missing_docs)]` (`crates/hymn-kernel/src/lib.rs`).
- [x] **0b.** Purity gates: kernel-scoped `clippy.toml`, root `deny.toml`
      bans, `.github/workflows/kernel-purity.yml`.
- [x] **0c.** Skills committed under `.claude/skills/`.
- [x] **0d.** `docs/ROADMAP.md` with numbering policy + the EPIC-00…12 series.
- [x] **0e.** Green: `cargo check --no-default-features --lib` and
      `cargo clippy --all-targets -- -D warnings` (run 2026-07-12, both clean).

### Phase 1 — Repo activation (owner: Christoph)

- [x] **1a.** Pushed to GitHub (`origin` = `github.com/hymnology/billings`); the
      `kernel-purity` workflow runs green (run `29210243700`, both jobs success,
      2026-07-12).
- [x] **1b.** License pair decided: dual `MIT OR Apache-2.0` (matching pkcore),
      with `LICENSE-APACHE` + `LICENSE-MIT` (`Copyright (c) 2026 folkengine`) and
      a README `## License` section replacing the prior GPL-v3 `LICENSE`. The
      *code* license stays separate from corpus provenance (EPIC-07).
- [x] **1c.** `cargo deny check bans` runs in CI — the workflow's `lints` job
      ("Kernel lints (clippy + deny bans)") passed in run `29210243700`.

### Phase 2 — Charter enrichment

- [ ] **2a.** Fill in the christmassongbook.net section from the Wayback
      snapshot (song list, how Beatnik was embedded, index structure).
- [ ] **2b.** Record the corpus licensing policy: what counts as verified
      public domain (pre-1929 US publication, or explicit dedication), and
      where provenance lives (per-file `source:` blocks, EPIC-04 schema).
- [ ] **2c.** Optional: adapt `DOMAIN_KERNEL_CHARTER.md` from the skill assets
      into a standalone positioning doc if Hymn is written up publicly.

---

## Test Plan

- The purity workflow **is** the test of this EPIC: pure build compiles;
  `cargo tree --no-default-features` contains no banned crate; clippy holds
  under `-D warnings`. (No domain tests exist yet — no domain code exists.)

## Key Files

| File | Role |
|---|---|
| `Cargo.toml` | workspace; reserved adapter members documented |
| `crates/hymn-kernel/Cargo.toml` | pure-by-default feature policy |
| `crates/hymn-kernel/src/lib.rs` | kernel doc-spine; module map for EPICs 01–09 |
| `crates/hymn-kernel/clippy.toml` | kernel-scoped purity lints |
| `deny.toml` | workspace dependency bans |
| `.github/workflows/kernel-purity.yml` | the testable definition of "kernel" |
| `docs/ROADMAP.md` | numbering policy + series |

## Reuse (do NOT recreate)

- `.claude/skills/domain-kernel/references/invariants.md` — canonical
  invariant definitions; EPICs cite these rather than restating.
- `.claude/skills/domain-kernel/scripts/check_purity.py` — deterministic
  purity checker; run it in reviews of every kernel EPIC.
- `.claude/skills/epic/references/epic-template.md` — the skeleton every
  subsequent EPIC copies.

## Compatibility

- **Preserves** nothing (greenfield). **Adds** the workspace and the
  constraint. **Breaks** nothing.

## Dependencies

- **Blocks:** every other EPIC (01–11).
- **Built on:** the `domain-kernel` and `epic` skills; the pkcore/cardpack
  methodology corpus.
- **Related:** christmassongbook.net (heritage, EPIC-11).

## Verification

```bash
cargo check --no-default-features --lib
cargo clippy --all-targets -- -D warnings
cargo deny check bans   # after 1c
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria:

1. Pure build green with zero dependencies in the default graph.
2. Purity checker reports no violations on the (empty) kernel.
3. CI runs the purity workflow on every push once the repo is on GitHub.
