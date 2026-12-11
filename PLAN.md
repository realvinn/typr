# Plan: typr

<!-- Agents: read before working, update after. "Keep going" / "next" means: do the top Backlog item fully. -->

**What it is:** a zero-dependency Rust typing test that renders inline in the terminal
**For:** anyone who wants a quick typing test in the terminal they already have open
**The one job:** take a quick 10s/30s/100-word test and see how it compares to past runs
**Stack:** Rust (no crates), `cargo build --release`, run `typr`

## Now

- v0.1.0-alpha.0 on `feat/typing-test` (not committed yet: owner/remote to confirm)

## Backlog (highest value first)

1. Practise mistyped words: a menu item that starts a test made only of the words you just got wrong
2. Pace caret: a dim ghost caret moving at your average (or best) speed for the mode
3. Quote mode: longer passages with an author, short/medium/long lengths
4. `typr stats --mode 30s` filter, and a weekly average line in the log
5. Custom modes from the menu (type a number: `45s`, `75w`) and a custom theme in the config file

## Done

- 2026-12-01 Sentences by default (170 original ones), words mode, punctuation and numbers; tab / shift-tab / esc
  menu keybinds; 15 themes with live preview; saved settings; consistency and mistyped words; grouped averages
  (feat/typing-test)
- 2026-12-01 Full-screen mode (`typr -g` / `typr-g`) with big result digits; line + area chart (feat/typing-test)
- 2026-12-01 Inline typing test, timed and word modes, results chart, history log + stats (feat/typing-test)

## Decisions

- 2026-12-01 No crates: raw mode via libc FFI keeps the binary ~420 KB and the build offline-friendly.
- 2026-12-01 The chart shows correct keystrokes per second (as wpm). First as bars, then (on request) as a braille line
  with a shaded area. Line cells include their shading so the line doesn't float above the area.
- 2026-12-01 Inline stays the default; full screen is opt-in via `-g`, because the user wants the inline one to stay.
- 2026-12-01 Esc opens the menu (monkeytype style) instead of quitting; ctrl-c quits from anywhere. Digits no longer
  switch mode, because numbers mode needs them as text. ←/→ still switch mode.
- 2026-12-01 Results with punctuation/numbers are logged with a tag and averaged separately (`30s+p`), since they're
  much slower and would drag the plain averages down. Old 10-column log lines still load.
- 2026-12-01 Settings save only when picked in the menu (or ←/→); CLI flags are for that run. Precedence:
  CLI > config > last result's mode > 30s.
- 2026-12-01 Sentences without punctuation are lowercased with marks stripped, so the punctuation toggle means the
  same thing in both text sources.
- 2026-12-01 Space no longer starts a new test from results, plus a 0.5 s key grace period, so leftover typing doesn't skip them.
