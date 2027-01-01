# Changelog

All notable changes to this workspace are recorded here. The crates are
pre-1.0 and unpublished, so a minor change may still break the API.

## [Unreleased]

### Added — every format of one hymn

- `make render auld-lang-syne` makes the PDF, SVG, PNG and MIDI files of one hymn
  in `corpus-render/`. A wrong name gives the list of good ones.

### Fixed — no lost pages (EPIC-14 Phase 0)

- A hymn of two pages gives an SVG and a PNG for each page, `<name>-1.<ext>` and
  `<name>-2.<ext>`. Before, the SVG had only page 1 and the PNG failed.
- **Breaking:** `Artifact` has the new field `page`.

### Added — read a hymn's words in the terminal

- `make text the-first-nowell` prints the title, credits, numbered verses,
  refrain and sources. A wrong name gives the list of good ones.
- `HymnText::plain_text` lays out that page.

### Changed — more space between the words

- The gap between two words under the notes is at least one staff space, about
  twice as wide as before. A hymn with a line that has no room for it keeps the
  old gap, so that no line runs past the right margin: *The Manger Throne* does.

### Changed — bold even verses when five are under the notes

- With five or more verses under the notes, verses 2 and 4 (every second line)
  print bold, so that each line is easy to follow. The chorus stays plain.

### Added — hear a hymn on its review page (EPIC-07 Phase 5h)

- Every review page has a player: Play, Stop, a switch for each voice, and a
  slow speed. The notes come from the same data as the drawing.
- `hymn-ingest review <manifest.yaml>` makes such pages for the hymns of a book
  that are in `corpus/` already.

### Changed — at most five verses under the notes

- A page prints up to five verses under the notes, with numbers when there are
  more, and the others as text after the music. Only verse 1 is under the notes
  when the music does not fit one page otherwise, as before.
- A hymn that just misses one page prints up to two points smaller (staff size
  15 or 14, not 16), as *God rest you merry* does. One that needs two pages
  anyway keeps its size, and so does every hymn in a book.

### Added — double bars inside the music

- An arrangement can say where the book prints a thin double bar: `double-bars`
  lists after which phrases. No. 66 has one.
- **Breaking:** `Arrangement` has the new field `double_bars`, and
  `ArrangementViolation` the new case `DoubleBarOutOfRange`.

### Added — beams show the syllables (EPIC-07 Phase 5g)

- The MusicXML importer reads beams. The notes of one beam are one syllable, as if
  they had a slur, so drafts mark them (`slur: start` / `continue`).
- The proof sheet prints the beams that were read. LilyPond adds none.
- The lines of a tune are cut with less room for lost slurs, because fewer are lost.

### Changed — one line for a composer who is also the arranger

- The page leaves out the "arr." line when it would name the composer again. The
  corpus files keep both credits.

### Changed — beams and slurs follow the syllables

- A beam joins only notes of one syllable. Short notes with a syllable each print
  with flags. A lower voice without slurs takes its syllables from the tune.
- A slur no longer prints where one beam covers all its notes. The corpus files
  keep their slurs: they still say which notes share a syllable.
- The proof sheet does not change.

### Added — verses in two columns (EPIC-07 Phase 5f)

- `hymn-ingest run` sees when the verses of a page stand in two columns, and reads
  the left column before the right one. New: `Columns`.
- A verse line that the page breaks in two becomes one line again, also when its
  end stands after a bracket in the line above or below. A small letter before a
  line (`g`, `q`, `s`, `z`) counts as a misread verse number.
- The `ocr` stage keeps tesseract's table with the place of each word
  (`p0043.tsv`), not only the text. The next run reads all pages once more.
- **Breaking:** `Toolbox::read_words` is gone; use `Toolbox::read_places` and
  `Columns::text`.

### Added — the book's own index (EPIC-07 Phase 3c)

- `hymn-ingest run` reads the index of first lines when the manifest says where it
  is (`index:` with `first`, `last`, `turn`). New stage `index`, between `segment`
  and `omr`. Drafts take their first line, title, printed page, author, composer
  and arranger from it.
- `hymnals/<slug>/index.yaml` corrects entries by hand. The run compares the
  printed pages with the pages where the hymns were found.
