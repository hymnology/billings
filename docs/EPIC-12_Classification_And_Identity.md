# EPIC-12: Classification & Identity (CLASS)

## Context

Tune names are the domain's traditional identifiers and they are famously
unreliable: one tune circulates under several names, one name attaches to
several tunes, and spellings drift across hymnals (the reason Zahn numbered
the German chorales and Temperley's Hymn Tune Index numbered the
English-language repertoire instead of trusting names). Texts have the same
problem in milder form — first lines vary by translation and by "O"/"Oh".
Meanwhile EPIC-03 already contains a *latent* classification system: its
compatibility rules decide which texts sing to which tunes, but only
pairwise, at pairing time.

This kata makes classification explicit and first-class, three layers deep:

1. **Texture** — the *swappability class*. Two texts of the same texture are
   interchangeable over any tune that texture fits, and vice versa. This is
   Christoph's core requirement: melody and text classified so that either
   can be swapped out for items of the same texture. Formally: texture
   equality is the quotient of EPIC-03's Strict compatibility relation.
2. **Identity** — content-derived codes that recognize a melody or text
   regardless of name, key, or hymnal: an HTI-style transposed scale-degree
   incipit, a Parsons contour string, a normalized text-incipit key.
3. **Register** — stable corpus numbers (Zahn-style) assigned at promotion
   time, so the corpus can be cited.

Placeholder: `crates/hymn-kernel/src/lib.rs:39` (`pub mod classify`,
commented). Everything here is pure derivation from EPIC-01/02/03 values —
no new dependencies, all three purity gates apply unchanged.

Not in scope: full tune-family *clustering* (graded similarity across the
whole corpus — an `EPIC-12a_SIDEQUEST` candidate once real ingestion data
exists), audio fingerprinting, harmony-aware identity (arrangements are
identified via their tune + arranger credit, not by chord content, v1),
stress/accent-aware text texture (v2 — see Scope).

---

## Prior art — known classification methodologies

What the field already does, and what this EPIC borrows from each:

| Method | System(s) | How it works | Borrowed here |
|---|---|---|---|
| **Nominal** | Tune names; hymnal tune indexes | Curated names (AZMON, NICAEA); no content derivation | Kept as display metadata; never as identity |
| **Registry numbers** | Zahn (German chorales, 1889–93); DKL; HTI tune numbers; hymnary.org authority ids; CCLI (licensing) | A census assigns stable numbers; concordances map hymnal → number | Layer 3 (corpus register) |
| **Metrical** | The metrical index in virtually every hymnal | Syllable-count signatures (CM, 8.7.8.7.D) group interchangeable pairings | The coarse half of texture (already EPIC-01) |
| **Transposed scale-degree incipit** | Temperley's Hymn Tune Index: 15-pitch incipit, degrees 1–7, keynote = last note of the tune, `U`/`D` octave marks; rhythm, accidentals, rests ignored; melisma in parens; hymnary.org numeric incipits; Essen/EsAC folk-song encoding | Transposition-invariant melodic identity, cheap to compare | Layer 2 tune identity (`DegreeIncipit`) |
| **Melodic contour** | Parsons code (*The Directory of Tunes and Musical Themes*, 1975): `*` then `u`/`d`/`r` per note; Barlow & Morgenstern (1950): themes transposed to C | Rise/fall shape only; survives bad memory and bad OMR | Layer 2 fuzzy key (`Contour`) |
| **Interval strings** | Themefinder-style chromatic/diatonic interval sequences; query-by-humming n-grams | Transposition-invariant, finer than contour | Deferred: `DegreeIncipit` subsumes v1 needs; note kept for 12a |
| **Library incipit encoding** | RISM Plaine & Easie | Full notation incipit (pitch + rhythm) for catalogs | Not adopted (rhythm hurts OMR-robustness); cited for the register's export format later |
| **Text identity** | First-line indexes; Julian's *Dictionary of Hymnology*; hymnary.org text authorities | Normalized first lines + authority records | Layer 2 text identity (`TextKey`) |

