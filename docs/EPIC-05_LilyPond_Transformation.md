# EPIC-05: LilyPond Transformation (LILY)

## Context

With EPIC-03 the kernel can build a valid `Hymn`; this kata teaches it to
**engrave** one — as LilyPond *source text*, the project's chosen route to
PDF, SVG, MIDI, and every other graphical representation.

The purity line is drawn exactly here and it is the most instructive cut in
the repo: `engrave(&Hymn, &EngraveOptions) -> LilySource` is a **pure
function to a String**. It writes no file, spawns no `lilypond`, knows no
paths. Compiling that source into artifacts is EPIC-06's adapter. (Beatnik
died; `lilypond`-the-binary will someday too; this function survives both.)

Not in scope: invoking LilyPond (EPIC-06), book-level assembly of whole
hymnals (EPIC-09 composes, then extends these options), MusicXML in either
direction (EPIC-07 imports).

---

## Status

| Component | Status |
|---|---|
| `LilySource` newtype + escaping | Planned |
| `EngraveOptions` | Planned |
| Header/attribution emission | Planned |
| SATB two-staff score emission | Planned |
| Lyric emission from Alignment | Planned |
| MIDI block emission | Planned |
| Golden-file tests | Planned |

---

## Goals

- **`engrave`**: any valid `Hymn` → complete, compilable `.ly` source in
  traditional hymn layout (two staves, S+A upper, T+B lower, stems split).
- **Alignment-faithful lyrics**: EPIC-03's `Alignment` drives `\lyricmode`
  exactly — syllable breaks become `--`, melismata become slurs with
  suppressed lyric advance, stanza ordering and refrain placement correct.
