# Changelog

All notable changes to this project are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning: SemVer with Greek stages
(alpha → beta → gamma → stable), see the ai-dev-standard versioning rules.

## [Unreleased]

### Added
- Inline terminal typing test: 10s/30s/60s timed and 25/50/100-word modes, plus custom values (`typr 15`, `typr 40w`).
- Results: wpm, accuracy, raw wpm, time, char breakdown, per-second bar chart with mistakes marked.
- History log at `$XDG_DATA_HOME/typr/history.tsv`, per-mode avg/best/last-10/trend on results, in-app log (`l`), and `typr stats`.
- Full-screen mode: `typr -g` (or a `typr-g` symlink). Centred layout, big wpm/accuracy digits, taller chart, and a
  one-line summary printed after exit.
- Results chart drawn as a braille line with a shaded area under it (was bars).
- `--seed` for repeatable words; `scripts/look_term.py` pty + emulator snapshot check.
- Real sentences as the default text (170 original ones); `--words` for random common words.
- Punctuation (`-p`) and numbers (`-n`) toggles; results with them are logged with a tag and averaged separately.
- Monkeytype-style keys: `tab` restart, `shift-tab` repeat the same text, `esc`/`ctrl-p` command menu, `ctrl-c` quit.
- Command menu with filtering: mode, text, punctuation, numbers, theme, repeat, new test, log, quit.
- 15 colour themes with live preview (`--theme`, `typr themes`); foreground colours only, 24-bit with 256-colour fallback.
- Settings saved to `$XDG_CONFIG_HOME/typr/config` when changed in the menu.
- Results: consistency score and the list of mistyped words.
- History log gains optional `consistency` and `tags` columns (older lines still load).
### Changed
- `esc` opens the menu instead of quitting; number keys no longer switch mode (they're text in numbers mode).
- Narrow terminals wrap result lines and use short key hints instead of cutting them off.
### Fixed
### Removed
### Security
