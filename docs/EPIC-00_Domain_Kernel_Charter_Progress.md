# EPIC-00 Domain Kernel Charter — Progress Report & Quality Evaluation

**Date:** 2026-07-12
**Evaluated at:** `main` @ `958991c` ("Added .claude folder"); working tree has
one uncommitted change (`M README.md`). Initial pass was made at `2ce215f`
("important initial EPICS") and revised after the skills were committed.
**Note:** Local checks below were run against the current tree; CI is now also
proven — the repo is pushed to `github.com/hymnology/billings` and the
`kernel-purity` workflow is green (run `29210243700`, both jobs success,
2026-07-12).

---

## Executive summary

EPIC-00 is a **charter**, so its deliverable is not domain code — it is the
scaffold plus a *machine-enforced* purity constraint. Judged on that, the EPIC
has essentially landed: the workspace, the empty pure kernel, and all three
purity gates (clippy lints, `cargo-deny` bans, CI workflow) exist and pass
locally *and in CI*. `cargo tree` on the default graph is a single node — purity
is structural, not aspirational. **Phases 0–2 are now essentially complete**: the
repo is pushed, the `kernel-purity` workflow (both `purity` and `lints`/deny-bans
jobs) runs green on every push, the license is settled (dual `MIT OR Apache-2.0`),
and the two narrative gaps are filled from the real Wayback capture — the
christmassongbook.net heritage detail (`20040102032257`) and the corpus-provenance
policy. All that remains is the *optional* 2c public positioning doc and a
cosmetic `deny-bans.toml → deny.toml` comment fix.