- New: `BookIndex`, `IndexEntry`, `IndexPages`, `Picture`, `Turn`, `Roman`,
  `Draft::name_from`, `Toolbox::draw_index_page`, `Toolbox::read_places`.
- **Breaking:** `HymnalManifest` and `RunReport` have the new field `index`, and
  `Stage` has the new variant `Index`.

### Added — drafts cut into lines and syllables (EPIC-07 Phase 5e)

- `hymn-ingest run` cuts verse 1 and the music into lines and marks the syllables
  of every verse. A chorus becomes the refrain. The review page shows the lines
  and marks those that do not fit their notes. New: `Syllables`, `Lyrics`,
  `PhraseCutter`.
- `hymn-ingest score` counts the line ends that were found, and the words with the
  right number of syllables (`Ends`).

### Added — `hymn-ingest promote` (EPIC-07 Phase 5d)

- `hymn-ingest promote <book>-<number>` says what is still to do before a draft
  can go into `corpus/`. With `--reviewed-by <name>` it writes the text, tune,
  arrangement and pairing there, each with an `x-reviewed` block. It never
  overwrites a corpus file.

### Added — repair of misread note lengths (EPIC-07 Phase 5c)

- Kernel: `MusicXml::setting_from_pages` corrects dots and lengths that keep the
  voices of a bar from fitting together. Every changed bar has the new note
  `LengthsAssumed`.

### Added — hymns with an accompaniment, ALPHA (EPIC-07 Phase 5b)

- Kernel: `MusicXml::setting_from_pages` leaves out a piano or organ part and the
  lines in which nobody sings. It puts a solo, a choir on two staves and an open
  score together on two staves. New notes `AccompanimentLeftOut` and
  `UnsungLineLeftOut`.
- Drafts of such hymns are rough and have low priority. `Draft::is_alpha` says so,
  and so do the draft files (`status: alpha`), the run's output and the review
  pages.

### Added — homr reads the music (EPIC-07 Phase 5a)

- `hymn-ingest run` and `score` read the music with homr. `--reader audiveris`
  brings back Audiveris. On the ten golden carols homr gets 93% of the notes
  right, Audiveris 59%. Install it with
  `uv tool install --python 3.12 'homr[cpu]' && homr --init`.
- Kernel: `MusicXml::setting_from_pages` reads a hymn whose pages are a file each,
  and puts printed lines back in page order. New note `PageLeftOut`.
- `Pipeline::reader`, `MusicReader` and `Toolbox::homr` are new.

### Added — a measure of how well the machine reads (EPIC-07 Phase 4a)

- `hymn-ingest score <manifest.yaml>` compares what was read with the hymns of
  the same book in `corpus/`: notes, bars, words and signatures, as Markdown
  tables. Options: `--pages`, `--work`, `--corpus`. It writes no drafts.
- `RunReport::drafts` holds the drafts of a run.

### Added — drafts and review pages (EPIC-07 Phase 3b)

- `hymn-ingest run` now goes on to write a draft text, tune and arrangement of
  every hymn to `corpus-incoming/<hymnal>/` (`--incoming` changes the folder).
  Each draft says in an `x-draft` block where it comes from and what to check.
  A draft that is there already is never overwritten.
- It also makes `review/index.html` in the work folder: one page for each hymn,
  with the scan beside the music and words that were read. Needs LilyPond.
- Kernel: `MusicXml::setting_with_missing_clefs` corrects staves whose clef the
  OMR program did not find. `ImportedSetting::systems` holds the printed lines
  (`tune::PrintedSystem`), and `engrave::Lily::proof` draws them line for line.
  `Yaml::pd_basis_from_str` reads a public-domain basis.
- Import: when the staves disagree about the key signature, the one with the
  most sharps or flats is used and the notes follow it. New notes `KeyAssumed`,
  `ClefAssumed` and `ClefUnplaced`.

### Fixed — note lengths that are not plain or dotted notes

- A sixth of a whole note (a triplet quarter) was written as `6`, which LilyPond
  refuses. It is now `4*2/3` for LilyPond and `1/6` in YAML.

### Added — the ingestion pipeline up to OMR (EPIC-07 Phase 3a)

