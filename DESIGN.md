---
version: alpha
name: typr
description: A typing test that feels like part of your terminal. Quiet, quick, and a little satisfying.
colors:
  # Roles. The default `terminal` theme maps them to ANSI codes so the user's terminal theme picks the real colours;
  # the other themes (src/theme.rs) give each role a hex value: main, sub, text, error, good.
  background: "terminal default (never painted, in every theme)"
  text: "default fg: typed-correct letters, numbers"
  muted: "SGR 2 (dim): untyped words, labels, hints"
  accent: "SGR 33 (yellow): active mode, timer, wpm, chart line (bold), chart area (dim 2;33), newest sparkline point"
  error: "SGR 31 (red): wrong letters, × marks; SGR 2;31 for extra/missed letters"
  good: "SGR 32 (green): above-average delta"
typography:
  display: "bold + accent for the hero number (wpm, timer)"
  body: "terminal font"
spacing:
  indent: 2 columns
  rhythm: one blank line between groups
---

## Overview

**Direction:** "terminal-native". It reads like the output of a well-made CLI (think `git log --graph` or `btop`
minus the chrome), not like an app opened on top of the terminal.
**Signature element:** the per-second braille line chart, a bright line over a dim shaded area, with red `×`
mistakes on the axis. In full screen, wpm and accuracy also appear as big 3-row half-block digits.

## Rules

- Foreground colours only. The default theme uses the 16-colour palette, so it adapts to dark and light terminals.
  Named themes use 24-bit colour (falling back to the nearest xterm-256) and never set a background.
- Dim, not bright-black, for muted text (bright-black is invisible on Solarized Dark).
- The caret is the real terminal cursor, set to a steady bar while typing and restored on exit.
- Words wrap at min(width − 4, 72) columns and show three lines; the current line stays on the second line.
- The final results block stays in scrollback without key hints, like normal command output.
- Narrow terminals: the header drops the text source (keeps `+pn`), result and average pieces wrap between pieces
  instead of being cut, and hints switch to a short form that always keeps "^c quit".

## Command menu (esc / ctrl-p)

- Replaces the content block in place, same position and margin, so nothing else moves. Header and hints stay.
- Line 1: `› ` (accent bold) + breadcrumb (dim, e.g. `theme › `) + query, with the real caret on the query.
  Empty query shows a dim "type to search".
- Then a fixed-height list (9 rows inline, 12 full screen) so filtering never makes the block jump. The selected row
  gets an accent `▸` and bold label; the current setting gets an accent `•`. Values sit in a dim column on the right.
- Theme submenu previews live: the whole screen, menu included, redraws in the highlighted theme.

## Full screen (`typr -g`)

- Alternate screen, still no background colour. Header (mode bar) is centred on row 2, hints centred on the
  second-to-last row, and content is centred vertically in between.
- Words wrap at min(width − 8, 76) with a blank line between word lines. The block is centred, the text left-aligned.
- Results: big digits for wpm (accent) and accuracy (plain, small dim `%`), then raw/time/counts, a taller chart
  (up to 12 rows), and averages.
- On exit: back to the untouched shell plus one summary line of the last result.

## History

- 2026-12-01: first direction (terminal-native), with a bar chart.
- 2026-12-01: chart became a braille line + area; added the full-screen layout.
- 2026-12-01: themes (15, foreground-only), the command menu, a sentences/punctuation/numbers indicator in the header,
  consistency and mistyped words on results.