The synthesis — and what appears to be genuinely new here — is the
**two-sided texture pair**: prior systems classify tunes *or* texts;
Hymn classifies the *socket between them* as the primary object, with
identity codes hanging off each side.

---

## Status

| Component | Status |
|---|---|
| `classify` module scaffold | **Done** |
| `TextTexture` / `TuneTexture` + equivalence theorem | **Done** (`fits` delegates to `hymn::compat`) |
| `DegreeIncipit` (HTI-style) | **Done** (transposition-invariant, tested) |
| `Contour` (Parsons) | **Done** |
| `TextKey` (normalized incipit) | **Done** (curated diacritic fold, not full NFKD) |
| `HymnClass` compound code + display grammar | **Done** (Display + `FromStr` round-trip) |
| Candidate matching (ingestion dedup) | **Done** (`match_tune`, 3 tiers) |
| Corpus register policy (numbers at promotion) | Deferred → EPIC-07 promotion (kernel mints none) |
| Downstream ripples (07/08/09 hooks) | Tracked (Phase 4) — land in those crates |

---

## Goals

- **Texture as a type**: `TextTexture` and `TuneTexture` values such that
  *texture-fit ⇔ EPIC-03 Strict `pair()` success* — proven by test, not
  asserted. Swap sets become lookups: "every text that fits this tune" is
  a texture-key query.
- **Identity that survives renaming and rekeying**: the same melody scanned
  from two hymnals in two keys under two names yields the same
  `DegreeIncipit`; the same text with "O"/"Oh" variance yields the same
  `TextKey`.
- **One compound, human-speakable code** per hymn — texture pair + identity
  pair — that a hymnal index, a database row, a URL, and a scholar can all
  use.
- **Ingestion dedup made mechanical**: EPIC-07's review queue gets ranked
  "this is probably AZMON" suggestions from exact-then-fuzzy code matching.

## Scope

- **TextTexture v1** = canonical meter signature (EPIC-01, alias-blind) +
  refrain shape (`None` or refrain line-counts) + stanza-structure flags
  (doubled). *Deliberately excluded from v1*: stress/accent skeleton
  (iambic 8.6.8.6 vs trochaic 8.6.8.6 mis-swaps exist but are rare enough
  for review to catch; recorded as the known v2 refinement with a test
  reserved as `#[ignore]` documenting the counterexample).
- **TuneTexture v1** = lyric capacity vector per phrase (EPIC-02) + refrain
  capacity + repeat scheme. Derived, never authored.
- **DegreeIncipit** follows HTI conventions where they transfer: keynote =
  final of the canonical melody, degrees 1–7 with octave marks, rhythm
  ignored, melisma continuations skipped (we have real slur data, better
  than parentheses), length = first 15 lyric-bearing notes (configurable
  constant, HTI-compatible default).
- **Contour** = Parsons `*udr` over the same note stream, full first phrase
  + a truncated-12 form for display.
- **TextKey** = language tag + first line folded: lowercase, punctuation
  stripped, leading articles and O/Oh normalized, Unicode NFKD-stripped
  diacritics. Pure string transform, documented character class by
  character class.
- **Register numbers are not computed** — they are allocated (an act, not a
  function). The kernel defines the `CorpusNumber` type and validity rules;
  allocation lives in the EPIC-07 promotion step and the number lands in
  the YAML file's provenance block. The kernel never mints one.

---

## Design

### `classify::texture`

`crates/hymn-kernel/src/classify/texture.rs` (new):

```rust
/// The swappability class of a text: what any compatible tune must offer.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TextTexture {
    meter: MeterSignature,        // canonical, alias-blind (EPIC-01)
    refrain: Option<Vec<u8>>,
    doubled: bool,
}

/// The swappability class of a tune: what it offers a text.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TuneTexture {
    capacity: Vec<u8>,            // per-phrase lyric capacity (EPIC-02)
    refrain_capacity: Option<Vec<u8>>,
    repeat: RepeatScheme,         // e.g. sung-twice-per-stanza
}

impl TextTexture { pub fn of(text: &HymnText) -> Option<Self>; } // None: Irregular
impl TuneTexture { pub fn of(tune: &Tune) -> Self; }

/// THE invariant of this EPIC:
/// fits(tt, tu) == pair(text, tune, arr, Strict).is_ok()  for all values.
pub fn fits(text: &TextTexture, tune: &TuneTexture) -> bool;
```