- `hymn-ingest run <manifest.yaml>` checks the scan, reads the words of every
  page (tesseract), finds which pages belong to which hymn, and reads each
  hymn's music (Audiveris) into MusicXML. Options: `--through`, `--pages`,
  `--work`.
- Results go to `ingest-work/` (git-ignored), under the scan's hash and the
  program's version. A second run reuses them.
- `hymnals/<slug>/segments.yaml` corrects hymn pages by hand; it is optional.
- A missing program skips its stage and says how to install it.

### Added — MusicXML import (EPIC-07 Phase 2a)

- New opt-in kernel feature `import-musicxml`, also part of `full`.
  `import::MusicXml::setting_from_str` turns a MusicXML string into an
  `ImportedSetting`: melody, voices, key, time and pickup. It is built for the
  files that Audiveris writes.
- Everything the mapper assumed, repaired or left out is an `ImportNote` with
  its measure. `ImportError` is only for files with no usable music.
- `roxmltree` is now an optional dependency of `hymn-kernel`. The default build
  stays free of it.

### Fixed — the last rest of carol VIII

- "Good Christian men, rejoice" ends with a quarter rest, as printed on p. 17,
  not an eighth rest. The last bar and the upbeat now make one full bar.

### Fixed — the two seed hymns have their punctuation

- "While shepherds watched" has the marks of the hymnal page its setting was
  copied from (no. 254). "Amazing Grace" has those of *Olney Hymns* (1779),
  taken from the text as quoted on Wikipedia. No word changed.

### Changed — space between the verses after the music

- An empty line now follows each verse that prints after the music.

### Fixed — the ten carols have their punctuation

- Carols I–X now carry the commas, periods, quotation marks and other marks of
  the 1871 book, checked against the scan. No word changed. The first lines
  (`incipit`) have them too.
- Where the print is worn, the mark that fits the sentence is used: a comma
  after "blessing" (IV, stanza 5) and after "my good page" (X, stanza 4).

### Added — the chorus is marked

- A thin double bar ends the verse and the label "Chorus" opens the chorus, in
  every hymn whose tune carries a refrain (carols I, III, VI and VII). Verses
  printed after the music end with the cue "Chorus".

### Changed — a hymn fits one page

- Notes and words are smaller: the staff is 16 points high, not 20. Set it
  with `EngraveOptions::staff_size` or `BookOptions::staff_size`.
- No hymn indents its first line.
- A printed line holds whole phrases and comes as near to four bars as they
  allow (eight in short bars such as 2/4). This replaces the upbeat-only rule
  below. LilyPond breaks the lines only when a phrase is too long for this.
- Every verse prints under the notes when that fits one page. If not, the
  first verse does, and the others follow the music as numbered text, as in
  the 1871 book. Of the twelve corpus hymns, only III (A Virgin unspotted) and
  VI (The First Nowell) need this.
- **Breaking:** `LyricPlacement` gains `OnePage` (the new default) and
  `VersesAfter`. `EngraveOptions` and `BookOptions` gain `staff_size`.
- New test `one_page` in hymn-render checks the page count of every corpus
  hymn with LilyPond. Golden `.ly` files updated.

### Added — two syllables may share one note

- In a pairing's `splits:`, a count of `0` sings a syllable on the same note
  as the one before it. The page prints the two together ("on this",
  "wonder") under that note.
- Kernel: such a syllable has an empty `SyllableSpan::notes`.
- **Breaking:** `AlignError` gains `SplitShareUnanchored`, for a `0` that does
  not follow a syllable sung on exactly one note.

### Fixed — lower voices of six carols match the 1871 book

- I (God rest you merry): the tenor sings D–C on "stray", not a low D.
- III (A Virgin unspotted): the tenor holds one C on "Should".
- IV (Come, ye lofty): from "arms reposing" on, the lower voices move in even
  quarter notes under the dotted tune (14 places).
- VII (Jesu, hail): the tenor is dotted on "narrow".
- X (Good King Wenceslas): the tenor sings E on "moon", not A.
- IV, VII and VIII (Good Christian men) have the slurs, and one tie, that the
  book prints in the lower voices.

### Fixed — all ten carols print their words

