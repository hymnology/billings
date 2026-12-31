# EPIC-14: Corpus Files — PDF, SVG, PNG and MIDI for every hymn (FILES)

## Summary

- **Builds:** one command that makes a PDF, an SVG, a small PNG and a MIDI file
  for each hymn in `corpus/`.
- **Why:** today a person renders one hymn at a time, as PDF and MIDI only, and a
  hymn of two pages loses its second page as SVG and fails as PNG.
- **Shape:** `CorpusFolder` reads the hymns, `Lilypond::render` returns every
  page, `SmallPng` crops a page picture and cuts it to four grays, and a
  `hymn-render` program runs them for all hymns.
- **Proves it:** `make corpus-files` on the 18 hymns, and a test that counts the
  pages of *The First Nowell* in each format.
- **Status:** Planned (30 December 2026).

---

## Context

As of `348d191` (30 December 2026) the parts are there, but nothing joins them:

- `Lilypond::render` (`crates/hymn-render/src/lib.rs:392`) makes PDF, SVG, PNG and
  MIDI (`:197-203`). Its PNG is the whole page with wide white margins, in 256
  grays.
- `examples/render_pairing.rs` renders **one** hymn from `corpus/`, as PDF and
  MIDI.
- `examples/render_corpus.rs`, behind `make render-corpus` (`Makefile:158`), has
  its hymns compiled in: two of the 18 (`examples/render_corpus.rs:44`). A new
  file in `corpus/` does not get in.
- EPIC-06 left the loop over the corpus to its callers on purpose. This EPIC is
  that caller.

**Two of the 18 hymns take two pages** (*The First Nowell*, *A Virgin unspotted*),
and the renderer cannot handle them. Tried with LilyPond 2.26.0:

| Asked for | LilyPond writes | `render` gives |
|---|---|---|
| PDF | one file with both pages | right |
| SVG | `…-1.svg` and `…-2.svg` | **page 1 only, with no error** |
| PNG | `…-page1.png` and `…-page2.png` | **`MissingOutput(Png)`** |

The cause is `Artifact::collect` (`crates/hymn-render/src/lib.rs:620`): it looks
for `<name>.<ext>`, then for `<name>-1.<ext>`, and takes one file. The cache has
the same limit: `try_cache_hit` and `populate_cache` (`:513`, `:544`) keep one
file for each format, always under the name `output.<ext>`.

**This EPIC does not** build web pages, an index or a player (EPIC-11), sound
files such as MP3, files for a whole book (`Lily::book`), or files for the drafts
in `corpus-incoming/`. It does not change how a hymn looks.

---

## Status

| Component | Status |
|---|---|
| Every page from `render`, also from the cache | Planned |
| `CorpusFolder`: read all hymns of a folder | Planned |
| `SmallPng`: crop, four grays, write | Planned (decided: PNG, not GIF) |
| SVG that looks the same on every computer | Planned (decided: letters as shapes) |
| `hymn-render` program and `make corpus-files` | Planned |
| CI runs it on the whole corpus | Planned |

---

## Goals

- **Every hymn, every format.** Add a pairing file to `corpus/`, run one command,
  and its four kinds of file are there. No list to keep.
- **Every page.** No format may drop a page, and none may do so in silence.
- **A small PNG** that is sharp enough to read and light enough for a web page.
- **One bad hymn stops nothing.** The others are still made; the bad one is named
  and the command fails at the end.
- **A second run is quick.** Only a hymn that changed is drawn again.

## Scope

1. "Each hymn" is each file in `corpus/pairings/`: a pairing joins a text, a tune
   and an arrangement. All 18 texts have one today.
2. Files go to `corpus-render/<slug>/`, which git already ignores:

   ```
   corpus-render/auld-lang-syne/
     auld-lang-syne.pdf  .svg  .png  .midi
   corpus-render/the-first-nowell-stainer/
     the-first-nowell-stainer.pdf  .midi
     the-first-nowell-stainer-1.svg  -2.svg
     the-first-nowell-stainer-1.png  -2.png
   ```

3. A PDF holds all pages in one file. SVG and PNG have one file for each page; a
   hymn of one page has no number in the name.
4. The PNG has the page without its white margins, about 1200 dots wide.
5. A hymn that goes from two pages to one leaves no old page 2 behind.
6. The MIDI file is LilyPond's own: once through the music, at the default 90
   quarter notes a minute (`crates/hymn-kernel/src/engrave/mod.rs:169`).

---

## Domain map

| Domain concept | Code construct | Status |
|---|---|---|
| A hymn as sung | `Hymn::pair_with_splits` | ✅ done |
| The hymns of a corpus | `CorpusFolder` | ❌ absent |
| A printed page | `Artifact` with a page number | 🟡 page 1 only |
| A page for the web | `SmallPng` | ❌ absent |

---

## Design

### Every page: `Artifact::page`

`crates/hymn-render/src/lib.rs`:

