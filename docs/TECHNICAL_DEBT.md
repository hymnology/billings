# Technical Debt

> Maintained by the `/backlog` skill. Items tagged 🤖 were proposed by automated
> review — review and edit them; they are suggestions, not facts.

## Status

First deep review ran **2026-07-13**, seeded from EPIC-01 (Hymn Text), which
landed ~1,200 lines of domain code across `crates/hymn-kernel/src/text/`. The
kernel is clean on the load-bearing dimensions: strictly **pure** (no I/O,
clock, or randomness), **no `unsafe`**, **no panics in library code**
(`unwrap`/`expect` appear only in `#[cfg(test)]`/`fixtures.rs`), and
**alias-blind meter equality** holds under test. Findings below are small and
mechanical.

There are no `TODO`/`FIXME`/`HACK`/`XXX` markers in source.

**Refreshed 2026-11-29** (after PR #2): still no source markers and no new
code-comment debt to seed. Note the review above predates EPIC-02–06, 09 and 12
— it covers only `text/`, roughly a tenth of today's kernel plus `hymn-render`.
The `CLAUDE.md` no-free-functions rule is tracked as its own refactor EPIC
([EPIC-13](EPIC-13_Associated_Function_Convention.md)), not duplicated here.

**2026-11-30:** EPIC-13 is **done** — 142 module-level functions (plus 32
test helpers) now hang off types, and `make no-free-fns` (guard tests +
`check_no_free_fns.py --strict`) enforces the rule in `make purity`,
`make ayce`, and the CI `conventions` job. Closed; nothing to track here.
The same pass also fixed 8 pre-existing `cargo doc -D warnings` link errors.

**Refreshed 2026-12-05** (after PR #3): still no source markers; nothing new to
seed. The 2026-07-13 deep review still covers only `text/`.

## Tracked debt
<!-- Human-authored and code-comment-sourced items. -->

- [ ] **EPIC-01 Phase 1c — refrain-metre scanning.** The structural `Refrain`
  type exists on `HymnText`, but `HymnText::scan` never inspects it and
  `MeterSignature.refrain` / "with refrain" parse·display·scan paths are not
  built. Intentional deferral, not a defect.
  (Source: [EPIC-01 Status note](EPIC-01_Hymn_Text_Domain.md); `crates/hymn-kernel/src/text/scan.rs`.)

## 🤖 Automated review findings

_All four first-review findings were resolved on 2026-07-13 (TDD; full suite
40 passing, `clippy -D warnings` clean, purity gate clean). Kept here as a
record; delete once committed._

- [x] 🤖 **Lossy `usize → u8` cast in scan diagnostics** — retyped
  `ScanViolation::Syllables::{expected, found}` to `usize` and dropped the
  `u8::try_from(...).unwrap_or(u8::MAX)` clamp; a >255-syllable line now reports
  its true count. Pinned by `syllable_count_above_255_reported_exactly`.
  (`crates/hymn-kernel/src/text/scan.rs`)
- [x] 🤖 **Missing doc on `Topic` tuple field** — added `/// The tag text.` on the
  `pub String` field; `clippy -D warnings` now clean under `#![warn(missing_docs)]`.
  (`crates/hymn-kernel/src/text/mod.rs`)
- [x] 🤖 **No positive boundary test for meter syllable limits** — added
  `accepts_min_and_max_line_counts` (`"1.1.1.1"`, `"20.20.20.20"`).
  (`crates/hymn-kernel/src/text/meter.rs`)
- [x] 🤖 **No `TextId` length/unicode edge tests** — added `accepts_very_long_slug`,
  `rejects_multibyte_leading_char` (`LeadingChar('é')`), and
  `rejects_multibyte_interior_char` (`InvalidChar('é')`).
  (`crates/hymn-kernel/src/text/mod.rs`)
