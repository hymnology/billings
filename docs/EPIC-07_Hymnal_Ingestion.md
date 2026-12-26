# EPIC-07: Hymnal Ingestion — scan & import (INGEST)

## Context

The corpus has to come from somewhere. Christoph collects **public-domain
hymnals** — physical books and scans — and each one is a trove of exactly the
triple this kernel models: texts, tunes, arrangements, already paired and
indexed by the hymnal's own metadata system. This EPIC builds the road from
*scanned page* to *reviewed YAML corpus files*.

Honesty up front: **OMR (optical music recognition) on 19th-century
engravings is imperfect**, and OCR on fraktur-adjacent or worn type is too.
This pipeline is therefore designed around a human review loop, provenance
on every emitted file, and a measured triage rate — not around pretending
automation will be clean.

Split of concerns (the purity seam inside this EPIC):

- **Pure, in the kernel** (feature `import-musicxml`): MusicXML *string* →
  `Tune`/`Arrangement` mapping. Bytes in, values out, opaque errors — the
  same seam pattern as EPIC-04.
- **Impure, in `crates/hymn-ingest`**: scanning, OMR/OCR tool orchestration,
  file wrangling, review queue, YAML emission.

Not in scope: copyright *clearance tooling* (policy lives in EPIC-00 2b;
this EPIC records provenance and PD basis per item), a review web UI
(v1 review is filesystem + rendered PDFs side-by-side; EPIC-11 may grow a
UI later), audio files (5h plays the notes in the page).

---

## Status

**Closed 2026-12-26.** See [Closing](#closing).

| Component | Status |
|---|---|
| XML-crate decision | **Done** (`roxmltree`, Phase 0a) |
| Kernel `import-musicxml` feature (pure mapping) | **Done** (2a) |
| hymn-ingest crate + pipeline skeleton | **Done** (0a, 0b, 3a): `inventory` and `run` commands |
| Hymnal inventory manifest format | **Done** (0b; first hymnal: `christmas-carols-new-and-old`) |
| OMR stage | **Done**: homr (5a) or Audiveris (3a); carols with a piano are **alpha** (5b) |
| OCR stage (texts & hymnal indices) | Done (3a, 3c, 5f) |
| Drafts with provenance; review pages (scan beside music) | **Done** (3b) |
| Triage metric (`hymn-ingest score`) | **Done** (4a) |
| `promote` command | **Done** (5d) |
| Golden set: 10 hand-verified hymns | **Done** (1a): all ten reviewed by Christoph, 2026-12-26 |

---

## Goals

- **A repeatable pipeline**: hymnal scans in → candidate YAML + review
  artifacts out, idempotent per (hymnal, page, tool-versions).
- **Provenance on everything**: every emitted corpus file carries which
  hymnal, which page, which scan (hash), which tool produced it, and its PD
  basis — machine-checkable by EPIC-03's `validate` (`RightsIncoherent`).
- **The hymnal's own metadata harvested**: its indices (first-line, tune,
  metrical) are *data about pairings* — OCR them into candidate pairing
  records, not just the music pages.
- **Measured quality**: a triage metric (% of items needing hand-correction,
  by stage) reported per hymnal run, so effort goes where the numbers say.

## Scope

- Input: PDF or per-page image scans of hymnals whose PD status Christoph
  attests in the inventory manifest.
- OMR tool v1: **Audiveris** (best open-source option; emits MusicXML).
  Since 5a the default is **homr**; Audiveris stays as the second choice.
  The pipeline treats OMR as a replaceable stage — tool name + version are
  pipeline config and provenance fields, not code assumptions.
- OCR tool v1: **tesseract** for text blocks and index pages.
- Every automated emission lands in `corpus-incoming/`, never `corpus/`.
  Promotion to `corpus/` is a human act, recorded in the file's provenance
  (`reviewed-by`, date).
- The **golden set**: the first 10 hymns of the first hymnal are done fully
  by hand to calibrate — they become both corpus seed and the pipeline's
  accuracy benchmark.

---

## Design

### Kernel side: `import::musicxml` (feature-gated, pure)

`crates/hymn-kernel/src/import/musicxml.rs` (new):

```rust
pub fn tune_from_musicxml(xml: &str) -> Result<ImportedSetting, ImportError>;

/// OMR output rarely separates tune-identity from arrangement; the mapper
/// returns both candidates and lets review decide the split.
pub struct ImportedSetting {
    pub melody: Melody,               // top voice
    pub voicing: Option<Voicing>,     // if multi-voice recognized
    pub key: Option<Key>, pub time: Option<TimeSig>,
    pub confidence: ImportNotes,      // warnings, ambiguities — data, not logs
}
pub struct ImportError(/* opaque, same pattern as CodecError */);
```