- **Attribution honored**: hymnals credit authors, translators, composers,
  arrangers, sources; the emitted header block carries all of it (the
  domain's metadata system, visible on every page).
- **Deterministic output**: same inputs → byte-identical source; goldens are
  meaningful.

## Scope

- Target a pinned `\version "2.24.x"` (work item 0a pins exactly; EPIC-06
  verifies against the real binary).
- Options v1: paper size, transposition (an EPIC-02 `Interval`), stanza
  selection & placement (interlinear vs. block-below), midi on/off, tune
  name + meter caption (the hymnal-corner conventions).
- Layout v1 is the classic hymn plate. Choir-octavo layout (four staves) is
  deferred — noted for a future EPIC, not smuggled into options.
- Escaping: all corpus-sourced strings pass through a LilyPond-escaping
  layer; goldens include a hostile-characters fixture.

---

## Design

### `engrave` surface

`crates/hymn-kernel/src/engrave/mod.rs` (new, no feature gate — pure text
generation needs no dependency):

```rust
pub struct LilySource(String);      // newtype; Display; into_string()

pub struct EngraveOptions {
    pub version: LilyVersion,        // pinned default
    pub paper: Paper,                // A4 / Letter / custom mm
    pub transpose: Option<Interval>, // applied via kernel transposition,
                                     // NOT \transpose — see rationale
    pub stanzas: StanzaSelection,
    pub lyrics: LyricPlacement,      // Interlinear | BlockBelow(n)
    pub midi: bool,
    pub caption: CaptionStyle,       // tune name / meter / none
}

pub fn engrave(hymn: &Hymn, opts: &EngraveOptions) -> LilySource;
```

Rationale for transposing in the kernel rather than emitting `\transpose`:
the kernel's spelled transposition (EPIC-02) is already correct and tested;
emitting pre-transposed notes keeps the source WYSIWYG and the goldens
diffable in the target key. LilyPond stays a *renderer*, not a second
music-logic engine.

### Emission structure (internal modules)

```rust
mod escape;   // one chokepoint for string escaping
mod pitchname;// Pitch -> "fis'" etc.; Dur -> "4."; the token layer
mod header;   // attribution/meter/tune-name -> \header { }
mod score;    // Voicing -> \new ChoirStaff << staves, voices >>
mod lyrics;   // Alignment -> \lyricmode per stanza, refrain handling
```

Emission is string-building over the domain types — no template engine, no
dependency. Each module is a pure function to `String` with unit tests at
its own level; `engrave` concatenates.

### Golden tests

`crates/hymn-kernel/tests/engrave_golden.rs`: fixtures (and, once EPIC-04
lands, seed-corpus hymns via `include_str!`) engraved and compared to
checked-in `.ly` goldens under `tests/golden/*.ly`. Golden churn is reviewed
diff-by-diff like any code change — the Gold Standard applied to engraving:
an intentional layout change must break a golden.

---

## Work Items

### Phase 0 — Foundations

- [ ] **0a.** Pin `\version`; `LilySource`, `escape` (tests: quotes,
      backslashes, `#`, non-ASCII), `pitchname` tokens (tests: `fis'`,
      `bes,`, `4.`, tie/slur syntax).

### Phase 1 — Header & single line

- [ ] **1a.** `header` from `Hymn` attribution (author, translator, composer,
      arranger, source, tune name, meter caption). Golden:
      header-only fixture.
- [ ] **1b.** Single-melody emission (soprano only) with stanza-1 lyrics.
      Golden: `amazing_grace_melody.ly`.

### Phase 2 — The hymn plate

- [ ] **2a.** `score`: SATB → two staves, `\voiceOne`/`\voiceTwo` stems.
      Golden: `azmon_satb.ly`.
- [ ] **2b.** `lyrics`: full Alignment consumption — multi-stanza
      interlinear, melisma `__`, syllable `--`, refrain after stanzas.
      Goldens: melisma fixture; refrain fixture (gated on a refrain tune
      fixture landing — add one to EPIC-02's set if absent by then).
- [ ] **2c.** Options: transposition (golden in E♭), BlockBelow lyrics,
      paper. Property test: engrave is deterministic (two calls, one output).

### Phase 3 — MIDI & polish

- [ ] **3a.** `\midi` block emission behind `opts.midi` (tempo from an
      option, articulation defaults documented). Golden: midi-on variant.
- [ ] **3b.** Hostile-characters golden (escaping end-to-end); doc-comments
      with a rendered example reference. Green-check: full suite +
      clippy wall.

---

## Test Plan

- Token-layer unit tests — pin the pitch/duration grammar independent of
  layout churn.
- Goldens per phase as listed — pin the emitted plate; every intentional
  change flips a golden (Gold Standard).
- Determinism property test — pins reproducibility that EPIC-06's caching
  will rely on.
- Purity: no new dependencies at all for this module; gates green.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/engrave/*` | the emission modules above |
| `crates/hymn-kernel/tests/engrave_golden.rs` | golden harness |
| `crates/hymn-kernel/tests/golden/*.ly` | checked-in expected sources |

## Reuse (do NOT recreate)

- `Hymn::part`/`Alignment` (EPIC-03) — lyrics emission consumes the existing
  alignment; it must not re-align.
- `Arrangement::transpose` (EPIC-02) — the `transpose` option delegates.

## Compatibility

- **Preserves** all prior public APIs and the empty default graph (this
  module adds zero dependencies). **Adds** `engrave`. **Breaks** nothing.

## Dependencies

- **Blocks:** EPIC-06 (compiles this output), EPIC-09 (book assembly extends
  these options), EPIC-11.
- **Built on:** EPIC-02, EPIC-03; EPIC-04's seed corpus enriches the goldens.
- **Related:** the LilyPond project's own stability policy (version pin).

## Verification

```bash
cargo test                                  # goldens included
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --lib
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
# The emitted source actually compiling is EPIC-06's integration suite;
# until then, goldens are reviewed against a locally-run lilypond by hand.
```

Exit criteria:

1. Every golden compiles under the pinned LilyPond version (verified
   manually now, by EPIC-06 CI later — stated honestly in the Status table
   until then).
2. Engraving is deterministic and dependency-free.
3. A stanza's syllables appear under exactly the notes EPIC-03 aligned them
   to, melismata included.
