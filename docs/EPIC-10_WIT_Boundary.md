# EPIC-10: WIT Boundary & WASM Component (WIT)

## Context

The kernel's surface is now real: pair/validate/part (EPIC-03), engrave
(EPIC-05), compose + indices (EPIC-09), codec (EPIC-04). This EPIC states
that surface as a **WIT world** and builds `crates/hymn-component` — the
kernel compiled as a WebAssembly component any language can drive: the
EPIC-11 web app from JavaScript, a future mobile app, a Python notebook
over the corpus.

Two things make this more than packaging:

1. **The contract becomes the artifact.** Once `hymn.wit` exists, other
   stacks depend on *it*, not on Rust types.
2. **Purity becomes structural.** The world imports nothing; a component
   with no imports *cannot* do I/O — the runtime enforces what EPIC-00's
   lints only check.

Not in scope: shipping the JS host app (EPIC-11 — this EPIC delivers the
component + a smoke-test host), WASI anything (no imports means none),
threading (component model limitation accepted).

---

## Status

| Component | Status |
|---|---|
| Boundary strategy decision (codec-string transport) | Planned (design below) |
| `wit/hymn.wit` world | Planned |
| Binding validation (componentize-py resolve) | Planned |
| `hymn-component` guest crate | Planned |
| JS host smoke test (jco) | Planned |
| Contract versioning policy | Planned |

---

## Goals

- **One `.wit` file** describing everything a hymnal application needs:
  parse/emit corpus documents, scan/pair/validate, engrave, transpose,
  part-extract, compose hymnals with indices.
- **A no-import world**, so the component is sandbox-pure by construction.
- **Proven from two languages**: Rust guest, JS host (jco) in CI; Python
  binding-resolution as contract validation.

## Scope

