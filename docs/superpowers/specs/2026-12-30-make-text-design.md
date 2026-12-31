# `make text <hymn>`: print a hymn's words

Status: approved 30 December 2026.

**Intent.** Read the words of one hymn in the terminal, nicely laid out:
`make text the-first-nowell`.

**Behavior.**
- The name is a file name in `corpus/texts/`, without `.yaml`.
- Title in capitals (the incipit when there is no title), then the credits.
- Numbered stanzas. Syllable breaks are joined; real hyphens stay.
- The refrain prints once, indented, after stanza 1.
- The sources print last.
- A wrong or missing name gives an error and the list of good names.

**Non-goals.** No files written, no music, no wrapping, no change to the corpus.

**Constraints.** The kernel stays pure (no I/O). No free functions. Unit tests
live in the file they test.

**Approaches.**
1. *Rust (picked).* A pure layout in `hymn-kernel`, a small example program in
   `hymn-render` that reads the file, and a `make` target. It reuses the codec
   and `Line::text`.
2. *A script.* Shorter, but it must copy the codec's hyphen rules, and the copy
   can drift.

**Left to the builder.** Names of types, and how `make` takes a bare name.
