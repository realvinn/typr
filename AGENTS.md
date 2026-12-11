# typr

A tiny, zero-dependency Rust typing test that renders inline in the terminal (10s/30s/60s and 25/50/100-word modes),
or full screen with `-g` / `typr-g`, with a line+area per-second chart and a TSV results log with averages.
Monkeytype-style: sentences or words, punctuation/numbers, tab/shift-tab/esc-menu keys, 15 themes, saved settings.

- Owner: realvinn (personal, confirmed 2026-12-04) · Host: GitHub realvinn/typr (public) · Also used for: none
- Type: CLI tool
- Stage: alpha. The version lives in `Cargo.toml`.
- Global rules: the owner's ai-dev-standard rules (loaded automatically when present). This file only adds repo-specific rules.

## Commands
- cargo isn't on the non-interactive PATH here: prefix with `export PATH="$HOME/.cargo/bin:$PATH"`.
- Install: `cargo build --release && install -m 755 target/release/typr ~/.local/bin/typr` (`~/.local/bin/typr-g` is a symlink to it)
- Dev: `cargo run -- 10` (needs a real TTY)
- Test: `cargo test`
- Typecheck and lint: `cargo clippy --all-targets -- -D warnings && cargo fmt --check`
- Build: `cargo build --release`
- See it: `python3 scripts/look_term.py target/release/typr /tmp/typr-look [--size 80x24] [--mode 25w] [--full] [--quit-mid]
  [--scenario basic|menu] [--args "-p -n"] [--no-truecolor]` drives the binary in a pty, emulates the terminal (alt screen,
  braille, 24-bit/256 colour), writes PNG/text snapshots, and flags background colours, auto-wrap, and (inline only)
  alt-screen, absolute moves, and clear-screen. It uses temp XDG data/config dirs, never the real ones.

## Map
- `src/main.rs`: CLI args, `App` state machine (Test → Result ⇄ Log, plus the menu overlay), key parsing, event loop
- `src/typing.rs`: the test model, scoring definitions (wpm, raw, acc, consistency), word wrapping
- `src/text.rs`: seeded text generator: sentences/words, punctuation, numbers (same seed + options = same text)
- `src/palette.rs`: command menu items and actions; `src/config.rs`: `$XDG_CONFIG_HOME/typr/config` (key = value)
- `src/theme.rs`: the 15 themes and their SGR tables (Style order), truecolor detection, 256-colour fallback
- `src/ui.rs`: drawing every view (inline and full-screen layouts), the menu, big digits, the braille chart, the log
- `src/screen.rs`: frame buffer with three kinds (Inline, Full, Print); width clipping, margins, theme SGR, wrapping
- `src/term.rs`: raw mode, size, poll, read, and write via libc FFI (no crates)
- `src/history.rs`: TSV log at `$XDG_DATA_HOME/typr/history.tsv`, stats per group (mode + punctuation/numbers tags)
- `src/words.txt`, `src/sentences.txt`: embedded word list (lowercase) and original sentences (ASCII, `, . ? !` only)

## Rules and boundaries
- Inline mode (the default): never use the alternate screen, absolute cursor positioning, or clear-screen. The user
  asked for it to feel like part of the terminal. Full screen exists only behind `-g` / `typr-g`.
- Never paint background colours, in either mode. `look_term.py` checks all of these.
- The default `terminal` theme uses only the 16-colour ANSI palette (foreground only), so the user's theme applies.
  Named themes may use 24-bit/256 foreground colours. `theme::has_background` tests enforce no backgrounds.
- History lines must stay backwards compatible: add columns only at the end, and keep them optional when parsing.
- Keep it dependency-free unless there's a strong reason.
- No busy loops: block in `term::wait`, and wake at most once per second during a test.

## Gotchas
- In raw mode Ctrl-C arrives as byte 0x03, and `\n` doesn't return the carriage. Always write `\r\n`.
- `panic = "abort"` in release means Drop won't run. The panic hook in `run()` restores the terminal.
- Reads can split UTF-8 characters and escape sequences. Lone Esc gets a 25 ms wait to tell it apart from an arrow key.
- Keys are ignored for 0.5 s after a test ends (`GRACE`), so scripted tests must wait before pressing `l`/`tab`.
- Esc no longer quits (it opens the menu). Scripts quit with ctrl-c (`\x03`).
- `gen` is a reserved word in edition 2024; the text generator field is `Test.text`.
- A theme's "plain" style isn't the terminal default, so `Screen` emits `\x1b[0m` at every line and frame end.
- In full screen, never write a newline on the last row (it scrolls the alt screen). `Screen` clips at `rows`.
- Braille chart: cells the line passes through are drawn bright with their shading included, so there's no gap
  between the line and the area.

## Release
Follows the ai-dev-standard versioning rules.
Exceptions: none