- Carols II, V, VI and VIII now print words under every stanza. VI (The First
  Nowell) and II (The Manger Throne) use splits and stay `!force`, because an
  irregular meter always needs it. V and VIII pair strict.
- V (Come, tune your heart) and VIII (Good Christian men): the book repeats
  the closing words in stanza 1 only. The other stanzas now repeat theirs too.
- II prints a second, nearly equal setting for stanzas 2 and 3. Those stanzas
  now take the first setting.
- II and V have the upbeat the book prints. II's bass has its two G sharps
  before "Son of Mary".
- VI: "north-west" is two syllables.

### Fixed — three more carols print their words

- Carols III (A Virgin unspotted), IV (Come, ye lofty) and IX (Sleep, Holy
  Babe) now pair strict and print words under every stanza. III and IX use
  note splits; "risen" (IV) and "reverent" (IX) are sung one syllable shorter.
- Carol IX did not match the 1871 book: "breast" was a half note short in
  every voice, which pushed all later notes across the bar lines, and seven
  notes had the wrong pitch. All are corrected against the scan.

### Fixed — AZMON is now the real tune

- `corpus/tunes/azmon.yaml` and its SATB setting held made-up practice notes.
  They now hold the tune and harmony printed in *American Hymn and Tune Book*
  (1860), p. 94: A major, 3/2, with a half-note pickup. The Rust test
  fixtures still use the practice notes.

### Fixed — WINCHESTER OLD is now the real tune

- `corpus/tunes/winchester-old.yaml` and its unison setting held made-up
  practice notes. They now hold the tune of Este's *Psalmes* (1592): F major,
  4/4, with a quarter-note pickup.
- New four-voice setting `winchester-old-satb`, copied from an image of a
  hymnal page found online (no. 254, book not named). "While shepherds
  watched" now uses it, and has its six stanzas.

### Changed — hymns with an upbeat break lines between phrases

- When an arrangement has a `pickup`, a printed line now ends only where a
  phrase ends, even inside a bar. The next line then opens with its own
  upbeat, as hymnals print it. The first line has no indent, so two phrases
  fit. Hymns without a pickup are unchanged.

### Added — final bar line

- Every hymn now ends with a final bar line (thin, then thick), alone and in
  a book. Golden `.ly` files updated.

### Added — pickup (upbeat) in arrangements (EPIC-07 Phase 1a)

- An arrangement file may give `pickup:`, the length of the music before the
  first bar line. The engraver writes it as LilyPond's `\partial`, for a
  single hymn and in a book. Files without `pickup` are unchanged.
- Kernel: `TimeSig::bar` gives the length of one bar. `Arrangement::check`
  reports a pickup that is empty or not shorter than a bar.
- **Breaking:** `Arrangement` gains a `pickup` field, and
  `ArrangementViolation` gains `PickupOutOfRange`.
- Carol I (God rest you merry) has a quarter-note pickup, so "rest" is now
  the downbeat, as printed in the 1871 book. Carols III (A Virgin unspotted),
  VI (The First Nowell) and VIII (Good Christian men, rejoice) have their
  printed pickups too.

### Added — per-line note splits in pairings (EPIC-07 Phase 1a)

- Kernel: `LineSplit` (notes per syllable for one stanza line),
  `Alignment::of_with_splits`, and `Hymn::pair_with_splits`. `Hymn::pair`
  is unchanged and calls it with no splits. `Hymn::validate` re-checks the
  alignment with the hymn's splits; `Hymn::splits` returns them.
- **Breaking:** `PairingRecord` gains a `splits` field, and `AlignError`
  gains `SplitLineMissing`, `SplitSyllableCountMismatch` and
  `SplitNoteCountMismatch`.
- YAML: a pairing file may list `splits:`, with `stanza` and `line` counted
  from 1. Files without splits are unchanged.
- `render_pairing` lists every line that needs a split.
- Carol I (God rest you merry) now pairs strict with 11 splits and renders
  words under every verse.

### Fixed — lyrics follow the alignment exactly

- The engraver now writes one lyric token per note: a syllable on several
  notes is followed by a blank `_` for each further note, and every lyric
  line sets `ignoreMelismata`. Before, LilyPond held a syllable only over
  slurred notes, so a split melisma (no slur in the music) shifted every
  later syllable one note early. Golden `.ly` files updated.

