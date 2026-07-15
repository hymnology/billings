# Demo: Hymn — a pure domain kernel that prints real hymnals

> A hymn's *words*, *music*, and *pairing* live in a dependency-free Rust kernel; a thin adapter turns any of it into real PDF/SVG/MIDI — and a plugin-free booklet with a metrical index falls out the end.

## Audience & framing

Engineering-leaning, but the payoff is visual so it also lands with product/curious folk. The angle: **the domain kernel pattern** — business logic isolated as pure functions, delivery (files, LilyPond, PDFs) pushed to replaceable adapters — shown paying off end to end. Ten EPICs of this session: 00–06, 09, 12, sidequest 66.

## Prerequisites

- Repo checked out at `/Users/gaoler/src/github.com/hymnology/billings`, on branch **`EPIC-04`** (it contains EPICs 03–09; `git branch --show-current` should print `EPIC-04`).
- Rust toolchain (stable, edition 2024) — `cargo --version`.
- **LilyPond 2.26** on PATH — `lilypond --version`. (The whole music-rendering half is dead without it.)
- A PDF viewer that refreshes on file change (macOS Preview is fine; `open` is used below).
- Terminal: one pane is enough. Optionally a second pane/Finder window to show the generated PDFs.
- Network only needed for a cold `cargo build` (to fetch serde for the codec feature). Do the warm-up in Setup so the demo has no download pause.

## Setup (~3 minutes)

1. **Land in the repo on the right branch**
   ```bash
   cd /Users/gaoler/src/github.com/hymnology/billings && git branch --show-current
   ```
   _Expected:_ `EPIC-04`.
   _Talking point:_ everything shown is on this one branch.

2. **Confirm LilyPond is present** (the adapter shells out to it)
   ```bash
   lilypond --version | head -1
   ```
   _Expected:_ `GNU LilyPond 2.26.0 (running Guile 3.0)`.
   _Talking point:_ the kernel pins `\version "2.24"`; 2.26 renders it fine (forward-compatible).

3. **Warm the build so the demo has no compile pause**
   ```bash
   cargo build -q -p hymn-render --example render_corpus
   ```
   _Expected:_ returns to prompt, no output (already compiled).
   _Talking point:_ first build fetches serde for the codec; after that it's instant.

4. **Pick a scratch output dir**
   ```bash
   export OUT=/tmp/hymn-demo && rm -rf "$OUT" && mkdir -p "$OUT"
   ```
   _Expected:_ no output.
   _Talking point:_ nothing is written inside the repo — the kernel never touches the filesystem.

## The demo (~9 minutes)

### 1. The thesis: the kernel is provably pure (~2 min)

1. **Run the purity gate**
   ```bash
   python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
   ```
   _Expected:_ `No purity violations detected.`
   _Talking point:_ no `std::fs`, no `std::net`, no clock, no randomness anywhere in the kernel.

2. **Show the pure dependency tree — it's a single node**
   ```bash
   cargo tree -p hymn-kernel --no-default-features --edges normal
   ```
   _Expected:_ one line — `hymn-kernel v0.0.1 (...)` and nothing else.
   _Talking point:_ a bare kernel has **zero dependencies**; purity is structural, not a promise.

3. **Show that serialization is opt-in, not baked in**
   ```bash
   cargo tree -p hymn-kernel --features codec-yaml --edges normal | grep -E "serde|yaml" | head
   ```
   _Expected:_ `serde`, `serde_yaml_ng` appear — but only under the feature.
   _Talking point:_ the YAML format crate is banned from the default graph; it enters only when you ask for the codec.

### 2. The pure domain, in words (~1.5 min)

1. **Run the text-domain tour**
   ```bash
   cargo run -q -p hymn-kernel --example hymn_text_tour
   ```
   _Expected:_ four sections printing meter aliases, syllable structure, and scan results.
   _Talking point:_ `"CM"` and `"8.6.8.6"` parse to the *same* value — aliases are sugar over one canonical signature.
   _Point at:_ section 3 — `scan()` *reports* violations (`Syllables { expected: 8, found: 7 }`), never panics, never "fixes".

### 3. It's a real test suite, both worlds (~1 min)

1. **Run everything**
   ```bash
   cargo test -q 2>&1 | grep "test result"
   ```
   _Expected:_ a `173 passed; 0 failed; 1 ignored` line (plus the render + integration suites).
   _Talking point:_ 173 kernel tests; the one ignored test documents a known v2 gap (metrical stress) on purpose.

### 4. Files first: the corpus is human-authored YAML (~1 min)

1. **Show a hymn text as a corpus file**
   ```bash
   cat corpus/texts/amazing-grace.yaml
   ```
   _Expected:_ readable YAML — `meter: CM`, stanzas as `A-maz-ing grace ...` (hyphens mark syllable breaks).
   _Talking point:_ the corpus is an authoring format a human types, not a serialization dump — and it round-trips to the kernel value exactly.

