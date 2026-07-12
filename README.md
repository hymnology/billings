# Billings

A **domain kernel** for hymns and other choral music.

Hymn manages the repertoire itself — hymn **texts**, named **tunes**, their
**arrangements**, the many-to-many **pairings** between texts and tunes, and
the **hymnals** composed from them — as pure, delivery-agnostic Rust. Around
that kernel, adapters do the worldly work: a YAML corpus format, a LilyPond
transformation to PDF/SVG/MIDI, scanning and importing public-domain hymnals,
database indexing, and custom hymnals on the web.

## Heritage

This project descends from **[christmassongbook.net](https://web.archive.org/web/20040102032257/http://christmassongbook.net/)** (late 1990s), which
presented Christmas carols with in-browser playback via the
[Beatnik plugin](https://en.wikipedia.org/wiki/Beatnik_(company)).
Beatnik is dead; the carols are not. The founding constraint of Hymn is that
the domain must outlive every delivery mechanism it is ever presented
through — which is exactly what a pure kernel with a narrow boundary buys.

## Layout

| Path | What |
|---|---|
| `crates/hymn-kernel/` | the pure kernel — types and total functions, `default = []` |
| `docs/` | the EPIC series — see `docs/ROADMAP.md` for the build order |
| `crates/hymn-kernel/clippy.toml` | kernel-scoped purity lints (no fs/net/env/process) |
| `deny.toml` | banned crates in the kernel's default graph |
| `.github/workflows/kernel-purity.yml` | CI: the testable definition of "kernel" |
| `.claude/skills/` | the `domain-kernel` and `epic` skills that govern this repo |

## Status

Greenfield. The workspace scaffold and the EPIC series (EPIC-00 … EPIC-12)
exist; implementation begins with `docs/EPIC-01_Hymn_Text_Domain.md`.

## Verification

```bash
cargo check --no-default-features --lib   # the pure kernel compiles
cargo clippy --all-targets -- -D warnings # purity lints hold
cargo deny check bans                     # no banned crate in the graph
```

## License

Licensed under either of

* Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <http://www.apache.org/licenses/LICENSE-2.0>)
* MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.

## Resources

* [klank.dev](https://github.com/k4m4/https://github.com/k4m4/klank.dev)
  * [Silent night in lilypond & klank.dev](https://github.com/mikesol/silent-night.git)
* [Free Sacred Sheet Music](http://sacredsheetmusic.org/)
* [hymnary.org](https://hymnary.org/)
* [hymnwiki.org](https://www.hymnwiki.org/Main_Page)
