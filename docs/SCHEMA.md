# Corpus Schema — the YAML authoring contract

This is the human authoring contract for the `corpus/`. Every file is **one
aggregate**, hand-authored and git-diffable; the `hymn-kernel` codec
(`--features codec-yaml`) parses and emits exactly this grammar. You can author
a new hymn without reading any Rust — this document is sufficient.

The codec is a pure seam: it takes a `&str` and returns a value (or a
`String`), never touching the filesystem. Loading files from disk is an
adapter's job (EPIC-07/08).

## Conventions (all files)

- **Keys are `kebab-case`** (`public-domain`, not `publicDomain`).
- **Unknown keys are errors** — this catches typos in hand-authored files. The
  parse fails with a line/column location.
- **Extension escape hatch:** any key beginning with `x-` is ignored by the
  codec (e.g. `x-source-scan: pXX`). Use it for data the schema does not model.
- **Scalar grammar** (shared by every file):
  | Kind | Token | Examples |
  |---|---|---|
  | Pitch | scientific notation | `C4` (middle C), `F#4`, `Bb3`, `G5`, `C-1` |
  | Pitch class (keys) | letter + accidentals | `G`, `F#`, `Eb` |
  | Duration | note value + dots, or a fraction | `1` whole, `2` half, `4` quarter, `8` eighth, `4.` dotted quarter, `3/8` |
  | Time signature | `beats/unit` | `4/4`, `6/8`, `3/4` |
  | Key | `<tonic> [major\|minor]` | `G major`, `Eb minor`, `G` (major implied) |
  | Meter | display form | `CM`, `LM`, `8.7.8.7`, `8.6.8.6.D` |
  | Years | `start-end`, open end allowed | `1725-1807`, `1954-` |
  | Rights | one of two keys | `{ public-domain: pre-1928 }`, `{ public-domain: dedicated }`, `{ copyright: "Hope Publishing" }` |

Pitch spelling is **preserved, never normalized**: `G#4` and `Ab4` are distinct
(the kernel transposes by spelled interval, not semitone).

## Corpus layout

```
corpus/
  texts/<slug>.yaml
  tunes/<slug>.yaml
  arrangements/<tune-slug>/<slug>.yaml
  pairings/<slug>.yaml
  hymnals/<slug>.yaml
```

Ids are validated slugs: lowercase ASCII letters, digits, and single interior
hyphens; must start with a letter (`while-shepherds-watched`, `psalm-23`).

---

## `texts/<slug>.yaml` — a HymnText

A line is written as **one string**: spaces separate words, `-` marks
syllable breaks *within* a word (the unit tune alignment consumes). `stanzas`
is a list of stanzas, each a list of line-strings.

Write punctuation as printed, joined to its word (`lof-ty,`). Use curly double
quotes (`“`, `”`). A line that contains `: ` or ends in `:` needs YAML quotes
around it.

```yaml
id: amazing-grace
incipit: Amazing grace how sweet the sound
title: Amazing Grace          # optional; omit if same as the incipit
language: en
meter: CM
stanzas:
- - A-maz-ing grace how sweet the sound      # `-` = syllable break
  - That saved a wretch like me
  - I once was lost but now am found
  - Was blind but now I see
attribution:                  # optional; role-grouped
  authors:
  - name: John Newton
    years: 1725-1807
origin:                       # optional
- collection: Olney Hymns
  year: 1779
topics: [Grace]               # optional
scripture:                    # optional
- book: 1 Chronicles
  verses: 17:16-17
rights:
  public-domain: pre-1928
```

Optional fields (omit when empty): `title`, `refrain` (a list of line-strings,
like one stanza), `attribution`, `origin`, `topics`, `scripture`. The
`attribution` roles are `authors`, `translators`, `versifiers`, `composers`,
`arrangers`, each a list of `{ name, years? }`.

The declared `meter` must match the line syllable counts, or the kernel's
`scan` reports it (`CM` = 8.6.8.6).

---

## `tunes/<slug>.yaml` — a Tune

The `melody` is the canonical (soprano) line: a list of **phrases**, each a list
of **events**. A note is `{ pitch, dur }` with optional `tie`, `slur`,
`fermata`; a rest is `{ rest: <dur> }`.

```yaml
id: azmon
name: AZMON                    # displayed in small caps by convention
melody:
- - { pitch: E4, dur: '2' }    # phrase 1 (8 notes = the "8" of 8.6.8.6)
  - { pitch: A4, dur: '4' }
  - { pitch: A4, dur: '4' }
  - { pitch: B4, dur: '2' }
  - { pitch: B4, dur: '2' }
  - { pitch: C#5, dur: '4' }
  - { pitch: B4, dur: '4' }
  - { pitch: A4, dur: '2' }
- - { pitch: B4, dur: '2' }    # phrase 2 (6 notes)
  # …
composer:                      # optional; list of { name, years? }
- name: Carl G. Gläser
  years: 1784-1829
origin:
- collection: Modern Psalmist
  year: 1839
rights:
  public-domain: pre-1928
```

Event fields:

| Field | Meaning | Default |
|---|---|---|
| `pitch` | a note's pitch (scientific) | — (present ⇒ note) |
| `rest` | a rest's duration | — (present ⇒ rest) |
| `dur` | a note's duration | required on notes |
| `tie` | tied into the next note (same pitch, one syllable) | `false` |
| `slur` | `start` / `continue` — a melisma (one syllable over several notes) | `none` |
| `fermata` | a pause over the note | `false` |

