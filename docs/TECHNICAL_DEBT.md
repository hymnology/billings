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

**Refreshed 2026-12-06** (after `f580890`, the basename fix): still no source
markers. Two of the second review's 11 likely bugs are now fixed; one of those
fixes was partial, so its remainder is logged as a 🤖 follow-up below.

**Refreshed 2026-12-18** (after merging with the local `Pitch::transpose` fix
`f26bf79`): `transpose` is now partly fixed — no overflow panic; the −2..=2
range is still open.

**Refreshed 2026-12-22** (at `ba42a7c`): still no source markers. The 11 open 🤖
debt items were spot-checked against the code and look open. Two tracked items
added. No new deep review was run; the pickup, note-split and line-break code is
newer than the last one.

**Refreshed 2026-12-26** (at `33d0122`, after EPIC-07 closed): still no source
markers. The 11 open 🤖 debt items were checked against the code: all still open,
two of them smaller now (notes below). No new deep review was run.
`crates/hymn-ingest` is newer than the last one, so no deep review covers it.

## Tracked debt
<!-- Human-authored and code-comment-sourced items. -->

- [ ] **EPIC-01 Phase 1c — refrain-metre scanning.** The structural `Refrain`
  type exists on `HymnText`, but `HymnText::scan` never inspects it and
  `MeterSignature.refrain` / "with refrain" parse·display·scan paths are not
  built. Intentional deferral, not a defect.
  (Source: [EPIC-01 Status note](EPIC-01_Hymn_Text_Domain.md); `crates/hymn-kernel/src/text/scan.rs`.)
- [ ] **Test fixtures still hold practice notes** — `Tune::azmon()`,
  `Tune::winchester_old()` and their settings are made-up melodies, while
  `corpus/` now has the real tunes. The golden `.ly` files are built from them,
  so no golden covers a pickup.
  (Source: `CHANGELOG.md` `[Unreleased]`; `crates/hymn-kernel/src/tune/fixtures.rs:8`.)
- [ ] **Stale `seed-booklet.pdf` at the repo root** — committed 2026-11-29
  (`f0aa291`), so it shows the old practice tunes. Rebuild it with
  `render_corpus -- --book`, or stop tracking it.

## 🤖 Automated review findings

### Second deep review — 2026-12-06

Scope: everything except `text/` — `tune/`, `hymn/`, `classify/`, `codec/`,
`engrave/`, `hymnal/`, `common.rs`, and all of `hymn-render` (~8,500 lines).
Two parallel reviewers; the top claims marked ✔ were spot-checked by hand.
LilyPond escaping was checked and is clean (all user text goes through
`Lily::quoted` / `Lily::lyric_syllable`).

**Likely bugs**