```rust
pub struct Artifact {
    pub path: PathBuf,
    pub format: Format,
    /// Which page this file shows, from 1. `None` when it holds the whole hymn
    /// (PDF, MIDI, or a hymn of one page).
    pub page: Option<u32>,
    pub hash: String,
}
```

`collect` takes `<name>.<ext>`, or else every numbered page in order, and accepts
both of LilyPond's spellings (`-1.svg`, `-page1.png`). Files are placed as
`<name>-1.<ext>` for all formats, so callers see one rule. A gap in the numbers is
`MissingOutput`. The cache stores the page number in the file name.

Why a field and not a list of paths in each artifact: one artifact stays one file
with one hash, as today. The new field is a **breaking** change for code that
builds an `Artifact` by hand.

### Read the corpus: `CorpusFolder`

`crates/hymn-render/src/corpus.rs` (new):

```rust
pub struct CorpusFolder { /* root */ }

impl CorpusFolder {
    pub fn new(root: impl Into<PathBuf>) -> CorpusFolder;
    /// The pairing slugs, sorted.
    pub fn slugs(&self) -> Result<Vec<String>, CorpusError>;
    pub fn hymn(&self, slug: &str) -> Result<Hymn, CorpusError>;
}
```

The same steps (read four files, then pair) are written out in
`examples/render_pairing.rs:191`, `tests/one_page.rs:33` and
`crates/hymn-ingest/src/score.rs:74`. The first two move to `CorpusFolder`. The
third also needs hymn numbers, so it moves only if it gets shorter.

It lives in `hymn-render`, not in the kernel: the kernel may not read files.
`codec-yaml` becomes a normal dependency feature of `hymn-render` instead of a
test-only one. `deny.toml` allows this, because `hymn-kernel` still owns the YAML
crate.

### The small PNG: `SmallPng`

> **Decision (Christoph, 2026-12-30): PNG, not GIF.** It is also the smaller file:
> all 20 pages of the 18 hymns came out smaller as PNG than as GIF.

`crates/hymn-render/src/small_png.rs` (new):

```rust
pub struct SmallPng;

impl SmallPng {
    pub const DPI: u16 = 160;
    /// Crop the white margins of a PNG page and write it again in four grays.
    pub fn from_png(png: &[u8]) -> Result<Vec<u8>, SmallPngError>;
}
```

LilyPond draws the PNG at 160 dpi, so no step has to resize it. The code crops the
margins, leaves a small white edge, and maps each dot to black, white or one of
two grays. PNG can store such a dot in two bits, with no color table. Measured at
160 dpi, with ImageMagick as a stand-in for the Rust code:

| Page | From LilyPond | Small PNG | GIF, four grays |
|---|---|---|---|
| *Auld Lang Syne* | 112 KB | **40 KB** | 56 KB |
| Largest (*From highest heaven*) | 167 KB | **61 KB** | 78 KB |
| Smallest (*Amazing Grace*) | 45 KB | **15 KB** | 22 KB |

**It is a step after `render`, not a new format.** `Formats::PNG` stays what
LilyPond draws, so callers that want the whole page keep it. The `corpus` command
asks for `Formats::PNG` at 160 dpi and makes each page small.

**Why a Rust crate and not a program.** `png` is pure Rust, under the same licenses
as this project, and nobody has to install anything. ImageMagick or oxipng's
program would be one more tool on every computer and in CI.

### SVG that looks the same everywhere: letters as shapes

LilyPond's usual SVG names the words' font only as `serif`
(159 text pieces in *Auld Lang Syne*). Each computer picks its own serif font, so
words can touch or move away from their notes. LilyPond's other SVG writer
(`-dbackend=cairo`) draws the letters as shapes.

| | Letters as text (today) | Letters as shapes |
|---|---|---|
| Looks the same everywhere | no | **yes** |
| Size of *Auld Lang Syne* | 175 KB (15 KB zipped) | 363 KB (62 KB zipped) |
| Words can be searched and copied | yes | no |

> **Decision (Christoph, 2026-12-30): letters as shapes.** Words under the right
> notes are the point of a hymn page. The price is a file about twice as big, with
> words that cannot be searched; the PDF can still be searched.

It is a choice in `RenderRequest`, so the review pages of `hymn-ingest` keep what
they have.

### One command

`crates/hymn-render/src/main.rs` (new):

```
hymn-render corpus [--corpus DIR] [--out DIR] [--only SLUG]
```

It draws several hymns at the same time, on half of the processor's cores, as
`Pipeline::side_by_side` does (`crates/hymn-ingest/src/pipeline.rs:331`). One
hymn took 4.4 to 4.8 seconds for three or four formats on the author's Mac, so
one after the other the corpus would take about a minute and a half.

It prints a line for each hymn, then the count. Any failure gives a non-zero exit
code after all hymns were tried. Each hymn is made in a folder of its own and
then takes the place of the old one, which is how old pages go away. Only a folder
that belongs to a slug is replaced; nothing else under `--out` is touched.