### Fixed — one centered rest when two voices rest together

- Each staff now consists LilyPond's `Merge_rests_engraver`. Two voices on
  one staff with an equal rest at the same time print one centered rest,
  not one rest above the other. Golden `.ly` files updated.

### Added — EPIC-07 Phase 1a draft: carols I–X from Christmas Carols New and Old

- Ten carols (Nos. I–X) in `corpus/`: a text, tune, arrangement and pairing
  each, with page provenance. Drafts, not yet reviewed against the scan.
- New example `render_pairing`: checks one pairing straight from `corpus/`,
  can rewrite its files in canonical form, and renders PDF + MIDI for review.
- `docs/SCHEMA.md` now shows the real forced-pairing syntax (`policy: !force`
  with an indented `reason:`); the old `{ force: … }` form never parsed.

### Added — EPIC-07 Phase 0b: hymnal manifest and `inventory` command

- `hymn-ingest` gains `HymnalManifest` (reads `hymnals/<slug>/manifest.yaml`
  and checks every field), the Inventory stage (`Inventory::take` hashes the
  scan and counts its pages with `pdfinfo`) and a `hymn-ingest inventory
  <manifest.yaml>` command.
- First manifest: `hymnals/christmas-carols-new-and-old/manifest.yaml`
  (Bramley & Stainer, Novello, 1871; 196 pages), pinned by SHA-256. A second
  manifest, `hymnals/alleluia-1915/manifest.yaml`, is kept for later runs.
- Scan added: `docs/pdfs/Christmas Carols New and Old - Stainer.pdf`.
- `deny.toml` lets `hymn-ingest` use `serde_yaml_ng` for its manifest.

### Added — EPIC-07 Phase 0a: XML crate chosen, `hymn-ingest` scaffold

- `roxmltree` is the chosen MusicXML reader for the future `import-musicxml`
  kernel feature. `deny.toml`, the Makefile and `kernel-purity.yml` ban it
  from every crate except `hymn-kernel`, and from the pure default graph.
- New empty workspace member `crates/hymn-ingest` (the ingestion adapter).
  `make no-free-fns` now checks it.

### Breaking — lyric lines refuse empty syllables; `\-` writes a hyphen

`Token::parse_line` turned `a--b`, `-ab` and `ab-` into empty syllables, and a
syllable could not hold a literal hyphen.

