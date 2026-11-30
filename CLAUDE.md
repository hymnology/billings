# billings — project conventions

Rust workspace: `crates/hymn-kernel` (pure domain kernel), `crates/hymn-render` (render adapter).

## Conventions

- **Unit tests live in the file they test.** Put `#[cfg(test)] mod tests` in the
  same `.rs` file as the code under test; name tests after the full module path
  of the element under test. Only tests tied to no single file (e.g. corpus
  round-trips, cross-crate integration) belong in a crate's `tests/` dir.
- **Hand me the commit commands.** Whenever you change files, end your reply
  with the exact git commands for me to run: a `git add` naming each changed
  file (never `git add -A` / `.`), then a `git commit -m "..."` with a concise
  message describing the change. Put them in one copy-pasteable `bash` block.
  Do not run them yourself; commit/push stays with me. If the changes cover
  unrelated concerns, give one add/commit pair per concern.
- **No free functions.** Every associated ("static") function must hang off a
  specific type — a `struct`, `enum`, or trait `impl` — never a bare top-level
  `pub fn`. Prefer `Type::method` / `impl` blocks over module-level functions.