Mark every melisma, also one the book shows only with a beam. The page prints a
beam for its short notes, and a slur only where no single beam covers it.

The number of **syllable-bearing** notes per phrase (notes minus slur/tie
continuations) is the tune's *lyric capacity* — it must match a text's meter for
the two to pair.

---

## `arrangements/<tune-slug>/<slug>.yaml` — an Arrangement

One harmonized setting of a tune. `voices` maps `soprano`/`alto`/`tenor`/`bass`
to a melody each (same event grammar); any subset is allowed (a unison setting
is just `soprano`). All present voices must agree on phrase count and total
duration.

`pickup` is the length of the music before the first bar line (the upbeat, or
anacrusis), as a duration token. Leave it out when the setting starts on beat
one. It must be shorter than one bar. In *God rest you merry*, "God" is the
pickup and "rest" is beat one, so its file has `pickup: '4'`.

`double-bars` lists where the book prints a thin double bar inside the music:
`2` is after the second phrase. Leave it out when there is none. The double bar
before a chorus and the final bar print by themselves.

Phrases also set the printed lines: a line ends only where a phrase ends, as
near to four bars as the phrases allow, so the next line opens with its own
upbeat.

```yaml
id: azmon-satb
tune: azmon                    # the tune this sets, by id
key: A major
time: 3/2
pickup: '2'                    # optional; music before the first bar line
double-bars: [2]               # optional; a thin double bar after phrase 2
voices:
  soprano:
  - - { pitch: E4, dur: '2' }
    # … (the tune)
  alto:
  - - { pitch: E4, dur: '2' }
    # …
  tenor:
  - - { pitch: E3, dur: '2' }
    # …
  bass:
  - - { pitch: E3, dur: '2' }
    # …
arranger:                      # optional; list of { name, years? }
- name: Lowell Mason
  years: 1792-1872
rights:
  public-domain: pre-1928
```

---

## `pairings/<slug>.yaml` — a PairingRecord

The corpus form of *text ⋈ tune @ arrangement*: just the id-triple and a
policy. An adapter loads the three referenced aggregates and calls the kernel's
`pair()` to realize a `Hymn`.

```yaml
id: amazing-grace-azmon
text: amazing-grace
tune: azmon
arrangement: azmon-satb
policy: strict
```

A forced pairing uses the YAML tag form:

```yaml
policy: !force
  reason: irregular carol, sung thus by custom
```

`policy` defaults to `strict` if omitted. `strict` requires the text's meter to
fit the tune's capacity; `force` builds anyway and records why (surfaced by the
kernel's `validate`, never hidden).

### `splits` — when a later stanza fits the notes differently

By default each syllable takes the next slur group of its phrase. When a line
has a different syllable count from its phrase's slur groups, give it a split:
how many notes each syllable is sung on, in order. Lines with no split keep
the default.

```yaml
splits:
- stanza: 2          # counts from 1, as the hymnal prints verse numbers
  line: 1            # counts from 1
  notes: [1, 1, 1, 1, 1, 2, 1]   # "In Beth-le-hem in Jew-ry": "Jew" on 2 notes
```

Rules: one count per syllable; the counts add up to the phrase's notes (rests
excluded). A split can join two slur groups under one syllable, or break a slur
so two syllables share it. It cannot add a note.

A count of `0` puts a syllable on the same note as the syllable before it, which
must be sung on exactly one note. The page prints the two together: with
`notes: [1, 1, 1, 0, 1, 0, 1, 1]`, "They gleamed on this won-der-ful night"
prints "on this" and "wonder" under one note each.

A bad split is an alignment failure (an error under `strict`). The canonical
form writes `notes` as a block list. The `render_pairing` example prints
every line that needs a split, with its note count.

When singers shorten a word, write it with fewer breaks instead: `risen` on one
note, `rev-erent` on two. The printed spelling does not change.

---

## `hymnals/<slug>.yaml` — a HymnalPlan

The recipe for a composed book (EPIC-09): a title, ordered sections listing
pairing slugs, a numbering plan, a cross-reference policy, and an optional
melodic-index print switch. `compose` turns
it plus the realized hymns into a numbered, indexed `Hymnal`.

```yaml
title: Seed Booklet
sections:
- name: Hymns
  hymns:                        # pairing slugs, in printing order
  - amazing-grace-azmon
  - while-shepherds-winchester
numbering: !sequential 1        # or: !section-blocks [1, 100]  |  preserve-source
cross-reference: omit           # or: cross-reference
print-melodic-index: true       # optional; default false, left out when false
```

`numbering` is one of:

| Form | Meaning |
|---|---|
| `!sequential 1` | one running sequence across the book from 1 |
| `!section-blocks [1, 100]` | each section starts a fresh block |
| `preserve-source` | numbers from each hymn's source provenance (facsimile re-issue) |

`cross-reference: cross-reference` makes a shared tune's index row list every
hymn that uses it; `omit` lists only the first.

`print-melodic-index: true` prints a "Melodic Index" page after the metrical
index: each tune's opening notes as scale degrees in phrase groups
(`51122321 233432 5`), then the tunes and their numbers. The index data is
always built into the composed `Hymnal`; this key only controls the printed
page.

## Round-trip guarantee

Parse-then-emit is **semantic identity**: `from_str` then `to_string` then
`from_str` yields an equal value for every aggregate (unit- and
property-tested). The emitted form is the canonical form — the files under
`corpus/` are exactly what the codec emits, so `to_string` output is a valid
starting point for hand-authoring a new entry.
