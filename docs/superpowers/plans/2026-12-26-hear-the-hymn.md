# Hear the Hymn Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Review pages play the music that they show, one voice at a time if wanted.

**Architecture:** `player.rs` turns an `Arrangement` into a piece of HTML with the
notes and a fixed script. `Review` puts it on draft pages and, new, on pages of
finished hymns.

**Tech Stack:** Rust, Web Audio, no new crates.

**Spec:** `docs/superpowers/specs/2026-12-26-hear-the-hymn-design.md`

## Global Constraints

- No free functions; unit tests in the file that they test.
- The kernel does not change. No new dependency.
- Christoph runs every state-changing git command.

## Review Focus

- A tie across a phrase end: one long note.
- A tie into another pitch or a rest: the notes stay apart.
- A hymn with fewer than four voices: only its own switches.
- A finished hymn that takes two pages: both pictures are there.
- Play pressed twice: the music does not sound double.

### Task 1: The player

**Files:** Create `crates/hymn-ingest/src/player.rs`, `player.js`; modify `lib.rs`, `review.rs`.

**Produces:** `Player::html(&Arrangement) -> String`

- [x] Test the notes: start, length and MIDI number for ties, rests and pickups.
- [x] Test the switches: one for each voice in the arrangement.
- [x] Implement, and put the player on draft pages above the first section.
- [x] Play a real page in a browser: sound, stop, switches, speed.

### Task 2: Pages of finished hymns

**Files:** Modify `score.rs`, `review.rs`, `main.rs`, `lib.rs`, `CHANGELOG.md`, EPIC-07.

**Produces:** `hymn-ingest review <manifest.yaml> [--work <folder>] [--corpus <folder>]`,
`Review::write_finished`

- [x] Test the page: scan pages, music pictures, player, name in the index.
- [x] Test the command line.
- [x] Implement, run it on the first hymnal, look at the ten carols.
- [x] Run `make ci` and `make no-free-fns`.
