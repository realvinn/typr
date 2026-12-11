# typr

A tiny typing test that lives inline in your terminal. It draws a few lines under your prompt and leaves your
scrollback and background alone. Nothing goes white.

```
  10s  30s  60s  ·  25w  50w  100w  ·  sentences

  12   87 wpm
  she ran the last mile faster than she ever had before we packed
  sandwiches and spent the day by the lake the baby laughed every

  tab restart · shift-tab repeat · esc menu · ctrl-c quit
```

You type real sentences by default, or random common words if you prefer. Punctuation and numbers can be switched
on. Keys work like monkeytype: `tab` restarts, `shift-tab` repeats the same text, and `esc` opens a command menu.
The menu holds every setting, including 15 colour themes that preview live as you move through them.

After each test you get:

- wpm, accuracy, raw speed, and consistency
- the words you mistyped
- a line-and-area chart of your speed each second, with mistakes marked
- your average, best, and trend for that mode

Every finished test is appended to a plain-text log.

Want more room? `typr -g` (or `typr-g`) runs full screen:

- the header is pinned to the top and the words are centred
- results show big numbers and a taller chart
- quitting brings your terminal back exactly as it was, plus a one-line summary of your last result

## Install

Needs Rust 1.85 or newer (`rustup update`) and a Unix terminal: macOS or Linux. On Windows, use it inside WSL.

```sh
cargo install --git https://github.com/realvinn/typr
```

That puts `typr` in `~/.cargo/bin`. For the full-screen shortcut, add a `typr-g` link next to it (optional):

```sh
ln -s ~/.cargo/bin/typr ~/.cargo/bin/typr-g
```

Or build from a clone:

```sh
git clone https://github.com/realvinn/typr && cd typr
cargo build --release
install -m 755 target/release/typr ~/.local/bin/typr   # or anywhere on your PATH
```

It's a single ~470 KB binary with no dependencies, not even crates.

## Use

```sh
typr                  # your saved mode (else the last one you finished, else 30s)
typr -g               # full screen (any other args work too: typr -g 100w)
typr 10               # 10-second test   (also 30s, 60, 15 ...)
typr 100w             # 100-word test    (also 25w, w50 ...)
typr -p -n            # with punctuation and numbers
typr --words          # random common words instead of sentences
typr --theme nord     # a theme for this run (pick one in the menu to keep it)
typr themes           # every theme, drawn in its own colours
typr stats            # averages per mode + last 20 results (typr stats 50 for more)
typr --seed 3         # the same text every time
```

| Key | Does |
| --- | --- |
| just type | the timer starts on your first letter |
| `tab` | restart with new text (on results: next test) |
| `shift-tab` | repeat the same text |
| `esc` / `ctrl-p` | command menu (below) |
| `←` `→` | previous / next mode |
| `⌫` / `ctrl-w`, `opt-⌫` | delete a letter / the whole word (you can go back into a word only if it has a mistake) |
| `ctrl-c` | quit, from anywhere; quitting mid-test leaves nothing behind |
| on results | `l` log · `q` quit (keys are ignored for 0.5 s so leftover typing doesn't skip the results) |

### The command menu

`esc` opens it. Start typing to filter, use `↑` `↓` (or `tab`, `ctrl-n`/`ctrl-p`) to move, `enter` to pick, and
`esc` or `⌫` to go back.

- **mode…**: 10s 30s 60s 25w 50w 100w
- **text…**: sentences or words
- **punctuation**, **numbers**: on/off
- **theme…**: terminal, mono, nord, dracula, gruvbox, catppuccin, rose pine, tokyo night, everforest, solarized,
  ember, matcha, ocean, sakura, paper. The highlighted theme is applied as you move. `esc` puts the old one back.
- **repeat test**, **new test**, **history log**, **quit**

Whatever you pick in the menu is saved to `~/.config/typr/config` (or `$XDG_CONFIG_HOME/typr/config`), a short
`key = value` file you can also edit by hand. Command-line flags apply to that run only.

## How it's scored

- **wpm**: characters of correctly typed words plus the space after each, ÷ 5, per minute. The word in progress
  counts while it's still a correct prefix.
- **raw**: every character keystroke (not backspaces) ÷ 5, per minute.
- **acc**: correct keystrokes ÷ all keystrokes. Mistakes you fixed still count.
- **consistency**: how steady your raw speed was from second to second (100% = perfectly even). Uses the same
  formula as monkeytype.
- **mistyped**: words you finished with a mistake in them, so you know what to practise.
- **chart**: correct keystrokes in each second, as wpm, drawn as a braille line with the area under it shaded.
  A red `×` on the axis marks seconds with a mistake.

Results with punctuation or numbers are slower, so they're averaged separately. They show as `30s+p`, `30s+n`,
or `30s+pn`.

## History

`$XDG_DATA_HOME/typr/history.tsv`, by default `~/.local/share/typr/history.tsv`. One tab-separated line per
finished test:

```
ts  mode  wpm  raw  acc  secs  correct  wrong  extra  missed  consistency  tags
```

Older lines without the last two columns still load. Abandoned tests aren't logged. Delete the file to reset.

## Why it looks native

- Inline mode (default) never uses the alternate screen. Full screen (`-g`) uses it, so your shell comes back untouched.
- No theme ever paints a background, only text colours.
  - The default `terminal` theme uses your terminal's own 16 colours, so your theme decides how it looks.
  - The others use 24-bit colour, or the nearest 256-colour match when the terminal can't show 24-bit.
  - `paper` is for light terminals.
- Inline, it redraws its block with relative cursor moves only: no absolute positioning, no clear-screen. Each line
  is clipped to the terminal width, so nothing wraps. On narrow terminals, the results and hints break into
  shorter lines instead.
- It sleeps in `poll()` with no busy loop: one wake-up per key and one per second during a test. Each frame
  goes out as a single `write`, wrapped in synchronized-output markers where the terminal supports them.

## Develop

```sh
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
python3 scripts/look_term.py target/release/typr /tmp/typr-look                 # pty + emulator: PNG snapshots + checks
python3 scripts/look_term.py target/release/typr /tmp/typr-look --scenario menu # menu, theme preview, punctuation
python3 scripts/look_term.py target/release/typr /tmp/typr-look --mode 30 --full --size 100x32
python3 scripts/look_term.py target/release/typr /tmp/typr-look --size 44x20 --args "-p -n" --no-truecolor
```

The script uses temporary data and config folders, so it never touches your real history or settings.

## License

MIT. See [LICENSE](LICENSE).
