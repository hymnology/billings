# EPIC-11: Web Hymnal Delivery — the songbook reborn (WEB)

## Context

This is where the circle closes. In the late 1990s, christmassongbook.net
put Christmas carols on the web: lyrics, music, and in-browser playback via
the **Beatnik plugin**. The plugin era ended; Beatnik died; the site's
playback died with it. The domain data — carols, arrangements, pairings —
was entangled with a proprietary renderer, and rotted at the renderer's
pace, not its own.

Twenty-some years later the stack answers back: the kernel owns the music;
the web app is adapter number four. Scores render to **SVG** (EPIC-06),
playback is **MIDI-derived audio through the Web Audio API** — a W3C
standard, no plugin — and the interactive logic (browse, pair, transpose,
compose) runs in the browser through the **WASM component** (EPIC-10),
which is itself just the kernel. When today's web stack dies in its turn,
the corpus and kernel walk away clean. That is the design lesson of the
Beatnik grave, made executable.

**Status of this EPIC: 🔒 Gated (design only)** until EPICs 05, 06, 09, 10
have shipped. It exists now to fix the target the earlier EPICs aim at, and
it deliberately stays lighter on specification than 01–10: the web layer
should be designed against the *shipped* boundary, not a predicted one.
Work items below are the plan's shape, not yet its commitments.

Not in scope even when ungated: accounts/social anything, non-PD content
licensing flows, native mobile apps (the component makes them possible;
they get their own EPIC when wanted).

---

## Status

| Component | Status |
|---|---|
| Delivery architecture decision (static-first) | 🔒 Gated (design below) |
| Corpus site generator | 🔒 Gated |
| Score display (SVG) + part views | 🔒 Gated |
| Playback (MIDI → Web Audio) | 🔒 Gated |
| Custom hymnal builder (compose-in-browser) | 🔒 Gated |
| PDF download flow | 🔒 Gated |
| christmassongbook.net pilot | 🔒 Gated |

---

## Goals

- **The corpus, browsable**: every text, tune, arrangement, and pairing —
  with the six indices (EPIC-09) as the site's navigation, because the
  hymnal metadata system *is* good information architecture.
- **Plugin-free playback**: LilyPond MIDI (EPIC-06) → audio in the browser
  via Web Audio; a "hear your part" mode from part projection (EPIC-03) —
  the thing Beatnik did, rebuilt on standards, plus what it never did.
- **Custom hymnals**: pick hymns, choose tunes per text (the many-to-many
  dynamic as UI!), order into sections, number, get indices — `compose`
  running in the browser via the component — then download the book as
  PDF (server-side EPIC-06).
- **The pilot**: christmassongbook.net reborn — the Christmas corpus
  (EPIC-07's first hymnal) published as the proof.

## Scope (design-level)

- **Static-first architecture**: the corpus is git-versioned files; the
  site is a build artifact — pre-rendered SVG scores, pre-generated MIDI,
  index pages from EPIC-09 output. Dynamic behavior (transpose on the fly,
  compose) is client-side via the component. The only server *requirement*
  is PDF generation (LilyPond can't run in the page — yet); v1 can even
  make that a pre-rendered per-hymn PDF + a small render service for custom
  books only.
- Playback v1 decision to make when ungated: soundfont-based MIDI player
  (e.g. a maintained web MIDI player library) vs. pre-rendered audio files
  per part. Criteria: part-mixing UX (soprano loud, others soft — choir
  practice mode), payload size, maintenance risk. **The corpus must not
  care which wins** — that's the whole point.
- Tech stack decision (framework, hosting) deferred to ungating; the
  constraint that survives any choice: *all hymnal logic through the
  component; the app may not reimplement one kernel rule.* (Lint-level
  enforcement idea: the JS bundle has no meter parser to import.)

---

## Design (shape, to be firmed at ungating)

```
corpus/ ──build──▶ site/
                    ├─ hymns/<slug>/        SVG + MIDI + pre-PDF + metadata
                    ├─ indices/…            from EPIC-09 Indices
                    └─ app/                 component.wasm + UI
user flows: browse (indices) → hymn page (score SVG, playback, parts,
transpose client-side) → "add to my hymnal" → builder (compose via wasm,
indices live-update) → download PDF (render service) / share plan-YAML
```

The "share plan-YAML" detail is load-bearing: a custom hymnal is *a corpus
document* (EPIC-09 schema), so sharing one is sharing text — versionable,
diffable, mailable, like the domain itself.

---

## Work Items (indicative until ungated)

### Phase 0 — Ungate

- [ ] **0a.** Confirm 05/06/09/10 shipped; revisit this EPIC top to bottom
      against the real boundary; flip 🔒 rows to Planned; make the playback
      and stack decisions with a one-paragraph rationale each.

### Phase 1 — Static corpus site

- [ ] **1a.** Site generator over the corpus (SVG/MIDI/PDF per hymn via
      hymn-render; pages from summaries; indices as navigation).

### Phase 2 — Alive in the browser

- [ ] **2a.** Component integration (jco path from EPIC-10); client-side
      transpose + part views against pre-rendered fallbacks.
- [ ] **2b.** Playback per the 0a decision; practice-mode part mixing.

### Phase 3 — The builder & the pilot

- [ ] **3a.** Custom hymnal builder (compose in browser, plan-YAML
      share/download, PDF service for custom books).
- [ ] **3b.** **christmassongbook.net pilot**: the Christmas corpus
      published; a short "then and now" page telling the Beatnik story —
      the project's public thesis statement.

---

## Test Plan (indicative)

- Golden-driven: hymn pages' SVG/MIDI artifacts hash-pinned to corpus +
  toolchain versions (same regime as EPIC-05/06, applied to the site build).
- The no-kernel-logic-in-JS constraint spot-checked in review; the compose
  flow tested against EPIC-09's index expectations through the component.

## Key Files

| File | Role |
|---|---|
| `hymn-web/` (new repo or workspace dir — 0a decides) | generator + app |
| `corpus/hymnals/christmas-songbook.yaml` | the pilot's plan document |
| `docs/BOUNDARY.md` (EPIC-10) | the app's only API doc |

## Reuse (do NOT recreate)

- Everything. That is this EPIC's defining constraint: the web layer adds
  *presentation only*. Indices from EPIC-09, scores from 05/06, logic
  through 10, corpus from 04/07.

## Compatibility

- **Preserves** all crates and the corpus. **Adds** delivery. **Breaks**
  nothing — and if it ever dies like Beatnik did, it breaks nothing behind
  it either.

## Dependencies

- **Blocks:** nothing (leaf).
- **Built on:** EPIC-04–10; EPIC-07's Christmas corpus for the pilot.
- **Related:** christmassongbook.net (the ancestor; Wayback details to
  enrich the pilot's "then and now" page — see EPIC-00 2a).

## Verification (indicative)

```bash
# site build reproducible from a clean corpus checkout
hymn-web build corpus/ site/ && hymn-web build corpus/ site2/ && diff -r site/ site2/
# component is the only logic path: the bundle contains no kernel re-implementation
# pilot: every carol page has score, playback, parts, working PDF
```

Exit criteria (to be firmed at ungating):

1. The Christmas corpus browsable, audible, and printable with no plugin.
2. A visitor can build, share, and print a custom hymnal.
3. Deleting `hymn-web/` entirely would lose zero domain data or logic —
   verified by the fact that everything it serves regenerates from
   `corpus/` + the crates.