`fits` must be implemented *by calling the same rule table EPIC-03 uses*
(`hymn::compat`), not by re-deriving it — one source of truth, and the
equivalence theorem test (`texture_fit_iff_pair_ok`, property-tested over
generated fixtures) keeps it honest forever. If the rule table grows a
rule, the texture quotient moves with it and the test still passes;
if someone forks the logic, the test fails. This is the Gold Standard
applied to a *pair of functions*.

### `classify::identity`

`crates/hymn-kernel/src/classify/identity.rs` (new):

```rust
/// HTI-style transposed scale-degree incipit. Content-derived tune identity.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DegreeIncipit(/* Vec<Degree> where Degree = 1..=7 + octave shift */);
impl DegreeIncipit {
    pub fn of(melody: &Melody) -> Self;          // keynote = final; 15 notes
    pub fn display(&self) -> String;             // "5 1 7 6 5 | 4 3 2 1 7D"
}

/// Parsons contour over the same stream.
pub struct Contour(/* Vec<Move> — Up/Down/Repeat */);
impl Contour { pub fn of(melody: &Melody) -> Self; }  // display: "*duurd…"

/// Folded text identity.
pub struct TextKey { pub language: Language, pub folded: String }
impl TextKey { pub fn of(text: &HymnText) -> Self; }
```

Mode note (honest limitation, stated in rustdoc): degree-of-final works
cleanly for major/minor hymnody; modal folk melodies where the final is
not the perceptual tonic will code consistently but "wrongly" — consistency
is what identity needs, so this is accepted and documented, matching HTI's
own convention.

### `classify::code` — the compound

```rust
pub struct HymnClass {
    pub text_texture: TextTexture,
    pub tune_texture: TuneTexture,
}
pub struct HymnIdentity {
    pub text: TextKey,
    pub tune: DegreeIncipit,
    pub contour: Contour,
}
impl Hymn {
    pub fn class(&self) -> HymnClass;       // the socket
    pub fn identity(&self) -> HymnIdentity; // the occupants
}
```

Display grammar (one line, URL-safe variant too):

```text
CM ⋈ 8.6.8.6 · t:while-shepherds-watched · m:5-1-7-6-5-4-3-2-1 · c:*drdduu
└texture pair┘  └text key────────────────┘ └degree incipit────┘ └contour┘
```

Worked example (test fixture): AZMON + "O for a Thousand Tongues" and
AZMON + "Amazing Grace" share the texture pair and the `m:`/`c:` codes but
differ in `t:` — swappability visible at a glance; the two files dedup to
one tune.

### `classify::matching` — ingestion's dedup hook

```rust
pub enum Match { Exact, IncipitPrefix(u8), ContourOnly, None }
/// Rank a candidate melody against known incipits. Pure; the *candidate
/// list* comes from the caller (store/ingest own retrieval).
pub fn match_tune(candidate: &Melody, known: &[(TuneId, DegreeIncipit, Contour)])
    -> Vec<(TuneId, Match)>;
```

Kept deliberately naive in v1 (exact, prefix, contour tiers — no edit
distance, no alignment). The triage metric from EPIC-07 Phase 4 decides
whether 12a (real similarity/tune-family work) is warranted.

---

## Work Items

### Phase 0 — Scaffold

- [x] **0a.** Uncommented `pub mod classify` (`src/lib.rs`); submodules
      `texture` / `identity` / `code` / `matching`.

### Phase 1 — Texture & the theorem

- [x] **1a.** `TextTexture::of` / `TuneTexture::of` / `fits` delegating to
      `hymn::compat::meter_fit`. Test `texture_fit_matches_pair_over_the_fixture_matrix`.
