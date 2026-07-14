# Demo: EPIC-01 — Hymn Text Domain

> A pure Rust kernel that models hymn *words* — meters, syllable-based text, and
> metrical scanning — with zero I/O, proven by a single-node dependency tree.

## Audience & framing

Engineering / technically-curious. This is a **library**, not an app: there is
no UI and no server. The "demo" is a runnable example plus the test suite and
the purity proof. Angle: *how a domain kernel earns trust* — total functions,
alias-blind equality, validation that reports instead of throwing, and purity
that is structural rather than promised. Adjust down to "product" framing by
skipping section 4 (purity) and leaning on the Amazing Grace output.

## Prerequisites

- Repo checked out at `hymnology/billings`, branch `main` (or the EPIC-01 branch).
- A recent stable Rust toolchain (`rustc --version`; edition 2024 needs ≥ 1.85).
- Optional, for the purity act: `cargo install cargo-deny` (only for step 4.2).
- One terminal, run from the repo root. No env vars, no services, no network.
- Nothing is hidden from the audience — every command's output is the show.

## Setup (~1 minute)

1. **Confirm you're at the repo root**
   ```bash
   cd /Users/christoph/src/github.com/hymnology/billings
   ```
   _Expected:_ prompt in the repo; `ls crates/hymn-kernel/src/text` lists `mod.rs meter.rs scan.rs scan/… fixtures.rs`.
   _Talking point:_ "One crate, one module — the whole words-domain lives here."

2. **Warm the build so the demo doesn't compile live**
   ```bash
   cargo build --example hymn_text_tour
   ```
   _Expected:_ `Finished` in a couple of seconds, no warnings.
   _Talking point:_ "Compiles clean; the example only touches the public API."

## The demo (~6 minutes)

### 1. The guided tour (the main act)

1. **Run the domain tour**
   ```bash
   cargo run --example hymn_text_tour
   ```
   _Expected:_ three titled sections print — Meter, Text structure, Scanning.
   _Talking point:_ "Everything you'll see is a total function from values to values."

   Walk the output top to bottom:

   - **Meter** —
     ```
     "CM".parse() == "8.6.8.6".parse()  ->  true
     "8.6.8.6" displays as              ->  CM
     "CMD".parse() == "DCM".parse()     ->  true
     "CMD" expands to stanza counts     ->  [8, 6, 8, 6, 8, 6, 8, 6]
     ```
     _Talking point:_ "`CM` isn't a different value from `8.6.8.6` — it's the same signature, printed prettier. That equality is what lets a text tagged CM find a tune tagged 8.6.8.6."

   - **Text structure** — four lines of Amazing Grace, each showing syllable
     count then reconstructed display text.
     _Talking point:_ "A line is stored as *syllables*, not a string — the syllable is what tune-alignment and LilyPond need. The printed text is a pure fold; going the other way would be dictionary guesswork, so we don't."

   - **Scanning** —
     ```
     scan(clean Amazing Grace)       ->  []
     scan(line 0 with 7 syllables)   ->  [Syllables { stanza: 0, line: 0, expected: 8, found: 7 }]
     scan(a 5th line in a 4-line CM) ->  [LineCount { stanza: 0, expected: 4, found: 5 }]
     scan(declared Irregular)        ->  [IrregularUnchecked]
     ```
     _Talking point:_ "Validation *reports* — it returns a list of problems, empty means clean. It never panics and never silently 'fixes' the text."

### 2. Prove it's tested, not hand-waved

1. **Run the suite**
   ```bash
   cargo test
   ```
   _Expected:_ `test result: ok. 35 passed; 0 failed`.
   _Talking point:_ "Every behavior you just saw is pinned by a test."

2. **Show the Gold-Standard scans by name**
   ```bash
   cargo test scan:: -- --exact --list
   ```
   _Expected:_ lists `amazing_grace_scans_clean`, `seven_syllable_line_in_cm_reported`, `stanza_line_count_mismatch_reported`, `empty_stanza_reported`, `irregular_reports_unchecked`, `while_shepherds_watched_scans_clean`.
   _Talking point:_ "Each violation variant is reachable by mutating a clean fixture until it fails — that's the EPIC's Gold Standard."

