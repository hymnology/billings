# EPIC-06: Render Adapter — hymn-render (REND)

## Context

EPIC-05 ends at a `LilySource` string. Someone has to write it to disk, run
the `lilypond` binary, and collect PDF/SVG/PNG/MIDI — filesystem, process
spawning, temp dirs, exit codes. That someone is `crates/hymn-render`: the
first **deliberately impure** crate in the workspace, and the proof that the
gate placement in EPIC-00 works (kernel-scoped `clippy.toml` binds the
kernel; this crate uses `std::process::Command` and `std::path` freely and
lints clean).

This adapter is *thin by design*: no music logic, no source rewriting. If a
rendering need requires touching the notes, that's an EPIC-05 change.

Not in scope: web serving of rendered artifacts (EPIC-11), batch corpus
rendering orchestration beyond a simple API (callers own their loops),
audio synthesis beyond LilyPond's own MIDI (EPIC-11 decides web playback).

---

## Status

| Component | Status |
|---|---|
| Crate scaffold + workspace membership | Planned |
| Binary discovery & version check | Planned |
| Single-render API (source → artifacts) | Planned |
| Output formats: PDF, SVG, PNG, MIDI | Planned |
| Content-hash caching | Planned |
| Error taxonomy (compile failures surfaced usefully) | Planned |
| Integration test suite (gated on lilypond presence) | Planned |

---

## Goals

- **One call, all artifacts**: `render(&LilySource, &RenderRequest) ->
  Result<Rendered, RenderError>` producing the requested formats in a caller
  -chosen directory.
- **Honest version handling**: detect the installed LilyPond, verify it
  satisfies the kernel's pinned `\version`, refuse clearly otherwise.
- **Reproducible-ish**: content-hash caching keyed on (source, options,
  lilypond version) — EPIC-05's determinism makes the key sound.
- **Failures are data**: LilyPond stderr parsed into located diagnostics
  (file:line:col) so corpus CI can report *which hymn, which measure*.

## Scope

- Formats v1: `pdf`, `svg`, `png` (via `-dbackend`/`--formats`), `midi`
  (via the `\midi` block — the adapter only collects it).
- Runs are sandboxed to a per-render temp dir; nothing writes outside the
  caller's output dir. `-dno-point-and-click` by default (no `file://` URLs
  baked into SVGs).
- Cache is an on-disk directory the caller supplies; eviction is the
  caller's problem (v1).
- No async runtime: `std::process` is sufficient for v1; parallel corpus
  renders use threads in the caller. (`tokio` stays banned workspace-wide.)

---

## Design

### Crate & gate ripple

`crates/hymn-render/Cargo.toml` (new workspace member):

```toml
[dependencies]
hymn-kernel = { path = "../hymn-kernel" }   # pure types in, no features
```

`deny.toml` note: this crate needs **no** banned crate in v1 (no tokio, no
reqwest, no rusqlite) — the bans stay untouched. If a future need arises,
scope with `wrappers`, per EPIC-00.

### API

`crates/hymn-render/src/lib.rs` (new):

```rust
pub struct Lilypond { /* resolved binary + version */ }
impl Lilypond {
    pub fn discover() -> Result<Self, DiscoverError>;        // PATH probe
    pub fn at(path: impl AsRef<Path>) -> Result<Self, DiscoverError>;
    pub fn version(&self) -> &LilyVersionFound;
}

pub struct RenderRequest {
    pub formats: Formats,            // bitflags: PDF | SVG | PNG | MIDI
    pub out_dir: PathBuf,
    pub basename: String,            // artifacts named <basename>.<ext>
    pub cache: Option<PathBuf>,
    pub resolution_dpi: Option<u16>, // png only
}

pub struct Rendered { pub artifacts: Vec<Artifact> }  // path + format + hash
pub enum RenderError {
    VersionMismatch { pinned: String, found: String },
    Compile { diagnostics: Vec<Diagnostic>, raw_stderr: String },
    Io(std::io::Error),
}

impl Lilypond {
    pub fn render(&self, src: &hymn_kernel::engrave::LilySource,
                  req: &RenderRequest) -> Result<Rendered, RenderError>;
}
```