**Boundary strategy — the deliberate v1 choice:** aggregates cross the
boundary as **YAML documents** (EPIC-04's codec is the transport), while
*operations, options, errors, and summaries* are typed WIT records/variants.

Rationale: mirroring every aggregate as deep WIT records (stanzas of lines
of syllables; phrases of events) would create a second, hand-maintained
type system that drifts from the kernel. The codec already defines a
canonical, versioned, tested wire form — reuse it. Typed records are
reserved for what hosts actually branch on: violation lists, index rows,
summaries, errors. Cost accepted: hosts parse YAML for full aggregates;
summaries keep hot paths (browsing) YAML-free. Revisit recorded as an
explicit future decision point if profiling says otherwise.

---

## Design

### `wit/hymn.wit` sketch

```wit
package folkengine:hymn@0.1.0;

world hymn-kernel {
  // no imports — purity is structural

  export codec: interface {
    variant doc-kind { text, tune, arrangement, pairing, hymnal-plan }
    record location { line: u32, col: u32 }
    variant codec-error { parse(tuple<string, option<location>>), invalid(string) }
    parse-check: func(kind: doc-kind, yaml: string) -> result<_, codec-error>;
    canonicalize: func(kind: doc-kind, yaml: string) -> result<string, codec-error>;
  }

  export hymn: interface {
    record text-summary { id: string, incipit: string, meter: string, /* … */ }
    record tune-summary { id: string, name: string, capacity: list<u8>, /* … */ }
    variant violation { /* mirrors EPIC-03 taxonomy */ }
    variant pair-error { /* mirrors EPIC-03 */ }

    scan-text: func(text-yaml: string) -> result<list<violation>, codec-error>;
    pair: func(text-yaml: string, tune-yaml: string, arr-yaml: string,
               force-reason: option<string>) -> result<string /* hymn-yaml */, pair-error>;
    validate: func(hymn-yaml: string) -> result<list<violation>, codec-error>;
    transpose: func(arr-yaml: string, generic: s8, chroma: s8)
               -> result<string, codec-error>;
    part: func(hymn-yaml: string, voice: voice) -> result<string, pair-error>;
  }

  export engrave: interface {
    record engrave-options { /* mirrors EPIC-05 options, WIT-flattened */ }
    engrave: func(hymn-yaml: string, opts: engrave-options)
             -> result<string /* .ly source */, codec-error>;
    engrave-book: func(plan-yaml: string, hymns-yaml: list<string>,
                       opts: book-options) -> result<string, compose-error>;
  }

  export hymnal: interface {
    record index-row { sort-key: string, display: string, number: u16 }
    record indices { first-line: list<index-row>, tune-name: list<index-row>,
                     metrical: list<metrical-row>, /* … */ }
    variant compose-error { /* mirrors EPIC-09 */ }
    compose: func(plan-yaml: string, hymns-yaml: list<string>)
             -> result<tuple<string /* hymnal-yaml */, indices>, compose-error>;
  }
}
```

(Mapping pitfalls per the skill's `references/wit-boundary.md`: `usize→u32`,
enum-with-payload→`variant`, errors as `result`; validated at 1a before any
guest code.)

### Guest crate

`crates/hymn-component/`: `cargo component build` over thin glue —
each export is codec-in → kernel call → codec-out. **No logic in the
glue**; if glue wants an `if`, the kernel is missing a function.
`hymn-kernel` enters with `features = ["codec-yaml"]` — the component is a
*featured* build of the kernel, another reason codec purity mattered.

### Hosts & CI

- **Validation without toolchain pain**: `componentize-py -d wit -w
  hymn-kernel bindings out/` in CI — if bindings resolve, the contract is
  well-formed (the skill's cheap-validation trick).
- **JS smoke host**: `jco transpile` + a node test that parses a seed-corpus
  hymn, transposes it, engraves it, and string-compares against the EPIC-05
  golden. Same golden, third language — the contract proven end to end.
- New CI job `component`: build guest, transpile, run smoke host. Kernel
  purity jobs untouched.

### Versioning

The package version (`@0.1.0`) is the contract version; additive exports =
minor bump, any signature change = major. The `.wit` file is reviewed like
a public API because it *is* one — the honesty rule applied to interfaces.

---

## Work Items

### Phase 0 — Contract

- [ ] **0a.** Write `wit/hymn.wit` in full; document the codec-string
      decision inline.
- [ ] **0b.** CI binding-resolution check (componentize-py). Green before
      any Rust.

### Phase 1 — Guest

- [ ] **1a.** `hymn-component` crate; codec + hymn interfaces implemented as
      glue; `cargo component build` in CI.
- [ ] **1b.** engrave + hymnal interfaces. Guest complete.

### Phase 2 — Host proof

- [ ] **2a.** jco transpile + node smoke test (parse → pair → transpose →
      engrave → golden compare; compose seed booklet → indices row-count
      assertions).
- [ ] **2b.** Contract doc `docs/BOUNDARY.md`: how to consume the component
      from JS/Python; versioning policy; the string-transport rationale for
      future selves.

---

## Test Plan

- Binding resolution as contract well-formedness (CI, cheap, early).
- The cross-language golden test — the same `.ly` bytes from Rust-native
  and JS-hosted paths — pins semantic identity across the boundary.
- Component size tracked (report, not gate) — glue-only discipline keeps it
  honest.

## Key Files

| File | Role |
|---|---|
| `wit/hymn.wit` | THE contract |
| `crates/hymn-component/src/lib.rs` | glue-only guest |
| `hosts/js-smoke/` | jco host test |
| `docs/BOUNDARY.md` | consumer guide + versioning policy |

## Reuse (do NOT recreate)

- EPIC-04 codec as the transport — no second wire format.
- `assets/trick-taking.wit` + `references/wit-boundary.md` from the
  domain-kernel skill — worked example and pitfall list.
- EPIC-05 goldens as cross-language oracles.

## Compatibility

- **Preserves** every Rust API. **Adds** the contract + component.
  **Breaks** nothing — but *freezes* things for the first time: from here,
  kernel surface changes are contract changes.

## Dependencies

- **Blocks:** EPIC-11.
- **Built on:** EPIC-03, EPIC-04, EPIC-05, EPIC-09.
- **Related:** the component-model ecosystem's maturation (jco,
  cargo-component versions pinned in CI).

## Verification

```bash
componentize-py -d wit -w hymn-kernel bindings /tmp/b   # contract resolves
cargo component build -p hymn-component --release
(cd hosts/js-smoke && npm test)                          # cross-language golden
cargo check --no-default-features --lib                  # kernel gates untouched
```

Exit criteria:

1. Contract resolves; guest builds; JS smoke host reproduces the EPIC-05
   golden byte-for-byte.
2. The component world imports nothing (inspected in CI via `wasm-tools
   component wit` on the built artifact).
3. `docs/BOUNDARY.md` suffices for a JS developer who has never read the
   Rust.