- [x] **1b.** Property test `texture_fit_iff_meter_fit` over generated
      meter/refrain/capacity (guards against a forked rule table). The
      `#[ignore]`d `stress_mismatch_is_a_known_v2_gap` documents the v2 boundary
      (fails on purpose when forced).

### Phase 2 — Identity codes

- [x] **2a.** `DegreeIncipit::of` (keynote = final, degrees + octave marks,
      melisma skip, 15-cap). Tests: transposition invariance (up a 2nd, down a
      3rd — via EPIC-02 `transpose`); melisma skipped; display round-trip.
- [x] **2b.** `Contour::of`. Tests: rise/fall/repeat string; round-trip.
- [x] **2c.** `TextKey::of` folding, rule-by-rule (`O`/`Oh` + punctuation;
      leading-article drop; diacritic fold; language + URL-safe form).

### Phase 3 — Compound & display

- [x] **3a.** `HymnClass` / `HymnIdentity` + `Hymn::class()` / `identity()`;
      Display + `FromStr` round-trips (incl. the `+refrain` grammar). Golden:
      `CM ⋈ 8.6.8.6` and the swappable-texts worked example.

### Phase 4 — Downstream ripples (tracked here; land in their crates)

- [ ] **4a.** EPIC-08 ripple: `textures`, `incipits` columns + fit queries.
- [ ] **4b.** EPIC-07 ripple: `match_tune` in the review queue; `CorpusNumber`
      allocation at promotion, recorded in provenance.
- [x] **4c.** EPIC-09 ripple: melodic-incipit index. Always built into
      `Indices` (each tune row also carries its `Contour`); the printed
      `\book` page is behind the plan opt-in `print-melodic-index`.
      Design: `docs/superpowers/specs/2026-12-18-melodic-incipit-index-design.md`.

### Phase 5 — Backlog: further classification methods

Folded in from Christoph's survey *Methods for organizing and classifying hymn
tunes* (2026-12-18). The survey's bibliographic details are from general
knowledge and approximate: verify dates and volume counts before citing them.
Items marked *(listed)* already appear in the Prior-art table above.

By name:
- [ ] **5a.** Proper vs. common tune: whether a tune is bound to one text or
      usable with any text of its meter.
- [ ] **5b.** Alternate name forms: text-incipit names (German tradition,
      *Ein feste Burg*) and psalm-number names (GENEVAN 42, OLD 100TH) as
      aliases of one tune.

By meter:
- [ ] **5c.** Metre qualifiers: foot type (iambic, trochaic, dactylic) and PM
      (peculiar meter). "With refrain" and "irregular" are EPIC-01 1c.
- [ ] **5d.** Zahn strophic ordering: lines per stanza, then syllable pattern,
      as an optional metrical-index sort.

By melodic incipit:
- [ ] **5e.** Contour index / contour grouping of near-versions *(listed)*.
      4c stores the contour per tune; grouping by it comes here.
- [ ] **5f.** Interval sequences *(listed; deferred)*.
- [ ] **5g.** Transposed letter-name incipits (Barlow & Morgenstern) *(listed
      under contour)*.
- [ ] **5h.** Plaine & Easie export *(listed; register export format)*.
- [ ] **5i.** Keynote choice: `DegreeIncipit` counts from the final note (HTI);
      the survey and hymnary.org count from the tonic. Same note for most hymn
      tunes; decide whether modal tunes need a tonic-based variant.

By catalogue number (Layer 3 register, *listed* as "Registry numbers"):
- [ ] **5j.** External catalogue IDs on a tune: Zahn, Bäumker, DKL, Frost,
      HTI, Pidoux, Stäblein, Cantus ID. A tune may carry several.

By mode or tonal system:
- [ ] **5k.** Key and major/minor classification.
- [ ] **5l.** Church mode (8, or 12 after Glarean), psalm tone, Octoechos —
      for chant and early chorales.

