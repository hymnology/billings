# Technical Debt

> Maintained by the `/backlog` skill. Items tagged 🤖 were proposed by automated
> review — review and edit them; they are suggestions, not facts.

## Status

**No tracked debt.** As of 2026-07-13 the codebase is scaffold-only: a single
`crates/hymn-kernel/src/lib.rs` whose module map is entirely commented out
(modules land with their EPICs). There are no `TODO`/`FIXME`/`HACK`/`XXX`
markers in source, and nothing to review — the "test" of the current state is
the `kernel-purity` CI workflow, not domain assertions.

The first-time **deep automated review** that `/backlog` normally runs on
creation is therefore **deferred** until EPIC-01 (Hymn Text) lands the first
real domain code. Re-run `/backlog` after EPIC-01 to seed this doc with a proper
review pass against the project's house rules (purity, `#![forbid(unsafe_code)]`,
`missing_docs`, no `unwrap` in kernel code).

## Tracked debt
<!-- Human-authored and code-comment-sourced items. -->

_(none yet)_

## 🤖 Automated review findings
<!-- Machine-proposed. Promote good ones up to "Tracked debt", delete the rest. -->

_(none yet — deep review deferred until there is code to review)_