- `Token::parse_line` now returns `Result<Line, String>`. It fails on an empty
  syllable and on a `\` not followed by `-` or `\`. A text YAML file with such
  a line now fails to decode.
- `\-` is a hyphen inside a syllable, and `\\` is a backslash.
  `Token::display_line` writes these escapes, so every line round-trips.

**Migration:** handle the `Result` from `Token::parse_line`. Escape any literal
`-` or `\` inside a syllable in corpus lyrics.

### Fixed — melody matching and degree octaves

- `Match::rank` no longer matches a melody with no notes (an empty OMR read
  was an `Exact` match for another empty tune). It skips known tunes with an
  empty incipit, and a `ContourOnly` match needs at least one move.
- `Degree::between` saturates the octave at `i8::MIN`/`i8::MAX` instead of
  wrapping when two hand-built pitches are more than 127 octaves apart.

### Breaking — `Dur` addition is checked, never clamped

Adding two `Dur` values could overflow `u64` (a panic in debug builds), and a
sum too big for `u32` was quietly turned into `u32::MAX/1`.

- `impl Add for Dur` is removed. Use the new `Dur::checked_add(self, rhs) ->
  Option<Dur>`. It works in `u128` and returns `None` when the reduced sum does
  not fit in `u32`.
- `Phrase::duration` and `Melody::duration` now return `Option<Dur>`.
- New `ArrangementViolation::DurationOverflow { voice }`. `Arrangement::check`
  reports it for a voice whose total does not fit, instead of comparing a
  wrong number.

**Migration:** replace `a + b` with `a.checked_add(b)` and handle `None`. Handle
`Option` from `duration()`. Add an arm for the new violation where you match
`ArrangementViolation` in full.

### Breaking — `hymn-render` never hands back a stale or partial file

- New `RenderError::MissingOutput(Format)`. `Lilypond::render` returns it when
  LilyPond does not write a requested format (e.g. MIDI from a source with no
  `\midi` block). It used to skip that format, so an old file of that name in
  `out_dir` could be returned, and the cache entry never completed.
- LilyPond now writes into the per-call temp dir. Only the requested files move
  to `out_dir`, so a MIDI-only render leaves no stray PDF.
- Files in `out_dir` and in the cache are written to a temp file and then
  renamed, so an interrupted run cannot leave a cut-off file that later counts
  as a cache hit.
- The temp dir is removed on every exit path, errors included.

**Migration:** add an arm for `RenderError::MissingOutput` where you match
`RenderError` in full.

### Breaking — refrain lyrics are aligned and engraved

A hymn whose tune carries the refrain used to pair, but the refrain's words
got no notes and were never printed. Now they are.

- New `hymn::alignment::RefrainAlignment { phrases: Vec<Vec<Range<u16>>> }`:
  the note range of each refrain syllable, line by line.
- `Alignment` gains `pub refrain: Option<RefrainAlignment>`. It is `Some` when
  the text has a refrain and the tune's phrase count is the first stanza's
  lines plus the refrain's lines.
- New `AlignError::RefrainSyllableCountMismatch { line, syllables, notes }`.
  `Alignment::of` reports it against stanza 0.
- `Lily::engrave` and `Lily::book` add the refrain's words once, after the
  first selected stanza (`verseA`), as most hymnals print it.

**Migration:** add `refrain: None` (or `..Default::default()`) where you build
an `Alignment` literal. Add an arm for the new variant where you match
`AlignError` in full.

### Breaking — transposition refuses spellings it cannot write

`Pitch::transpose` used to return any alteration, so a strange interval could
give `fisisis` (bad LilyPond) or `F###4` (YAML that does not parse again). Now
the alteration must be in −2..=2, and every `transpose` returns a `Result`.

- New `tune::pitch::TransposeError` (`AlterOutOfRange { step, alter }`,
  `OctaveOutOfRange { octave }`). It implements `std::error::Error`.
- New const `Pitch::MAX_ALTER` (`2`).
- These now return `Result<_, TransposeError>`: `Pitch::transpose`,
  `PitchClass::transpose`, `Event::transpose`, `Phrase::transpose`,
  `Melody::transpose`, `Arrangement::transpose`.
- `Lily::engrave` now returns `Result<LilySource, TransposeError>`. It fails
  only when `EngraveOptions::transpose` is set and cannot be spelled.
- The octave no longer saturates at the `i8` bound. It is an error.

**Migration:** add `?` or handle the error at each call. With no
transposition, `Lily::engrave` never fails.

### Added — EPIC-12 4c: melodic-incipit index

- `HymnalPlan::print_melodic_index` and YAML key `print-melodic-index`
  (optional, default `false`, left out when `false`). `Hymnal::compose` copies
  it onto `Hymnal::print_melodic_index`.
- `Indices::melodic: Vec<MelodicRow>`, always built: one row per distinct
  `DegreeIncipit`, sorted note by note, each `MelodicTune` with its name,
  Parsons `Contour` and hymn numbers. `MelodicRow::grouped()` gives the incipit
  in phrase groups (`11231 34554`).
- `Lily::book` prints a "Melodic Index" `\bookpart` after the metrical index
  when `print_melodic_index` is set. With it off, output is unchanged. New
  golden: `crates/hymn-kernel/tests/golden/seed_booklet_melodic.ly`.

**Breaking:** `HymnalPlan`, `Hymnal` and `Indices` gain public fields, so code that builds
them field by field must add the new fields.

### Breaking — EPIC-13: every function hangs off a type

Every module-level function moved onto a type. Arguments, return values and
behavior are unchanged unless noted. Only the call path changed. No
`#[deprecated]` wrappers were kept: nothing outside this workspace consumes the
crates yet.

**`hymn-kernel`**