Rationale: `Lilypond` as a value (not a global) keeps discovery explicit and
testable; `RenderRequest` mirrors `EngraveOptions`' shape so the two compose
into EPIC-11's one-call pipeline without a config soup in between.

### Diagnostics

`stderr` parsing targets LilyPond's `file.ly:line:col: error:` format into
`Diagnostic { line, col, message, severity }`. Best-effort: unparsed lines
stay in `raw_stderr`. Never swallow output.

---

## Work Items

### Phase 0 — Scaffold

- [ ] **0a.** Crate, workspace membership (`Cargo.toml:3` members list),
      CI: install lilypond in a new `render-integration` job (separate from
      `kernel-purity` — the kernel jobs must not grow a lilypond dep).

### Phase 1 — Discovery & single render

- [ ] **1a.** `discover()`/`at()`/version parse. Tests: version-string
      parsing (pure, always runs); discovery (integration, skipped without
      binary — skip *loudly* with a named reason).
- [ ] **1b.** `render()` PDF-only happy path against an EPIC-05 golden.
      Integration test: artifact exists, non-empty, hash stable across two
      runs.

### Phase 2 — Formats, cache, failures

- [ ] **2a.** SVG/PNG/MIDI collection; `Formats` bitflags. Integration:
      midi golden (from the `opts.midi` variant) yields a `.midi` artifact.
- [ ] **2b.** Content-hash cache (key: blake3-or-similar of source + options
      + version — pick a small hasher crate; it enters *this* crate's graph
      only). Test: second render is a cache hit (mtime untouched).
- [ ] **2c.** `Compile` diagnostics from a deliberately broken source. Test:
      line/col extracted; raw stderr preserved.

### Phase 3 — Corpus proof

- [ ] **3a.** `examples/render_corpus.rs`: engrave + render every seed-corpus
      hymn (EPIC-04) to PDF+SVG+MIDI. CI (render-integration job) runs it —
      **this closes EPIC-05's "goldens actually compile" exit criterion**;
      flip that row in EPIC-05's Status table when green.

---

## Test Plan

- Pure unit tests (version parse, cache key, diagnostic parse) run always.
- Integration tests behind binary detection — skipped-with-reason, never
  silently green.
- The corpus render example as the standing end-to-end proof.

## Key Files

| File | Role |
|---|---|
| `crates/hymn-render/src/lib.rs` | Lilypond, RenderRequest, render |
| `crates/hymn-render/src/diag.rs` | stderr → Diagnostics |
| `crates/hymn-render/examples/render_corpus.rs` | end-to-end proof |
| `.github/workflows/kernel-purity.yml` | + `render-integration` job |

## Reuse (do NOT recreate)

- `LilySource` and its determinism guarantee (EPIC-05) — the cache key's
  soundness rests on it; do not "normalize" source here.
- EPIC-05 goldens as integration inputs.

## Compatibility

- **Preserves** hymn-kernel untouched (consumes its public API only).
  **Adds** the first adapter crate. **Breaks** nothing.

## Dependencies

- **Blocks:** EPIC-11; EPIC-07's review loop (renders candidates for eyes).
- **Built on:** EPIC-05; EPIC-00's gate placement.
- **Related:** EPIC-08 (rendered-artifact paths are *not* stored — DB stores
  domain data; artifacts re-render from it).

## Verification

```bash
cargo test -p hymn-render                      # pure tests
lilypond --version && cargo test -p hymn-render -- --ignored  # integration
cargo run -p hymn-render --example render_corpus
cargo clippy --all-targets -- -D warnings      # adapter lints clean sans allows
```

Exit criteria:

1. Every seed-corpus hymn renders to PDF, SVG, and MIDI in CI.
2. Kernel purity jobs unchanged and green (no lilypond in kernel CI).
3. A broken source yields located diagnostics, not a shrug.