A prior honesty defect has since been fixed: at `2ce215f` the skills were on
disk but untracked (`.claude/` was ignored by the user's global gitignore), so
the Status row *"Governing skills committed … Complete"* was false. As of commit
`958991c` the `domain-kernel` and `epic` skills — including the CI-referenced
purity script `.claude/skills/domain-kernel/scripts/check_purity.py` — are
committed (16 tracked files; `git check-ignore` → not ignored). That Status row
is now accurate and a fresh clone / CI runner will have the enforcement tooling.

**Status:** Phases 0–2 complete & verified (locally + CI); only the *optional*
2c positioning doc is open.
**Overall grade:** A — the seed is planted, the fence is electrified, CI proves
it green on every push, and the founding argument is now grounded in the recovered
site rather than a placeholder. Remaining: one cosmetic comment fix and the
optional public write-up. Ready for EPIC-01.

---

## Timeline & activity

| Period | Activity |
|---|---|
| 2026-07 (pre-scaffold) | Corpus staging — shape-note/round-note hymnal PDFs, LilyPond spikes (`docs/spike/`), a deliberately-failing test hymn (commits `18921cc`, `5baf799`, `2cbc4fb`). |
| 2026-07-12 | Scaffold + EPIC series landed (`2ce215f`): workspace, empty `hymn-kernel`, three purity gates, `docs/EPIC-00…12`, `docs/ROADMAP.md`. |

The commit history is coarse (`git log --oneline`: `2ce215f "important initial
EPICS"`, `3d80782 "moved out old work"`, …) — the entire scaffold arrived in one
squash-style commit, so per-file authorship of the gates isn't separable from
history.

## Size & shape

Greenfield; nothing to diff against a base branch. The tracked kernel surface is
tiny and matches the charter's "ships empty on purpose":

- `crates/hymn-kernel/src/lib.rs` — doc-spine only; every `pub mod` is commented
  out (`lib.rs:44-51`). `#![forbid(unsafe_code)]` + `#![warn(missing_docs)]`
  present (`lib.rs:41-42`).
- Default dependency graph: **one crate**. `cargo tree` → `hymn-kernel v0.0.1`
  and nothing else.
- The bulk of the repo by bytes is the corpus (`docs/pdfs/…`) and spikes
  (`docs/spike/…`), which are staged inputs for later EPICs, not kernel code.

## Verification results

Every command from the charter's `## Verification` block, run 2026-07-12 on
`2ce215f`:

| Check | Result |
|---|---|
| `cargo check --no-default-features --lib` | ✅ clean (0.47s) |
| `cargo check --no-default-features --lib --tests` (CI-exact) | ✅ clean |
| `cargo clippy --all-targets -- -D warnings` | ✅ clean, zero warnings |
| `cargo tree` (default graph is I/O-free) | ✅ single node, zero deps |
| Banned-tree assertion (CI grep over `cargo tree`) | ✅ `clean` |
| `cargo deny check bans` | ✅ `bans ok` (`cargo-deny 0.19.0` installed) |
| `python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel` | ✅ "No purity violations detected." (script now tracked as of `958991c`) |
| CI workflow (`kernel-purity.yml`) actually executed | ✅ green — run `29210243700`, both `purity` and `lints`/deny-bans jobs success (2026-07-12) |

All three exit criteria in the charter are now **met** — including criterion 3
("CI runs the purity workflow on every push once the repo is on GitHub"), proven
by run `29210243700` on `github.com/hymnology/billings`.

## What works today

A consumer running `cargo add hymn-kernel` today gets a compiling, zero-I/O,
zero-dependency crate that exports documentation and nothing else — exactly the
charter's intent (`lib.rs:20-22`). The enforcement machinery is real:

- **Lint gate** — `crates/hymn-kernel/clippy.toml:8-33` bans `Path`/`PathBuf`,
  `fs::File`, `TcpStream`/`TcpListener`, `Command`, `fs::{read,write,…}`,
  `env::{var,vars}`, and `SystemTime::now`. Crate-scoped, so future adapter
  crates lint clean without blanket allows (charter's "one non-obvious choice",
  `EPIC-00:89-97`).
- **Dependency gate** — `deny.toml:11-28` denies `serde_yaml{,_bw}`, `tokio`,
  `async-std`, `reqwest`, `hyper`, `tonic`, `axum`, `rusqlite`, `sqlx`;
  `wildcards = "deny"`. Verified passing.
- **CI gate** — `.github/workflows/kernel-purity.yml` has both a `purity` job
  (build + banned-tree grep) and a `lints` job (clippy + `cargo-deny-action`),
  and both run **green on GitHub** (run `29210243700`, 2026-07-12) — the gate is
  proven, not just present.
- **Feature policy** — `crates/hymn-kernel/Cargo.toml:11` `default = []` with the
  opt-in roadmap documented inline.

## Quality evaluation

**Strengths**

- Purity is **structural, not promised**: the default graph is a single node, so
  there is physically no banned crate to leak. Three independent gates
  (lint/graph/CI) plus a fourth cross-check (the purity script) all agree.
- The scaffold is faithful to its own charter — `lib.rs` ships empty with the
  module map commented per EPIC, matching `EPIC-00:20-22` exactly. No
  aspirational domain code snuck in.
- Gate placement is deliberate and correct: crate-local `clippy.toml`, root
  `deny.toml`, with the rationale written down (`EPIC-00:89-97`) — this will pay
  off the moment `hymn-render`/`hymn-store` (whose job *is* `fs`/`Command`) join.
- The methodology binding is genuine: `docs/ROADMAP.md` and the EPIC series
  encode the kata framing and numbering policy the charter claims.

**Weaknesses**

- **~~Status row overstates skill availability.~~** *(Resolved at `958991c`.)* At
  `2ce215f`, `~/.gitignore_global:76` ignored `.claude/` so the skills — and the
  purity script the charter's `## Reuse` section (`EPIC-00:164-171`) cites — were
  untracked. The user committed `.claude/` ("Added .claude folder"); 16 skill
  files are now tracked and the row (`EPIC-00:37`) is accurate.
- **~~CI row is optimistic.~~** *(Resolved.)* The workflow now runs green on
  GitHub (run `29210243700`); the smoke detector has been tested. The charter's
  Status row and Work Items 1a/1c are updated to cite the run.
- **~~Wrong `repository` URL in `Cargo.toml`.~~** *(Resolved.)* `Cargo.toml:16`
  declared `folkengine/hymn`; corrected to the real origin
  `github.com/hymnology/billings`.
- **Stale filename in comments.** `clippy.toml:29` and
  `.github/workflows/kernel-purity.yml:5` both reference `deny-bans.toml`; the
  actual file is `deny.toml`. Harmless but a reader-confuser.
- **~~Heritage section is a placeholder.~~** *(Resolved.)* Filled from the
  Wayback capture `20040102032257` (+ `s3502c.asp`): index shape, the
  tune/arrangement id scheme, the many-to-many tune listings, and the Beatnik
  `<EMBED>`/GIF/MIDI delivery. The recovery also *sharpened* the argument — the
  music survived only as un-transposable GIFs and un-revoiceable MIDI, so the
  domain was never data. See Context › Heritage detail.
- **No behavioral test yet, by design.** There is nothing to fail the Gold
  Standard against — correct for a charter, but worth stating: the "test" of this
  EPIC is the purity workflow, not domain assertions (`EPIC-00:146-150`).

## Risk register

| Risk | Severity | Note |
|---|---|---|
| ~~Skills untracked (global gitignore)~~ | ~~High~~ → **Resolved** | Fixed at `958991c`; `.claude/skills/**` (incl. the purity script) now tracked and not ignored. |
| ~~CI never actually runs~~ | ~~Medium~~ → **Resolved** | `kernel-purity` green on GitHub (run `29210243700`); regressions now caught on every push. |
| ~~Wrong `repository` URL in `Cargo.toml`~~ | ~~Low~~ → **Resolved** | Corrected to `github.com/hymnology/billings` at `Cargo.toml:14`. |
| `deny-bans.toml` vs `deny.toml` drift | Low | Comment-only; could mislead someone editing the bans. |
| ~~License placeholder (`MIT OR Apache-2.0`) undecided~~ | ~~Low~~ → **Resolved** | Phase 1b done: dual `MIT OR Apache-2.0` files landed (matching pkcore), replacing prior GPL-v3 `LICENSE`. Distinct from corpus provenance (EPIC-07). |
| ~~Corpus provenance unspecified~~ | ~~Medium~~ → **Resolved (policy)** | Policy now stated (`## Corpus provenance policy`): 95-year wall, `source:` blocks, code-license orthogonality. Staged PDFs (1884–1928) are behind the wall. Enforcement still deferred to EPIC-04/07. |

## Recommended next steps

Priority-ordered, cheapest high-value first. *(Phases 0–2 — scaffold, push, CI,
license, heritage, provenance policy — are done.)*

1. **Start EPIC-01** — the gates are green and the domain model is now grounded
   in the recovered site, so the first domain type (Hymn Text) can be driven out
   test-first against a proven kernel boundary. This is the real next move.
2. **Two-character comment fix** — `deny-bans.toml` → `deny.toml` in `clippy.toml`
   and the workflow (and the skill assets, if you want them consistent).
3. **Phase 2c (optional)** — adapt `DOMAIN_KERNEL_CHARTER.md` into a standalone
   positioning doc only if/when Hymn is written up publicly.

## Relationship to EPIC-00 / other work

This report evaluates [EPIC-00](EPIC-00_Domain_Kernel_Charter.md), which **blocks
every downstream EPIC** (`EPIC-00:180`). Its Phase 0 gates are the precondition
for EPIC-01 (Hymn Text) onward: the first domain type added under
`crates/hymn-kernel/src/` will be the first real test of whether these lints and
bans hold under pressure. With the skills committed (`958991c`) and CI proven
green (run `29210243700`), the `domain-kernel` skill — cited as the reusable
enforcement asset for *every* kernel EPIC (`EPIC-00:164-169`) — travels with the
repo and is enforced on every push. **All Phase 0/1 preconditions are cleared;
downstream work (EPIC-01) is unblocked.**