- [x] 🤖 ✔ **Strict pairing fails for any text with a refrain** — *Fixed 2026-12-06 (stanza-only): stanzas align to the leading phrases; refrain phrases skipped; refrain lyrics still unaligned.* Original finding — `Meter::fit` accepts stanza+refrain counts as `Exact`, but `Alignment::of` aligns only `text.stanzas`, so e.g. 4 lines vs 6 phrases gives `PhraseCountMismatch` → `UnalignableStanza`. Breaks the "`TextTexture::fits` ⇔ `pair(Strict).is_ok()`" invariant. Suggested: align refrain lines to the trailing phrases (or reject refrain texts explicitly); add a refrain-through-`pair` test. (`crates/hymn-kernel/src/hymn/mod.rs:301`, `crates/hymn-kernel/src/hymn/alignment.rs:136`)
- [x] 🤖 ✔ **Unvalidated `basename` allows path traversal** — *Fixed 2026-12-06: `RenderRequest::check_basename` runs first in `Lilypond::render` and rejects empty, `.`, `..`, `/`, `\` and NUL with `RenderError::InvalidBasename`, before any disk write.* Original finding — `RenderRequest.basename` is joined unchecked into the work dir, `out_dir` and the LilyPond `-o` prefix; `../../x` writes outside. Suggested: reject separators, `..`, NUL, empty → new `RenderError` variant, or a validated newtype. (`crates/hymn-render/src/lib.rs:414`, `:482`, `:539`)
- [x] 🤖 ✔ **Refrain lyrics are never aligned** — *Fixed 2026-12-19: `Alignment.refrain` maps each refrain syllable to the tune's trailing phrases; `Lily::engrave` and `Lily::book` sing the refrain once, after the first selected stanza.* Original finding — follow-up to the refrain-pairing fix above: `Alignment::of` now skips the tune's trailing refrain phrases, so a hymn with a refrain pairs, but the refrain's syllables get no notes and are not engraved under them. Suggested: align `text.refrain` lines to the trailing phrases; add a refrain-through-`Lily::engrave` golden. (`crates/hymn-kernel/src/hymn/alignment.rs`; CHANGELOG `[Unreleased]` → Fixed)
- [x] 🤖 ✔ **`Pitch::transpose` overflows and mis-spells** — *Fixed 2026-12-19: every `transpose` (and `Lily::engrave`) returns `Result<_, TransposeError>`; alteration outside −2..=2 or octave outside `i8` is an error. Overflow panic fixed earlier (`f26bf79`). Follow-up below: the YAML pitch parser still accepts >2 accidentals.* Original finding — `step.index() + by.generic` is unchecked `i8` addition (panics in debug for large `generic`); `i8::try_from(..).unwrap_or(0)` turns an out-of-range alteration into a natural; |alter| > 2 is emitted as `fisisis` (bad LilyPond) and `F###4` (YAML that will not re-parse). Suggested: compute in `i32`, return `Result`, enforce −2..=2. (`crates/hymn-kernel/src/tune/pitch.rs:126`, `:133`; `engrave/pitchname.rs:25`; `codec/tokens.rs:49`)
- [x] 🤖 ✔ **YAML pitch parser accepts more than two accidentals** — *Fixed 2026-12-19: `C###4` was already refused; now the parser also stops at the first mark past `Pitch::MAX_ALTER`, so 128+ marks no longer overflow. Still open: hand-built `Pitch` values (public fields) can carry alter 3.* Original finding — follow-up to the `transpose` fix: `Token::parse_pitch_class` counts any number of `#`/`b`, so `C###4` parses (alter 3), and 128 of them overflow `alter: i8` (panic in debug). Hand-built `Pitch` values (public fields) can also carry alter 3. Suggested: reject more than `Pitch::MAX_ALTER` accidentals in the parser. (`crates/hymn-kernel/src/codec/tokens.rs:59-70`)
- [x] 🤖 ✔ **Score always targets a `soprano` voice** — *Fixed 2026-12-18: lyrics attach to the highest present voice; only staves with a voice are drawn.* Original finding — `\new Voice = "soprano"` and `\lyricsto "soprano"` are emitted even if the arrangement has no soprano → undefined-variable LilyPond error. Suggested: require a melody voice, or pick the lyric target from the first present voice. (`crates/hymn-kernel/src/engrave/score.rs:82-98`, `engrave/book.rs:62`)
- [x] 🤖 ✔ **`verse_name` wraps after 26 stanzas** — *Fixed 2026-12-18: spreadsheet-column names (`verseAA`, …) via a shared `Lily::letters` helper, also used by `entry_suffix`.* Original finding — stanza 27 redefines `verseA`. Suggested: multi-letter names like `entry_suffix`. (`crates/hymn-kernel/src/engrave/lyrics.rs:14`)
- [x] 🤖 ✔ **Render cache never hits when a format is missing; writes are not atomic** — *Fixed 2026-12-19: a missing format is `RenderError::MissingOutput`; out_dir and cache files are placed by temp-file + `rename`.* Original finding — `Artifact::collect` skips unproduced formats, so the entry is "incomplete" forever; `populate_cache` copies in place, so an interrupted run leaves a truncated hit. Suggested: error on missing formats; write to temp + `rename`. (`crates/hymn-render/src/lib.rs:475-507`, `:545`)
- [x] 🤖 ✔ **Stale files reported as fresh; stray PDF on MIDI-only** — *Fixed 2026-12-19: LilyPond writes into the per-call temp dir; only requested files move to out_dir. Unit tests use a stub `lilypond` script (Unix).* Original finding — `collect` checks only `exists()`; a MIDI-only run still writes a PDF into `out_dir`. Suggested: render into a per-call temp dir and move only requested files. (`crates/hymn-render/src/lib.rs:427`, `:536`)
- [x] 🤖 ✔ **`Degree` parse/display overflow** — *Fixed 2026-12-19: the parser uses `checked_add`/`checked_sub` and errors past the `i8` range; `Display` uses `unsigned_abs()`, so `i8::MIN` round-trips. Follow-up below.* Original finding — `octave += 1` on `i8` with >127 `U`/`D` marks; `-self.octave` on `i8::MIN`. Suggested: `checked_add` → `IdentityParseError`; `unsigned_abs()` in `Display`. (`crates/hymn-kernel/src/classify/identity.rs:96`, `:119`)
- [x] 🤖 ✔ **`Degree::between` wraps a huge octave gap** — *Fixed 2026-12-19: the octave saturates at `i8::MIN`/`i8::MAX`.* Original finding — follow-up to the `Degree` fix: `diff.div_euclid(7) as i8` wraps when two notes are more than 127 octaves apart (possible with hand-built `Pitch` values), giving a wrong degree with no error. Suggested: saturate, or make `DegreeIncipit::of` skip such notes. (`crates/hymn-kernel/src/classify/identity.rs:75-83`)
- [x] 🤖 ✔ **`Dur` arithmetic can overflow or silently clamp** — *Fixed 2026-12-19: `impl Add` replaced by `Dur::checked_add` (u128, `None` when the sum does not fit); `Phrase`/`Melody::duration` return `Option<Dur>`; `Arrangement::check` reports `DurationOverflow`.* Original finding — cross-multiplication can exceed `u64`; an oversize reduced result becomes `u32::MAX/1`. Suggested: `u128` intermediates or `checked_add` → `Option`. (`crates/hymn-kernel/src/tune/duration.rs:27`, `:63`)
- [x] 🤖 ✔ **Lyric-line grammar makes empty syllables** — *Fixed 2026-12-19: `parse_line` returns `Result` and refuses empty syllables; `\-` and `\\` escapes; proptest round-trip with `display_line`.* Original finding — `a--b`, leading/trailing `-` give empty syllables; a literal hyphen cannot be written. Suggested: `parse_line` → `Result`, reject empties, add an escape; property round-trip test. (`crates/hymn-kernel/src/codec/tokens.rs:266`)
- [x] 🤖 ✔ **Empty melodies match as `Exact`** — *Fixed 2026-12-19: `Match::rank` returns nothing for an empty candidate, skips empty known incipits, and needs a move for `ContourOnly`.* Original finding — two note-less incipits compare equal, so an empty OMR result "matches". Suggested: guard empty incipits; test each tier. (`crates/hymn-kernel/src/classify/matching.rs:54`)