---

## Work Items

### Phase 0 — No lost pages (a bug fix, useful alone)

- [ ] **0a.** `Artifact::page`, and `collect` returns every page
      (`crates/hymn-render/src/lib.rs:620`), with both spellings. Tests with the
      stub `lilypond` (`:711`), so they run without the real one.
- [ ] **0b.** The cache keeps and gives back every page (`:513`, `:544`).
- [ ] **0c.** Integration test: *The First Nowell* gives as many SVG and PNG
      files as its PDF has pages.

### Phase 1 — Read the corpus

- [ ] **1a.** `CorpusFolder` with tests: sorted slugs; a missing or bad file is
      named in the error.
- [ ] **1b.** `render_pairing.rs` and `tests/one_page.rs` use it.

### Phase 2 — The small PNG

- [ ] **2a.** Add `png`; `cargo deny check bans` and `make check-purity` stay green
      (it may not reach the kernel).
- [ ] **2b.** `SmallPng::from_png`: crop, four grays, write. Unit tests on pictures made
      in the test.

### Phase 3 — The SVG

- [ ] **3a.** Add letters as shapes (`-dbackend=cairo`) as a choice in
      `RenderRequest` and in the cache key (`:368`); `hymn-render corpus` uses it.
      Test: such an SVG has no `<text>`. Check it on LilyPond 2.24, the pinned lowest
      version, as well as 2.26.

### Phase 4 — One command

- [ ] **4a.** `hymn-render corpus`, with the behavior in Design. It makes each PNG page
      small; the big one does not stay in the output.
- [ ] **4b.** `make corpus-files`. `make render-corpus` stays for the seed booklet
      proof or goes away; decide when 4a works.
- [ ] **4c.** CI job `render-integration` runs it on the whole corpus.
- [ ] **4d.** README, CHANGELOG, ROADMAP and this Status table.

---

## Test Plan

- `artifact_collect_returns_every_page_in_order` — both of LilyPond's spellings,
  and ten pages or more (page 10 after page 9).
- `artifact_collect_refuses_a_gap_in_the_pages` — page 1 and 3 is an error.
- `lilypond_render_second_call_gives_every_page_from_the_cache` — same names and
  hashes as the first call.
- `corpus_folder_hymn_names_the_bad_file` — the error says which file.
- `small_png_from_png_crops_the_margins` / `small_png_from_png_keeps_a_blank_page` — an empty
  page must not crash the crop.
- `small_png_from_png_has_four_grays_with_true_black_and_white`.
- `corpus_run_goes_on_after_a_bad_hymn` — the others are made; the run fails.
- `corpus_run_leaves_no_old_page_two`.

Tests that need LilyPond skip with a message when it is not there, as in EPIC-06.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-render/src/lib.rs` | every page, SVG choice |
| `crates/hymn-render/src/corpus.rs` | `CorpusFolder` (new) |
| `crates/hymn-render/src/small_png.rs` | `SmallPng` (new) |
| `crates/hymn-render/src/main.rs` | the `corpus` command (new) |
| `Makefile`, `.github/workflows/kernel-purity.yml` | `corpus-files`, CI |

## Reuse (do NOT recreate)

- `crates/hymn-render/src/lib.rs:392` — `Lilypond::render`, with its private work
  folder and its cache.
- `crates/hymn-render/src/lib.rs:599` — `Artifact::place`, which never leaves half
  a file.
- `crates/hymn-kernel/src/hymn/mod.rs:289` — `Hymn::pair_with_splits`.
- `crates/hymn-kernel/src/engrave/mod.rs:199` — `Lily::engrave`; it already picks
  the size and the verses for one page.

## Compatibility

- **Preserves** the kernel: no change. **Adds** `SmallPng`, `CorpusFolder` and a
  program. **Breaks** `Artifact` (new field) and the names of numbered PNG
  pages; note both in the CHANGELOG.

## Dependencies

- **Blocks:** nothing. It gives EPIC-11 1a its files for each hymn.
- **Built on:** EPIC-04, EPIC-05, EPIC-06.
- **Related:** EPIC-11, still gated on EPIC-10. This EPIC is not gated.
- **Known debt, not in this EPIC:** `render` has no time limit, so a LilyPond that
  hangs would stop the whole run (`docs/TECHNICAL_DEBT.md`, "No subprocess
  timeout"). Worth fixing before 4c.

## Verification

```bash
cargo nextest run -p hymn-render
make corpus-files
ls corpus-render/the-first-nowell-stainer
make purity
```

Exit criteria:

1. Each file in `corpus/pairings/` has a PDF, an SVG, a PNG and a MIDI file.
2. For each hymn, the SVG files and the PNG files are as many as the PDF's pages.
3. Every PNG is under 100 KB a page and can be read on a screen.
4. A second run draws nothing again.
5. The kernel's jobs in CI are unchanged and green.