The XML crate (e.g. `roxmltree` — small, no-copy, well-maintained; decided
at 0a like EPIC-04's crate decision) is optional, feature-only, banned from
the default graph.

> **0a decision (corrigendum, 2026-12-19).** Chosen: **`roxmltree` v0.21**.
> The mapper walks a whole score — parts, measures, notes, attributes — so a
> read-only tree fits it better than a stream. `roxmltree` has no
> dependencies of its own, never copies the input, and needs no `unsafe` in
> the mapper. `quick-xml` (v0.42) was the runner-up: faster and streaming,
> but walking events by hand is more code for no gain at hymn size, and its
> serde route ties the mapper to MusicXML's schema shape. **Two notes for
> 2a:** (1) Audiveris writes a `<!DOCTYPE score-partwise …>` line, and
> `roxmltree` refuses any DTD by default (`allow_dtd: false`), so the mapper
> must parse with `ParsingOptions { allow_dtd: true, .. }`. It still resolves
> no external entities. (2) Compressed `.mxl` files are zip archives; the
> kernel takes only the XML string, so unzipping is `hymn-ingest`'s job.
> `roxmltree` is banned in `deny.toml` (allowed only as `hymn-kernel`'s own
> dependency) and listed in `BANNED` in the Makefile and `kernel-purity.yml`.
> The optional dependency and the `import-musicxml` feature arrive with the
> code in 2a, so no unused dependency sits in the manifest until then.

### `crates/hymn-ingest`: the pipeline

```rust
pub struct HymnalManifest {       // hymnals/<slug>/manifest.yaml
    pub slug: String, pub title: String, pub year: u16,
    pub publisher: String, pub pd_basis: String,   // Christoph's attestation
    pub scan: ScanInfo,           // source, dpi, page count, sha256 per page
}

pub enum Stage { Inventory, Segment, Omr, Ocr, Map, Emit, Review }
pub struct StageReport { pub stage: Stage, pub ok: u32, pub flagged: u32, /* … */ }

pub fn run(manifest: &HymnalManifest, cfg: &PipelineCfg)
    -> Result<Vec<StageReport>, PipelineError>;
```

Stage sketch: **Segment** (split pages into hymn-numbered regions — hymnals
are blessedly regular; heuristics + manual override map),
**Omr** (Audiveris per region → MusicXML), **Ocr** (tesseract per text/index
region), **Map** (kernel import + text assembly → candidate aggregates),
**Emit** (EPIC-04 codec → `corpus-incoming/`, provenance attached, plus an
EPIC-06 rendered PDF of the *recognized* music for side-by-side review),
**Review** (triage list sorted by confidence; promotion tooling:
`hymn-ingest promote <book>-<number> --reviewed-by cd`).

Rationale for the side-by-side render: the fastest OMR check a musician can
do is *look at the two scores*. The pipeline mass-produces that comparison —
scanned original next to re-engraved recognition — which is also, quietly,
the whole system's first end-to-end exercise (scan → kernel → LilyPond →
PDF).

### Index harvesting

Hymnal index pages OCR into **candidate pairing records** (text-incipit ↔
tune-name ↔ hymn-number) and metrical-index entries. These cross-check the
per-page recognition ("page 213's tune should be AZMON per the index") —
the hymnal's own metadata system audits our recognition of it.

---

## Work Items

### Phase 0 — Decisions & scaffold

- [x] **0a.** Chose `roxmltree` (corrigendum note above); `deny.toml` and
      the `BANNED` lists gain the ban. `crates/hymn-ingest` scaffolded and a
      workspace member; `make no-free-fns` covers it.
- [x] **0b.** `HymnalManifest` + inventory command over the first real
      hymnal. Christoph picked the Christmas one: **Christmas Carols New and
      Old** (Bramley & Stainer, Novello; first series 1871; this scan is the
      complete 70-carol edition, 196 pages). It feeds the EPIC-11 story.
      `hymn-ingest inventory hymnals/christmas-carols-new-and-old/manifest.yaml`
      passes. A second manifest, `alleluia-1915` (Sheppard, 1915), is kept
      for later runs; the test checks every manifest under `hymnals/`.