**Debt**

- [ ] 🤖 **No subprocess timeout** — `cmd.output()` blocks forever if LilyPond hangs; the temp dir leaks. Suggested: spawn with a deadline, `RenderError::Timeout`, drop-guard cleanup. (`crates/hymn-render/src/lib.rs:485`, `:147`) *2026-12-26: `hymn-ingest` calls `pdfinfo` the same way (`crates/hymn-ingest/src/inventory.rs:148`).*
- [ ] 🤖 **`pair` does not check the arrangement against the tune** — no `Arrangement::check`, no soprano-vs-melody check; part views reuse the melody alignment for every voice; `Force` stores an empty alignment silently. (`crates/hymn-kernel/src/hymn/mod.rs:273-331`) *2026-12-26: smaller now — `Hymn::validate` runs `Arrangement::check` (`hymn/validate.rs:67`); `pair` itself still does not.*
- [ ] 🤖 **Alignment overrides are not validated** — counts, note ranges and stanza refs taken verbatim; bad refs skipped silently later. Suggested: validate → `AlignError`. (`crates/hymn-kernel/src/hymn/alignment.rs:179`)
- [ ] 🤖 **Syllable-bearing-note rule implemented three times** — copies disagree at >255 notes and on a leading `Continue`. Suggested: one helper on `Phrase`; property test that all agree. (`tune/melody.rs:98`, `hymn/alignment.rs:99`, `classify/identity.rs:23`)
- [ ] 🤖 **YAML round-trip gaps** — credits regrouped by role (order lost); `PdBasis::Other("dedicated")` re-parses as `Dedicated`; `x-` keys dropped silently. (`codec/form.rs:158`, `codec/tokens.rs:241`, `codec/yaml.rs:39`)
- [ ] 🤖 **Unvalidated `TimeSig` / `YearRange`** — `0/0`, `4/0`, `5/3` reach `\time`; start > end accepted. Suggested: validate in the codec and in constructors. (`codec/tokens.rs:159`, `:208`; `tune/duration.rs:88`; `common.rs:99`)
- [ ] 🤖 **`Hymnal::compose` too lenient** — duplicate plan id reads as `UnknownHymn`; duplicate/unused supplied hymns dropped silently; `starts` length mismatch ignored. Suggested: `DuplicateInPlan`, `UnusedHymn`, `StartsLenMismatch`. (`crates/hymn-kernel/src/hymnal/mod.rs:179`)
- [ ] 🤖 **`Lily::book` ignores per-entry options** — hard-codes `EngraveOptions::default()`; missing syllable refs skipped silently. (`crates/hymn-kernel/src/engrave/book.rs:51`) *2026-12-26: smaller now — paper and staff size come from `BookOptions`; the other options are still the defaults.*
- [ ] 🤖 **`HymnClass` code does not round-trip** — empty capacity displays `"CM ⋈ "` but will not parse; capacity >255 saturates; `"05"` accepted. (`crates/hymn-kernel/src/classify/code.rs:155`)
- [ ] 🤖 **Thin test coverage** — no test for `PairError::RefrainMismatch`, `AlignError::PhraseCountMismatch`, matching tiers `IncipitPrefix`/`ContourOnly`; few `pitch.rs` edge tests; ~~render cache/collect logic untested without LilyPond~~ (stub binary added 2026-12-19); fixed scratch dirs collide in parallel runs; no hostile-string `Lily::book` golden.
- [ ] 🤖 **Dead/stale surface** — `TuneTexture::refrain_capacity` always `None`, `repeat` always `Once`; `lib.rs` still says "Nothing is implemented yet beyond this scaffold". (`classify/texture.rs:54-70`, `lib.rs:17`)

### First deep review — 2026-07-13 (`text/` only)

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