| Old path | New path |
|---|---|
| `codec::yaml::{text,tune,arrangement,pairing,hymnal_plan}_from_str` | `codec::Yaml::…_from_str` (also `codec::yaml::Yaml`) |
| `codec::yaml::{text,tune,arrangement,pairing,hymnal_plan}_to_string` | `codec::Yaml::…_to_string` |
| `engrave::engrave(hymn, opts)` | `engrave::Lily::engrave(hymn, opts)` |
| `engrave::book(hymnal, opts)` | `engrave::Lily::book(hymnal, opts)` |
| `hymn::pair(…)` | `hymn::Hymn::pair(…)` |
| `hymn::validate::validate(&hymn)` | `hymn.validate()` |
| `hymn::alignment::align(text, melody)` | `hymn::alignment::Alignment::of(text, melody)` |
| `hymn::alignment::align_with_overrides(…)` | `Alignment::of_with_overrides(…)` |
| `hymn::compat::meter_fit(&meter, refrain, capacity)` | `meter.fit(refrain, capacity)` |
| `hymn::compat::refrain_counts(&text)` | `text.refrain_counts()` |
| `text::scan::scan(&text)` | `text.scan()` |
| `hymnal::compose(plan, hymns)` | `hymnal::Hymnal::compose(plan, hymns)` |
| `classify::matching::match_tune(candidate, known)` | `classify::matching::Match::rank(candidate, known)` |
| `classify::texture::fits(&text, &tune)` | `text.fits(&tune)` (on `TextTexture`) |
| `classify::texture::fit_kind(&text, &tune)` | `text.fit_kind(&tune)` |
| `text::fixtures::*`, `tune::fixtures::*` (test-only) | `HymnText::amazing_grace()`, `Tune::azmon()`, `Arrangement::azmon_satb()`, … |

**`hymn-render`**

| Old path | New path |
|---|---|
| `cache_key(source, req, version)` | `req.cache_key(source, version)` — **argument order changed** |
| `diag::parse(stderr)` | `Diagnostic::parse(stderr)` |

### Added

- `make no-free-fns`: runs the guard
  `.claude/skills/domain-kernel/scripts/check_no_free_fns.py --strict` (and its
  tests) over both crates. It is part of `make purity` and `make ayce`, and it
  runs in the CI `conventions` job.
- `hymn-render`: `RenderRequest::check_basename()`. **Breaking:** new
  `RenderError::InvalidBasename` variant (the enum is exhaustive).

### Fixed

- `Degree` (`"1UU"`, `"5D"`) no longer overflows. `from_str` returns
  `IdentityParseError("degree octave out of range")` past the `i8` range
  instead of panicking in debug builds, and `Display` writes `i8::MIN` as 128
  `D` marks instead of panicking.
- The YAML pitch parser (`Token::parse_pitch_class`) no longer panics on a
  long run of accidentals (128+ `#` or `b` overflowed an `i8` in debug
  builds). It now stops with an error at the first mark past two.
- `cargo doc` with `-D warnings` is clean again (8 broken or redundant
  intra-doc links).
- `Hymn::pair` with `PairingPolicy::Strict` no longer rejects a text whose
  refrain the tune carries (tune capacity = stanza + refrain). `Alignment::of`
  now aligns each stanza to the leading phrases and skips the trailing refrain
  phrases. The refrain itself is still not aligned.
- `Lilypond::render` rejects a `basename` that is empty, `.`, `..`, or holds
  `/`, `\` or NUL, with `RenderError::InvalidBasename`. Before, `../x` wrote
  artifacts outside `out_dir`.
- `Pitch::transpose` (and `PitchClass::transpose`) no longer panics on a large
  `Interval::generic` (`i8` overflow). An octave or alteration beyond `i8` now
  saturates instead of wrapping or becoming a natural.
- `Lily::engrave` and `Lily::book` no longer reference a `soprano` voice the
  arrangement lacks. Lyrics attach to the highest voice present, and only
  staves with a voice are drawn. Before, a setting without a soprano produced
  LilyPond that failed to compile.
- Lyric variable names no longer wrap after 26 stanzas: stanza 27 is
  `verseAA`, not a second `verseA` that overwrote stanza 1's lyrics.
- Writing a pitch with an alteration of `i8::MIN` no longer overflows, in both
  the YAML tokens and the LilyPond note names.