3. **Show the parse∘display property test**
   ```bash
   cargo test parse_display_roundtrip -- --exact
   ```
   _Expected:_ 1 passed. _Talking point:_ "`proptest` throws hundreds of random meters at parse-then-display and demands identity."

### 3. Show the domain reused, not re-entered

1. **Second text, same meter**
   ```bash
   cargo test while_shepherds_watched_scans_clean -- --exact
   ```
   _Expected:_ 1 passed.
   _Talking point:_ "While Shepherds Watched is also Common Metre — same signature as Amazing Grace. That shared meter is exactly the hook EPIC-03 uses to pair one text against many tunes."

### 4. The kernel is *pure* — structurally (~1.5 min)

1. **The default dependency graph is a single node**
   ```bash
   cargo tree --no-default-features --edges normal --prefix none | sort -u
   ```
   _Expected:_ one line — `hymn-kernel v0.0.1 (…)` — and nothing else.
   _Talking point:_ "There is physically no I/O, format, or runtime crate to leak. `proptest` is dev-only, so it's not even here."

2. **Banned crates can't sneak in**
   ```bash
   cargo deny check bans
   ```
   _Expected:_ `bans ok`.
   _Talking point:_ "tokio, reqwest, serde_yaml, sqlx — all denied at the graph level, not by convention."

## What to highlight verbally

- **Alias-blind equality is a design keystone, not a nicety.** If `CM` and
  `8.6.8.6` were different values, the whole text↔tune index in EPIC-09 fractures.
- **Syllables are data the corpus authors, never computed.** Hyphenation is a
  locale/dictionary concern — an adapter's job. The kernel trusts the break.
- **Validation returns data, not exceptions.** `scan()` hands back a `Vec` of
  violations; what to *do* about them belongs to a caller, not the kernel.
- **Purity is enforced three ways** — clippy lints, a `cargo-deny` ban list, and
  a CI tree assertion — so it holds under pressure, not just today.
- **This unlocks EPIC-02 (tunes) and EPIC-03 (pairing).** The words side is done;
  the metrical signature is the join key the next EPICs build on.

## Likely questions & answers

- **"Where's the UI / how do I see a hymn rendered?"** — Not this EPIC. Rendering
  (LilyPond → PDF/SVG/MIDI) is EPIC-05/06; this is the pure model those adapters
  consume. Today the visible surface is the example and the tests.
- **"Why store syllables instead of just the line text?"** — Because tune
  alignment and LilyPond lyric mode both consume syllables; reconstructing text
  from syllables is a clean fold, but recovering syllables from text is guesswork.
- **"Does it handle refrains?"** — The structural `Refrain` type exists, but
  refrain *metre* (scanning a refrain against a signature) is deferred to
  Phase 1c. A refrain's lines are modeled; they just aren't metrically scanned yet.
- **"What happens on a malformed meter like `8.0.8`?"** — `parse()` returns a
  typed error (`BadCount`), never a panic. Try it in the example if asked.
- **"Is `proptest` in my binary if I depend on this?"** — No. It's a
  `[dev-dependencies]` entry, excluded from the normal graph — that's what the
  single-node `cargo tree` proves.

## Cleanup

Nothing stateful was started — no containers, no servers, no files outside the
repo. Optional:

```bash
cargo clean -p hymn-kernel   # drop build artifacts if you want a cold slate
```

Leave the working tree as-is; the example is a committed artifact
(`crates/hymn-kernel/examples/hymn_text_tour.rs`), not scratch.

## Troubleshooting

- **`cargo deny` not found (step 4.2).** Install with `cargo install cargo-deny`,
  or skip that step — step 4.1 (`cargo tree`) already shows the pure graph.
- **`edition2024` / toolchain error.** The workspace is edition 2024; update with
  `rustup update stable` (needs rustc ≥ 1.85).