### 5. Render one hymn to PDF + SVG + MIDI (~1.5 min)

1. **Engrave and render every seed hymn**
   ```bash
   cargo run -q -p hymn-render --example render_corpus -- "$OUT"
   ```
   _Expected:_ `Using lilypond (2.26.0)` then `Pdf/Svg/Midi` lines for two hymns; `Rendered 2 hymn(s)`.
   _Talking point:_ pure kernel emits LilyPond *source text*; the adapter writes it to a temp dir and runs the binary.

2. **Open the engraved hymn**
   ```bash
   open "$OUT/amazing-grace-azmon.pdf"
   ```
   _Expected:_ a two-staff SATB hymn plate — melody + harmony, lyrics under the notes, "AZMON  CM" caption.
   _Point at:_ the PDF window — real engraving from a YAML file and a Rust value.

### 6. Compose a whole booklet → one PDF with a metrical index (~2 min)

1. **Compose the seed booklet and render the `\book`**
   ```bash
   cargo run -q -p hymn-render --example render_corpus -- --book "$OUT"
   ```
   _Expected:_ `Composed "Seed Booklet": 2 entr(ies), 1 metrical group(s)` then one `Pdf` line.
   _Talking point:_ `compose()` numbers the entries and builds all six indices as pure functions of the book value.

2. **Open the booklet**
   ```bash
   open "$OUT/seed-booklet.pdf"
   ```
   _Expected:_ a title page ("Seed Booklet"), two numbered hymns, and a **Metrical Index** page listing AZMON and WINCHESTER OLD under **CM**.
   _Point at:_ the index page — both tunes collapse under one CM heading because meter equality is a kernel primitive (aliases collide for free).

## What to highlight verbally

- **The purity line is the product.** The same logic backs a CLI, a database, and a web hymnal unchanged — because it does no I/O. The `cargo tree` single-node output *is* the guarantee.
- **The domain's real shape is many-to-many.** One text sings to many tunes; one tune carries many texts. `pair()` is a smart constructor — an incompatible hymn is literally unrepresentable.
- **Identity survives renaming and rekeying.** EPIC-12 derives an HTI-style incipit that's transposition-invariant: the same melody in two keys under two names dedups to one tune.
- **Beatnik died; this won't.** The founding inspiration (christmassongbook.net) lost its music when a browser plugin died. Here the music is a pure value and every renderer — LilyPond, PDF, MIDI, the web — is a replaceable adapter.
- **It genuinely prints.** Not a mockup: `render_corpus --book` produces a 49 KB PDF a choir could open.

## Likely questions & answers

- **Q: Why not just use `\transpose` in LilyPond?**
  A: The kernel already transposes by *spelled interval* (G♯≠A♭), correctly and tested; it emits pre-transposed notes so the source is WYSIWYG and the goldens are diffable. LilyPond stays a renderer, not a second music engine.

- **Q: Are those PDFs byte-reproducible?**
  A: The engraved *source* is deterministic (tested). LilyPond's PDF embeds a random ID, so identical bytes come from the content-hash cache, not a re-run — that's what the cache is for.

- **Q: How is the kernel kept pure — just discipline?**
  A: Three gates: a purity lint script, a `cargo-deny` ban list on format/IO crates, and a CI job asserting the `cargo tree` has no banned crate. Purity fails the build, not code review.

- **Q: What stops the tune index from being a mess of duplicate names?**
  A: Classification (EPIC-12): a content-derived degree incipit and Parsons contour recognize a tune regardless of its printed name, and `match_tune` ranks dedup candidates for ingestion.

- **Q: What's next / not done?**
  A: The WASM/WIT boundary (EPIC-10) and the web hymnal (EPIC-11), plus the scan/OMR ingestion and SQLite persistence adapters (07/08). The kernel is complete enough to feed all of them.

## Cleanup

```bash
rm -rf /tmp/hymn-demo
unset OUT
```
No repo state changes; the branch and working tree are untouched (renders went to `/tmp`).

## Troubleshooting

- **`lilypond: command not found`** — the render steps fail with a `DiscoverError`. Install LilyPond ≥ 2.24 (`brew install lilypond`); the kernel steps (1–4) still work without it.
- **First `cargo run` pauses ~30–60 s** — it's compiling serde for the codec feature. Run the Setup warm-up build first; don't do it live.
- **`open` opens the wrong app / nothing** — pass a viewer explicitly, e.g. `open -a Preview "$OUT/seed-booklet.pdf"`.
- **`git branch --show-current` isn't `EPIC-04`** — the work lives there this session; `git checkout EPIC-04` (or whatever branch you renamed it to) before demoing.
