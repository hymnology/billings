# Hear the hymn on its review page

**Status:** approved by Christoph, 2026-12-26 (approach A).

**Why.** Wrong notes are easier to hear than to see. In carols I, III, IV, VII
and X the errors were only in the lower voices, where a full chord hides them.

**What.** Each review page gets a player: Play, Stop, a switch for each voice,
and a slow or normal speed. It plays the music of the file under review, once
through. It is there for drafts (`hymn-ingest run`) and for hymns that are in
`corpus/` already (`hymn-ingest review`, new).

**Not included.** Later verses, repeats, a choir sound, sound files to keep, and
the web hymnal's playback (EPIC-11).

## Approaches

- **A. A small player in the page (chosen).** Web Audio, no libraries, nothing
  to install, and voices switch while the music plays. The page now runs a script.
- **B. Sound files.** Could sound nicer. Needs a synthesizer, and a file for each
  voice.

A browser cannot play MIDI, and a page opened from disk may not fetch a file. So
the notes go into the page itself. They come straight from the `Arrangement`,
the same value that the drawing comes from, not from LilyPond's MIDI file.

## Decisions

- Ties are one long note. A tie into another pitch is an error in the file, so
  both notes sound.
- Fermatas are not held.
- Normal is 90 quarter notes a minute, as in the MIDI files. Slow is half.
- A change of speed while the music plays goes on from the same place.
- The player lives in `hymn-ingest`. The kernel does not change.
