# EPIC-66 (SIDEQUEST): Kernel error types impl `std::error::Error`

## Context

Surfaced while building EPIC-06's adapter: the kernel's public error enums
derived only `Debug`, so an adapter or example that wanted `?` into
`Box<dyn Error>` had to `.map_err(|e| format!("{e:?}"))` by hand
(`crates/hymn-render/examples/render_corpus.rs`). `CodecError` already had
`Display` + `Error`; the pure-kernel error types did not. This closes that gap.

Pure-kernel-safe: uses `core::error::Error` (as `CodecError` already does), so
the `default = []` graph is untouched and no dependency is added.

---

## Status

| Type | Display | `Error` |
|---|---|---|
| `common::SlugError` | **Done** | **Done** |
| `text::meter::MeterParseError` | **Done** | **Done** |
| `hymn::compat::MeterClash` | **Done** | **Done** |
| `hymn::alignment::AlignError` | **Done** | **Done** |
| `hymn::PairError` | **Done** | **Done** (`source()` → inner `AlignError`) |
| `codec::CodecError` | (already had it, EPIC-04) | (already) |

`ScanViolation` / `ArrangementViolation` / `hymn::validate::Violation` are
**deliberately excluded** — they are audit *values* collected into a `Vec`, not
`Err` payloads used with `?`.

---

## Work

- Each type gains a hand-written `impl core::fmt::Display` rendering every
  variant as a human message (not the `Debug` derive).
- Each gains `impl core::error::Error {}`; `PairError::UnalignableStanza` also
  overrides `source()` to chain to its inner `AlignError`.
- `render_corpus.rs` simplified to plain `?` (was `.map_err(format!)`).
- Tests: `common::slug_error_displays_and_is_std_error`,
  `hymn::pair_error_displays_and_chains_to_align_error`.

## Verification

```bash
cargo test                                            # +2 tests, all green
cargo check -p hymn-kernel --no-default-features --lib # core::error::Error is no-std-safe
cargo clippy --all-targets --all-features -- -D warnings
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria: every kernel `Err` payload prints a human message and composes as
a `std::error::Error`; default graph unchanged; adapters drop their by-hand
error mapping.