By form and genre:
- [ ] **5m.** Phrase structure as a letter scheme (AAB bar form, AABA, ABAB).
- [ ] **5n.** Genre (plain tune, fuging tune, set piece, anthem), rhythmic form
      (isometric vs. original chorale rhythm), Anglican chant type
      (single, double, triple).

By kinship (overlaps `EPIC-12a_SIDEQUEST_Tune_Families`):
- [ ] **5o.** Tune families (Bayard, G. P. Jackson).
- [ ] **5p.** Cadence-note ordering (Krohn; Bartók, Kodály): sort by each
      phrase's final note.
- [ ] **5q.** Bronson's method: mode plus contour features.
- [ ] **5r.** Essen (EsAC) encoding export *(listed)*.

---

## Notes on the implementation (vs. the Design sketch)

- **`TextTexture`** stores the canonical `Meter` (which already encodes
  base-lines + `doubled`, alias-blind) plus `refrain`, rather than a
  `MeterSignature` + separate `doubled` field — `MeterSignature`'s internals are
  private, and `Meter` is the round-trippable, hashable canonical form.
- **`TextKey` folding** uses a **curated Latin diacritic table**, not full
  Unicode NFKD — the kernel takes no dependency, and the table covers the
  English/German/Latin repertoire (unlisted marks fall through). Documented in
  the rustdoc; a proper NFKD pass is a future opt-in if the corpus needs it.
- **`CorpusNumber`** is *not yet defined* — per the EPIC it is allocated (an
  act) at EPIC-07 promotion, not computed by the kernel; the type + validity
  rules land with that promotion step rather than pre-emptively here.
- **`fits`** exposes a companion `fit_kind` returning the classified `MeterFit`
  (`Exact` / `TuneDoubled`); `fits` collapses it to a bool.

## Test Plan

- The equivalence theorem (1b) — the load-bearing test of the EPIC.
- Transposition-invariance of `DegreeIncipit` — pins "identity survives
  rekeying", the OMR-dedup promise.
- Folding rules one test per rule — pins `TextKey` against silent drift.
- Display/`FromStr` round-trips — pins the code as an interchange format.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-kernel/src/classify/texture.rs` | textures + `fits` |
| `crates/hymn-kernel/src/classify/identity.rs` | incipit, contour, text key |
| `crates/hymn-kernel/src/classify/code.rs` | compound + grammars |
| `crates/hymn-kernel/src/classify/matching.rs` | dedup tiers |

## Reuse (do NOT recreate)

- `hymn::compat` rule table (EPIC-03) — `fits` delegates; forking it is the
  named failure mode.
- `MeterSignature` canonicalization (EPIC-01), `Melody::lyric_capacity` and
  `transpose` (EPIC-02) — every classifier input already exists.

## Compatibility

- **Preserves** all public APIs; classification is additive derivation.
  **Adds** `classify`. **Breaks** nothing. Codes are versioned with the
  display grammar (`c1:` prefix reserved if the grammar ever changes).

## Dependencies

- **Blocks:** EPIC-07 Phase 3+ dedup quality, EPIC-08 texture queries,
  EPIC-09 melodic index (all optional-degraded, none hard-blocked).
- **Built on:** EPIC-01, EPIC-02, EPIC-03.
- **Related:** Temperley's Hymn Tune Index (encoding conventions), Parsons
  1975 (contour), Zahn (register numbers as social objects), hymnary.org
  authority model; `EPIC-12a_SIDEQUEST_Tune_Families` (future).

## Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --lib
python3 .claude/skills/domain-kernel/scripts/check_purity.py crates/hymn-kernel
```

Exit criteria:

1. `texture_fit_iff_pair_ok` holds by property test; no second copy of the
   compatibility rules exists anywhere in the crate.
2. A fixture melody and its transposition produce identical
   `DegreeIncipit`s; two texture-equal texts prove swappable end-to-end
   (pair → engrave both, goldens differ only in lyrics).
3. The compound code round-trips its grammar and appears in exactly one
   place per hymn page/row downstream (no ad-hoc re-derivation).
