# SPEC: typr (v1, 2026-12-01)

**Owner:** realvinn (assumed) · **Host:** gitea (no remote yet) · **Status:** building

## Goal
A fun, very fast typing test you run from the terminal that feels like part of it. It draws inline under the
prompt, uses the terminal's own colours, and never takes over or whitens the screen. You get wpm, a simple graph
of the run, and a log of past results with averages.

## Users and main flows
1. You run `typr 30`, types, and sees wpm, accuracy, and a per-second chart, plus how the run compares to your average.
2. You run `typr stats` to see averages, best, and trend per mode, and the most recent results.

## Scope
- In: timed modes (10/30/60 s, or any seconds) and word modes (25/50/100, or any count); restart and mode switching;
  results with a chart; a TSV history with per-mode avg/best/last-10/trend; `typr stats`.
- **Out (non-goals):** punctuation/numbers/quotes modes, other languages, online leaderboards, config files, fullscreen UI.

## Done when
- [x] A test runs inline with no alternate screen, background colours, clear-screen, or wrapping (checked by `scripts/look_term.py`)
- [x] Results show wpm/acc/raw/time, a per-second chart with mistakes marked, and avg/best/trend for that mode
- [x] Finished tests append to the history file; `typr stats` prints per-mode averages and recent results
- [x] Tests cover scoring, wrapping, backspace rules, key handling, input parsing, and history parsing/stats; `cargo test`

## Constraints
Rust, no crates. macOS first (Linux constants included). It must restore the terminal on every exit path.

## Open questions
- Owner/host for the repo (realvinn on Gitea assumed) before the first commit.