> **0b corrigendum (2026-12-19).** Where the build differs from the sketch:
> - `ScanInfo` has `origin` (where the scan came from), `file` (path relative
>   to the manifest's folder), `dpi` (optional — archive PDFs do not say),
>   `pages`, and **one `sha256` for the whole file**, not one per page. A
>   page is pinned by that hash plus its page number. Per-page hashes return
>   if image-folder scans are added; only PDF scans are read so far.
> - `year` is `u16` and `pd-basis` is a string in the corpus token form
>   (`pre-1931`), as sketched. The kernel's token parser is crate-private;
>   Emit (3b) turns the string into `Rights` through the codec.
> - The manifest is the adapter's own config, so `hymn-ingest` reads it with
>   `serde_yaml_ng` directly. `deny.toml` now lets `hymn-ingest` wrap that
>   crate. The pure kernel graph is unchanged.
> - Page counts come from `pdfinfo` (poppler). If it is missing, the command
>   says so and exits 2; the real-scan test skips loudly.
> - Exit codes: 0 scan matches, 1 mismatch, 2 could not run.

### Phase 1 — The golden set (by hand)

- [x] **1a.** Hand-author 10 hymns from that hymnal into `corpus/` (schema
      from EPIC-04), full provenance. These are the benchmark and the demo
      corpus.
      **Progress (2026-12-20):** Nos. I–X drafted into `corpus/` (texts,
      tunes, Stainer-book arrangements, pairings), checked with
      `render_pairing`, **awaiting Christoph's review**. Two pair strict
      with 0 violations (VII, X). Seven need `!force` because later stanzas
      differ in syllable count from stanza 1 (and II/IX have two settings or
      repeats). Pairing files now take `splits:` (per-line note splits); with
      them I (God rest you merry) pairs strict and renders every verse.
      Arrangement files now take `pickup:` (anacrusis); I, III, VI and VIII
      use it. Open kernel gaps found: no repeats or last-verse-only endings.
      **Progress (2026-12-22):** III, IV and IX pair strict too. IX was
      corrected against the scan.
      **Progress (2026-12-23):** all ten print words under every stanza. V
      and VIII pair strict; II and VI keep `!force` because their meter is
      irregular. A split count of `0` lets two syllables share a note. All
      ten have now been read against the scan note by note. I, III, IV, VII
      and X had errors in the lower voices only; the tunes were right.
      **Review (2026-12-26):** Christoph passed all ten. Their files
      have an `x-reviewed` block.

### Phase 2 — Pure mapper

- [x] **2a.** `MusicXml::setting_from_str` against MusicXML fixtures
      (checked-in strings, including Audiveris-flavored quirks). Tests: melody,
      SATB voicing, key/time; ambiguity lands in `ImportedSetting::notes`, not
      errors.

> **2a corrigendum (2026-12-23).** Where the build differs from the sketch:
> - The function is `MusicXml::setting_from_str`, not a free
>   `tune_from_musicxml` (project rule: no free functions). `confidence:
>   ImportNotes` became `notes: Vec<ImportNote>`: each note has a measure and
>   an `ImportIssue`. `ImportedSetting` also has `pickup`, because arrangements
>   gained one in 1a.
> - **Phrases:** MusicXML does not mark where a line of the hymn ends, so each
>   voice is one phrase. Emit (3b) or the reviewer must split it.
> - **Mode:** Audiveris writes the key signature but never major or minor.
>   Major is assumed and `ModeAssumed` says so.
> - **Voices:** Audiveris' voice numbers are not reliable. Lines are found by
>   stem direction, then height. A shared stem goes to both lines, and so does
>   a lone note on a two-line staff (`UnisonAssumed`).
> - **Lyrics** in the file are not read (`LyricsIgnored`); words come from Ocr.
>   Repeats are not modeled in the kernel (`RepeatIgnored`).
> - **Checked against:** all 12 four-voice corpus arrangements, written as
>   Audiveris-style MusicXML and read back note for note
>   (`tests/musicxml_import.rs`), plus five public Audiveris files read by hand
>   (3.0, 5.9 and 5.11; not checked in). No page of *our* hymnal has gone
>   through Audiveris yet; that is 3a.

### Phase 3 — Pipeline stages

- [x] **3a.** Segment + Omr + Ocr orchestration (process spawning lives
      here; tool presence detected, skipped-loudly like EPIC-06).

> **3a corrigendum (2026-12-23).** Where the build differs from the sketch:
> - **Order:** Inventory, Ocr, Segment, Omr. OCR runs first because a hymn's
>   printed number and title, read by tesseract, are what Segment looks for.
>   `segments.yaml` beside the manifest corrects it by hand.
> - **Segments are whole pages**, not regions. In this book every hymn starts
>   on a new page. A book with two hymns on a page needs regions later.
> - The entry point is `Pipeline { tools, work, pages, through }.run(..)`, not a
>   free `run`. `StageReport.flagged` is a list of sentences, not a count.
> - Audiveris gets one PDF for each hymn, so a hymn on two pages comes back as
>   one piece. It is told to write plain MusicXML, so nothing needs unzipping.
>   Its time limit for one step is raised from 120 to 900 seconds; on a busy
>   machine the default stopped a good run.
> - **First real run** (Audiveris 5.11.0, Nos. I–X, upper staff only, against
>   the golden set): 853 of 1191 notes found (72%), and 791 of those also have
>   the right length. This is a rough count: it compares pitches without their
>   order, and a note that both voices share counts twice in the golden set but
>   once in the reading. The real measure is 4a. The lower staff is not scored,
>   because of the clef (below). A two-page hymn takes 15–30 seconds on an idle
>   machine.
> - **Segment on the whole book:** by itself it finds 68 of the 70 hymns, four of
>   them by working out a number that OCR misread; it names the two it cannot
>   place. With the book's `segments.yaml` it finds all 70 and flags nothing.
> - **Pages with only verses** make Audiveris fail the whole hymn, although it
>   has read the other pages. It saves them in its own book file, so the pipeline
>   runs it once more on that file. A page without music is flagged only when its
>   words do not look like verses. With this, Nos. I–X all come out.
> - **Two known weak spots for 3b:** (1) This book's old bass clef is often not
>   recognized. Audiveris then names the notes as if in the treble clef and the
>   MusicXML does not say so; its log does, and the run flags it. (2) Notes
>   are lost, and in No. VIII many eighth notes come out as quarters, because
>   the old straight flags are missed.
- [x] **3b.** Map + Emit with provenance; side-by-side review page via
      hymn-render.

> **3b corrigendum (2026-12-23).** Where the build differs from the sketch:
> - **The review is a web page, not a PDF.** `review/index.html` in the work
>   folder lists the hymns; each hymn's page has the scan on the left, what was
>   read on the right, and a list of things to check. The music is drawn line
>   for line as in the book, with bar numbers (`Lily::proof`). A page needs no
>   PDF tool and can be made again for one hymn alone.
> - **Provenance** is an `x-draft` block at the end of every draft: hymnal,
>   number, scan hash, scan pages, program with version, and what to check. The
>   codec skips `x-` keys, so a draft is a valid corpus file.
> - **Drafts** go to `corpus-incoming/<hymnal>/`, laid out like `corpus/`. Emit
>   never changes a file that is there: it may hold corrections. Delete a draft
>   to get a new one. Drafts have no pairing files (3c) and `promote`
>   (5d) makes one when it moves a hymn to `corpus/`.
> - **The low staff:** Audiveris names on its output the staves whose clef it did
>   not find. Those, and staves with a clef that no hymn has there, are renamed
>   to the bass clef. When the staves have different key signatures, the one
>   with the most sharps or flats counts: worn signs get lost, none are made up.
>   A change that every staff has is taken as real. Everything assumed is
>   listed.
> - **Second count** (Nos. I–X, as in 3a: pitches without their order; not the
>   real measure, which is 4a): low staff 877 of 1167 right (75%), before the
>   clef and key rules 248 (21%). Upper staff 978 of 1191 (82%), before the key
>   rule 947; 3a's 853 was counted in another way. The key signature is right in
>   all ten. The rules were made while looking at these ten, so expect less on
>   other hymns.
> - **Words:** verse 1 comes from under the notes as one long line, the other
>   verses as printed. Of the 70 carols, 66 have further verses.
> - **Still weak:** lost notes, lost eighth flags, the time signature of Nos. II
>   and IX, minor keys (always read as major), titles in black letter.
- [x] **3c.** Index harvesting → candidate pairings; cross-check report.

> **3c corrigendum (2026-12-24).** What was built, and where it differs:
>
> - The index of the first book is a table, printed sideways, on scan pages
>   187–190: number, first line, source of the words, air, page. It has no tune
>   names and no metres, so there are no pairing records. Its facts go into the
>   drafts instead (first line, title, page, names).
> - Each column is read alone, without lines and curly braces. Read as whole
>   pages, the text was not usable.
> - Hymn numbers that read twice are shared out by likeness and page.
> - **Count:** all 70 rows found. Of 350 cells, 307 (88%) were right. The other 43
>   and the numbers in doubt are corrected in `hymnals/<slug>/index.yaml`, by
>   comparison with the scan.
> - **Cross-check:** the printed page and the scan page are 6 apart. This put
>   right three misread pages, and showed that the book itself has the pages of
>   Nos. 38 and 40 the wrong way round.
> - Names are as printed ("J. Barnby"); a person completes them and adds the years.

### Phase 4 — Measurement

- [x] **4a.** Run the full pipeline over the golden-set pages; score
      recognition against the hand-authored truth; publish the triage
      metric in this EPIC's corrigendum. **The number decides Phase 5**
      (tune thresholds / swap tools / accept manual-heavy flow).

> **4a corrigendum (2026-12-23).** Measured with
> `hymn-ingest score hymnals/christmas-carols-new-and-old/manifest.yaml --pages 8-27`
> (Audiveris 5.11.0, tesseract 5.5.6, Nos. I–X):
>
> | No. | Notes right | Notes to fix | Bars right | Verse 1 words | Other verses |
> |---|---|---|---|---|---|
> | 1 | 184/270 (68%) | 86 | 2/20 (10%) | 28/45 (62%) | 182/184 (99%) |
> | 2 | 119/211 (56%) | 95 | 0/13 (0%) | 34/43 (79%) | 93/183 (51%) |
> | 3 | 192/302 (64%) | 116 | 0/25 (0%) | 41/48 (85%) | 242/244 (99%) |
> | 4 | 138/244 (57%) | 109 | 0/16 (0%) | 37/46 (80%) | 198/198 (100%) |
> | 5 | 102/189 (54%) | 88 | 1/25 (4%) | 31/34 (91%) | 126/144 (88%) |
> | 6 | 143/265 (54%) | 129 | 0/25 (0%) | 42/44 (95%) | 138/139 (99%) |
> | 7 | 155/251 (62%) | 96 | 3/34 (9%) | 35/41 (85%) | 85/87 (98%) |
> | 8 | 140/234 (60%) | 94 | 0/18 (0%) | 40/45 (89%) | 81/92 (88%) |
> | 9 | 65/180 (36%) | 116 | 0/12 (0%) | 27/35 (77%) | 71/84 (85%) |
> | 10 | 143/212 (67%) | 69 | 0/17 (0%) | 29/42 (69%) | 170/170 (100%) |
> | **All** | 1381/2358 (59%) | 998 | 6/205 (3%) | 344/423 (81%) | 1386/1525 (91%) |
>
> | Voice | Right | Wrong length | Wrong pitch | Lost | Too many |
> |---|---|---|---|---|---|
> | soprano | 424/606 (70%) | 46 | 50 | 86 | 3 |
> | alto | 288/585 (49%) | 32 | 183 | 82 | 12 |
> | tenor | 322/595 (54%) | 17 | 137 | 119 | 1 |
> | bass | 347/572 (61%) | 21 | 103 | 101 | 5 |
>
> - Key signature right: 10 of 10
> - Major or minor right too: 9 of 10
> - Time signature right: 9 of 10
> - Upbeat right: 7 of 10
> - Notes outside the corpus version (preludes, second settings), not counted above: 204
> - Files that need no correction: texts 0 of 10, tunes 0 of 10, arrangements 0 of 10
>
> **How it counts.** Each voice is laid beside the corpus note by note, in order.
> A note is right when pitch and length are right. "To fix" is the number of
> single corrections: change, add or remove one note. Rests, slurs, ties and
> fermatas are not scored. Capitals and punctuation of words are not scored. Bars
> before or after the corpus version are left out, with one cut for all voices.
> The counts in 3a and 3b ignored the order of the notes and were too kind.
>
> **What limits the result:**
> - **Music: Audiveris loses notes.** The book has 2250 different note heads
>   here; Audiveris saw about 1550. When it loses the alto or tenor note, the
>   mapper gives the other note of the staff to both voices, which then counts as
>   a wrong pitch. That is why the inner voices look worst. A better mapper cannot
>   gain much.
> - **A sharper picture helps little.** The scan has a black-and-white layer of 651
>   dpi, but Audiveris draws the PDF at 300. Tried on Nos. III, IV and VIII: 470
>   of 780 notes right at 300 dpi, 483 at 400 dpi, 487 from the black layer alone
>   at 400 dpi. Not built in.
> - **Words are nearly done by the machine.** In Nos. V, VIII and IX the "lost"
>   words of the other verses are repeats that the corpus writes out and the book
>   does not print. In No. II, verses 2 and 3 stand under notes and are not found.
>   Verse 1, under the notes, is weaker.
>
> **Limits of the measure:** ten hymns of one book, and the clef and key rules were
> made while looking at them. The corpus files are checked against the scan but not
> yet reviewed by Christoph (1a); a mistake there counts against the machine.
>
> **Phase 5:** drafts of the words are worth using now. Drafts of the music need
> about 100 corrections for each hymn of about 236 notes. Tuning Audiveris will
> not change that much, so the choice is another music reader or music by hand.
> `score` can compare another reader on the same pages.

### Phase 5 — A better music reader

- [x] **5a.** Try another OMR program on the golden set and build it in if it is
      better. Audiveris stays as the second choice.

> **5a corrigendum (2026-12-24).** [homr](https://github.com/liebharc/homr) 1.0.0,
> a neural network that runs on this machine without a graphics card, on the same
> pages with the same `score`:
>
> | No. | Notes right | Notes to fix | Bars right | Verse 1 words | Other verses |
> |---|---|---|---|---|---|
> | 1 | 264/270 (98%) | 8 | 17/20 (85%) | 28/45 (62%) | 182/184 (99%) |
> | 2 | 191/211 (91%) | 20 | 7/13 (54%) | 34/43 (79%) | 93/183 (51%) |
> | 3 | 286/302 (95%) | 16 | 16/25 (64%) | 41/48 (85%) | 242/244 (99%) |
> | 4 | 231/244 (95%) | 15 | 5/16 (31%) | 37/46 (80%) | 198/198 (100%) |
> | 5 | 181/189 (96%) | 8 | 20/25 (80%) | 31/34 (91%) | 126/144 (88%) |
> | 6 | 259/265 (98%) | 6 | 20/25 (80%) | 42/44 (95%) | 138/139 (99%) |
> | 7 | 236/251 (94%) | 15 | 24/34 (71%) | 35/41 (85%) | 85/87 (98%) |
> | 8 | 209/234 (89%) | 28 | 6/18 (33%) | 40/45 (89%) | 81/92 (88%) |
> | 9 | 145/180 (81%) | 38 | 2/12 (17%) | 27/35 (77%) | 71/84 (85%) |
> | 10 | 202/212 (95%) | 10 | 11/17 (65%) | 29/42 (69%) | 170/170 (100%) |
> | **All** | 2204/2358 (93%) | 164 | 128/205 (62%) | 344/423 (81%) | 1386/1525 (91%) |
>
> | Voice | Right | Wrong length | Wrong pitch | Lost | Too many |
> |---|---|---|---|---|---|
> | soprano | 593/606 (98%) | 9 | 1 | 3 | 2 |
> | alto | 541/585 (92%) | 37 | 7 | 0 | 2 |
> | tenor | 531/595 (89%) | 20 | 42 | 2 | 2 |
> | bass | 539/572 (94%) | 21 | 11 | 1 | 4 |
>
> - Key signature right: 10 of 10
> - Major or minor right too: 9 of 10
> - Time signature right: 9 of 10
> - Upbeat right: 9 of 10
> - Notes outside the corpus version (preludes, second settings), not counted above: 304
> - Files that need no correction: texts 0 of 10, tunes 4 of 10, arrangements 0 of 10
>
> - **Notes right: 93%, with Audiveris 59%. Corrections: 164, with Audiveris
>   998.** homr is better on each of the ten hymns. It takes about 10 seconds a
>   page.
> - `--reader homr` is the default, `--reader audiveris` the second choice. Each
>   has its own result folder, so both can be compared at any time.
> - homr reads the picture of one page and writes a file for each page.
>   `MusicXml::setting_from_pages` joins them. On page 10 homr took lines 1 and 3
>   for other instruments than lines 2 and 4; the mapper puts such lines back in
>   page order with the places that homr writes beside the notes. Without this the
>   result was 87%.
> - homr does not tell its version. It is read from the folder of the installed
>   Python package.
> - **Still weak:** No. IX (81%), with its prelude and change of time; the length of
>   notes in 6/8 (No. VIII); the tenor.
> - oemer was not tried: homr is built on it, and oemer's own page calls homr an
>   improved version.
> - The limits of the measure in 4a hold here too: ten hymns of one book.

- [x] **5b (ALPHA).** Read hymns that have an accompaniment, or that change between a
      solo, a choir and an open score.

> **5b is ALPHA and has low priority** (decided by Christoph, 2026-12-24): plain
> four-voice hymns come first. A hymn with a piano or organ part gets
> `status: alpha` in its `x-draft` block, "ALPHA" in the output of the run, and a
> place in a list of its own at the end of the review pages.
>
> **5b corrigendum (2026-12-24).** The first run over the whole book (70 carols)
> gave poor drafts for 13. Twelve of them have a piano part: Nos. XI, XXII, XXX,
> XLII, XLIX, LI, LIII, LV, LX, LXII, LXIII and LXV. The other is No. IX.
>
> - homr writes a piano as one part with two staves. In this book only those
>   twelve carols have such parts, so the other 58 drafts did not change, and
>   neither did the score of Nos. I–X.
> - The accompaniment and lines without singers are left out, each with a note.
>   The voices go on two staves: high and low. A lone bass staff is the low one.
>   A solo is given to both voices of its staff, with a note.
> - Four voices on four staves: a tenor on a treble staff sounds an octave lower
>   than it is written. The piano part of No. XXII shows that this book means it so.
> - Where homr did not bracket the staves of a page, they are put together again:
>   a line ends below its piano, and before a treble staff that follows a bass staff.
> - **Not solved:** a choir line that homr takes for a piano is lost (No. XXII,
>   third line, without a note beside a line that has singers). Staves in old chant
>   notation are not read (No. XLIX). No. IX changes its time in the middle.
> - There is no golden set for these twelve. Three were compared with the scan by
>   eye: Nos. XXII, XXX and XLIX.

- [x] **5c.** Repair note lengths that homr misread.

> **5c corrigendum (2026-12-24).** homr reads the heads well, but adds dots or loses
> them. One wrong length moves all later notes of its voice in the bar.
> `import/rhythm.rs` looks for the cheapest set of misreadings (a dot, half or
> double the length, a rest that is not there) with which the voices fill the bar
> and start together. A short bar on which all voices agree stays short.
>
> | | Before | After |
> |---|---|---|
> | Nos. I–X: notes to fix | 164 | 143 |
> | Nos. I–X: bars right | 128 of 205 (62%) | 148 of 205 (72%) |
> | Nos. I–X: upbeats right | 9 of 10 | 10 of 10 |
> | 58 plain carols: bars that are not full | 436 | 96 |
> | 58 plain carols: bars with a hole | 476 | 82 |
>
> - **A full bar is not always a right bar.** The repair guesses, so every bar that
>   it changed has a note: "note lengths did not fit the bar; the likely ones used"
>   (489 bars in the 58 plain carols).
> - The costs were chosen on Nos. I–X, which are also the measure. Changing them by
>   a third or more moved the result only a little (137 to 158 corrections in the
>   trial), but there is no second golden set to prove them.
> - Three hymns got slightly worse: Nos. III (16 to 19), V (8 to 10) and VII (15 to
>   17). The soprano has 3 right notes fewer; the other voices have 26 more.
> - The places that homr writes beside the notes were not used: some are wrong by the
>   width of a note's space.
> - Only homr's pages are repaired. Audiveris files are read as before.
> - **What is left in Nos. I–X:** 65 wrong pitches, 42 of them in the tenor, and 59
>   wrong lengths. No. IX is still poor: its time signature is not read right.

---

- [x] **5d.** `promote`: move a corrected draft into `corpus/`.

> **5d corrigendum (2026-12-24).** `hymn-ingest promote christmas-carols-new-and-old-014`
> says what is still to do and writes nothing. When nothing is left, add
> `--reviewed-by <name>`.
>
> - **It holds a hymn back** while a `check:` list has entries (the person takes
>   out what is done), while a verse line and its phrase differ in syllables, while
>   the voices do not fit, or while the hymn or a file of that name is in `corpus/`.
> - **The tune's melody is the arrangement's soprano**, so notes are corrected once,
>   in the arrangement. The tune draft gives the name, composer and source.
> - **Names** come from the incipit, the tune name and the arranger (or composer).
>   A person can write another `id` in a draft.
> - **The pairing** is made new. For splits or a forced meter, put a pairing file at
>   `corpus-incoming/<book>/pairings/<book>-<number>.yaml`; its policy and splits
>   are used, its ids are not.
> - **The drafts stay**: without them the next `run` would make them again.
> - **Tried on Nos. I–X**, put back through a copy of the corpus: all ten go in.
>   No raw draft of Nos. 11–70 does.

- [x] **5e.** Cut verse 1 and the music into lines, and mark the syllables.

> **5e corrigendum (2026-12-24).** The verses after the first are printed line by
> line. They show how many lines a verse has and how long each is.
>
> - **Syllables** (`syllables.rs`) are split by rule, with a short list of odd words.
>   The list was made with the ten golden carols in view, so 99% there is a little
>   too good for other words.
> - **Verse 1** (`lyrics.rs`) is cut where the length fits, before a capital and
>   after a sign. A line that OCR lost becomes `???`. When the other verses end in
>   `&c.`, the rest is the chorus.
> - **The music** (`phrases.rs`) is cut where the number of notes fits, after a long
>   note or a rest, at the same place in the bar, and never while a voice holds a
>   note. Lost slurs make too many notes, so too many cost less than too few. The
>   length of the lines in time was tried as a hint; it did not help.
> - **ALPHA carols** keep one long phrase.
> - **Score, Nos. I–X:** line ends in verse 1 55 of 63 (87%), in the music 47 of 63
>   (75%); syllables 1374 of 1386 words (99%). Words of verse 1 went from 81% to 84%,
>   because glued words (`bow,And`) are parted. The costs were chosen on these ten,
>   so expect a little less on the others.

- [x] **5f.** Read verses that stand in two columns.

> **5f corrigendum (2026-12-24).** OCR reads straight across the page, so two
> verses side by side became one with double lines.
>
> - **Columns** (`columns.rs`) looks for an empty strip near the middle of the
>   page, with words on both sides in at least four lines. The strip must be wider
>   than a word gap (about 13 dots; the narrowest strip is 16). In the first book
>   it finds 17 pages of 196, all right by eye.
> - **Broken lines** (`verses.rs`): a line that starts with a small letter goes on
>   with the line above when that one has no sign at its end.
> - **Result:** the verses of 18 carols changed. Nos. 16, 21,
>   28, 34, 39, 52, 54, 56 and 61 now have all their verses, equally long. The
>   score of Nos. I–X did not change.
> - **Still open:** the end of a line that starts with a capital (No. 40, "One.")
>   stays a line of its own.

- [x] **5g.** Take from the beams which notes share a syllable.

> **5g corrigendum (2026-12-26).** homr reads beams, and the importer did not use
> them. The book has one beam for each syllable, so a beam now counts as a slur.
>
> - **Result**, tunes of the 14 hymns in the corpus: of 73 notes that go on with a
>   syllable, 66 are marked, 22 before. Wrongly marked: 5, all of them before too.
>   The corpus slurs of No. LVII were set by hand from the same page.
> - **Lines:** a note without a syllable now costs 8, not 4 (`phrases.rs`). Line
>   ends found in the music: 64 of 82, 62 before; too many: 19, 21 before.
> - **Still open:** the other 7 are slurs over longer notes that homr did not read.
>   Beams of the alto, tenor and bass were not measured: the corpus does not mark
>   all of their syllables.

- [x] **5h.** Hear a hymn on its review page, one voice at a time if wanted, for
      drafts (`run`) and for hymns in `corpus/` (`review`). See
      [the design](superpowers/specs/2026-12-26-hear-the-hymn-design.md).

## Test Plan

- Pure mapper: fixture-driven, always-on, in the kernel's suite.
- Pipeline: stage-level tests with tool stubs; integration behind tool
  detection.
- The golden set as ground truth — recognition accuracy is a *reported
  metric*, not a pass/fail test (honesty rule: publish the real number).

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/import/musicxml.rs` | pure MusicXML mapping |
| `crates/hymn-ingest/src/*` | manifest, stages, review queue |
| `crates/hymn-ingest/src/score.rs` | the triage metric: drafts against `corpus/` |
| `hymnals/<slug>/manifest.yaml` | per-hymnal inventory + attestation (first: `christmas-carols-new-and-old`) |
| `corpus-incoming/` vs `corpus/` | machine output vs reviewed truth |

## Reuse (do NOT recreate)

- EPIC-04 codec for all emission; EPIC-06 render for review PDFs; EPIC-03
  `validate` as the promotion gate (`RightsIncoherent`, alignment checks).

## Compatibility

- **Preserves** kernel purity (mapper is feature-gated, string-in).
  **Adds** `import-musicxml` feature + hymn-ingest crate. **Breaks** nothing.

## Dependencies

- **Blocks:** corpus growth for EPIC-08/09/11.
- **Built on:** EPIC-02, EPIC-03, EPIC-04, EPIC-06.
- **Related:** hymnary.org's DNAH metadata conventions — a manual
  cross-reference source during review, not an API dependency.

## Verification

```bash
cargo test -p hymn-kernel --features full       # pure mapper + corpus round trip
cargo check --no-default-features --lib        # feature stays out of default
cargo test -p hymn-ingest
cargo run -p hymn-ingest -- run hymnals/<first>/manifest.yaml --through review
```

Exit criteria:

1. Golden set: 10 reviewed hymns in `corpus/`, validating clean.
2. Pipeline runs end-to-end on the first hymnal; triage metric published.
3. Every `corpus/` file names its page, scan hash, PD basis, and reviewer.

### Closing

Checked on 2026-12-26:

1. **Met, with known warnings.** 15 reviewed hymns, the golden ten and five
   promoted drafts. Ten validate with no warning. I, III and IX (`strict`) and
   II and VI (`!force`) report lines whose syllable count is not the meter's.
   The book prints them so, and each line that does not fit its notes has a
   split.
2. **Met.** `run` goes through all 70 hymns. `score` on the 15 reviewed ones:
   94% of the notes right (2957 of 3147), 94% of the words (2173 of 2318), about
   14 note corrections a hymn.
3. **Met for this book.** The seed hymns *Amazing Grace* and *While Shepherds
   Watched* do not come from a scan, so they have no page, hash or reviewer.

Not part of this EPIC, and still open: the other 55 drafts (12 of them alpha), a
second setting for II, repeats and last-verse endings in the kernel, and
`match_tune` in the review queue (EPIC-12 4b). `BACKLOG.md` lists them.
