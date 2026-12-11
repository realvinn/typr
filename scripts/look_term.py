#!/usr/bin/env python3
"""Drive typr through a real pty, emulate the terminal, and save PNG snapshots.

Checks the things that matter:
  - inline: shell lines above the app are never touched; no alternate screen, absolute moves or clear-screen
  - full (-g): everything happens on the alternate screen and the shell comes back untouched
  - both: no background colours (24-bit and 256-colour codes are parsed properly), no auto-wrap

Scenarios:
  basic  type a test to the end, open the log, quit (default)
  menu   esc menu → theme submenu → live preview → esc reverts → pick nord → punctuation on → finish a test

Runs with its own temp XDG_DATA_HOME and XDG_CONFIG_HOME, so your real history and settings are never touched.

usage: python3 scripts/look_term.py <typr-binary> <outdir> [--size 80x24] [--mode 25w] [--full] [--quit-mid]
                                    [--scenario basic|menu] [--no-truecolor] [--args "-p -n"]
"""

import argparse
import codecs
import fcntl
import os
import pty
import random
import re
import select
import struct
import tempfile
import termios
import time

from PIL import Image, ImageDraw, ImageFont

ap = argparse.ArgumentParser()
ap.add_argument("bin")
ap.add_argument("out")
ap.add_argument("--size", default="80x24")
ap.add_argument("--mode", default="25w")
ap.add_argument("--full", action="store_true")
ap.add_argument("--quit-mid", action="store_true")
ap.add_argument("--scenario", default="basic", choices=["basic", "menu"])
ap.add_argument("--no-truecolor", action="store_true")
ap.add_argument("--args", default="", help="extra typr arguments, e.g. '-p -n --theme nord'")
A = ap.parse_args()
BIN, OUT, MODE, FULL, QUIT_MID = A.bin, A.out, A.mode, A.full, A.quit_mid
COLS, ROWS = map(int, A.size.split("x"))
ARGS = (["-g"] if FULL else []) + [MODE, "--seed", "7"] + A.args.split()
os.makedirs(OUT, exist_ok=True)

PROMPT = ["~/dev/projects/typr on main", "$ ls", "Cargo.toml  src  target", "$ typr " + " ".join(ARGS)]
CTRL_C, ESC, ENTER, DOWN = b"\x03", b"\x1b", b"\r", b"\x1b[B"

BLANK = (" ", ((), None))


class Term:
    def __init__(self, cols, rows):
        self.cols, self.rows = cols, rows
        self.grid = [[BLANK] * cols for _ in range(rows)]
        self.r = self.c = 0
        self.attrs, self.fg = set(), None
        self.cursor_visible = True
        self.pending_wrap = False
        self.problems = set()
        self.alt = None  # saved (grid, r, c) of the main screen while on the alternate screen
        self.buf = ""
        self.decoder = codecs.getincrementaldecoder("utf-8")(errors="replace")

    def style(self):
        return (tuple(sorted(self.attrs)), self.fg)

    def feed(self, data: bytes):
        # reads can split a UTF-8 character or an escape sequence; carry the tail over
        text = self.buf + self.decoder.decode(data)
        m = re.search(r"\x1b(\[[0-9;? ]*|\][^\x07]*)?$", text)
        if m:
            self.buf = text[m.start():]
            text = text[: m.start()]
        else:
            self.buf = ""
        i = 0
        while i < len(text):
            ch = text[i]
            if ch == "\x1b":
                osc = re.match(r"\x1b\][^\x07\x1b]*(\x07|\x1b\\)", text[i:])
                if osc:
                    i += osc.end()
                    continue
                m = re.match(r"\x1b\[([0-9;?]*)( ?)([@-~])", text[i:])
                if not m:
                    self.problems.add(f"unknown escape {text[i:i+6]!r}")
                    i += 1
                    continue
                self.csi(m.group(1), m.group(2), m.group(3))
                i += m.end()
                continue
            if ch == "\r":
                self.c = 0
                self.pending_wrap = False
            elif ch == "\n":
                self.lf()
            else:
                self.put(ch)
            i += 1

    def lf(self):
        self.pending_wrap = False
        if self.r == self.rows - 1:
            self.grid.pop(0)
            self.grid.append([BLANK] * self.cols)
        else:
            self.r += 1

    def put(self, ch):
        if self.pending_wrap:
            self.problems.add("auto-wrap happened (line wider than terminal)")
            self.c = 0
            self.lf()
        self.grid[self.r][self.c] = (ch, self.style())
        if self.c == self.cols - 1:
            self.pending_wrap = True
        else:
            self.c += 1

    def sgr(self, codes):
        k = 0
        while k < len(codes):
            c = codes[k]
            if c == 0:
                self.attrs, self.fg = set(), None
            elif c in (1, 2, 4, 7):
                self.attrs.add(c)
            elif 30 <= c <= 37 or 90 <= c <= 97:
                self.fg = ("ansi", c)
            elif c == 39:
                self.fg = None
            elif c == 38 and k + 1 < len(codes) and codes[k + 1] == 2:
                self.fg = ("rgb",) + tuple(codes[k + 2 : k + 5])
                k += 4
            elif c == 38 and k + 1 < len(codes) and codes[k + 1] == 5:
                self.fg = ("256", codes[k + 2])
                k += 2
            elif c == 48 or 40 <= c <= 47 or 100 <= c <= 107:
                self.problems.add(f"background colour SGR {c}")
                if c == 48:
                    k += 4 if k + 1 < len(codes) and codes[k + 1] == 2 else 2
            k += 1

    def csi(self, params, inter, final):
        self.pending_wrap = False
        nums = [int(p) if p.isdigit() else 0 for p in params.lstrip("?").split(";")] if params else []
        n = nums[0] if nums and nums[0] else 1
        if params.startswith("?"):
            if nums and nums[0] in (47, 1049):
                if not FULL:
                    self.problems.add("alternate screen used")
                if final == "h" and self.alt is None:
                    self.alt = (self.grid, self.r, self.c)
                    self.grid = [[BLANK] * self.cols for _ in range(self.rows)]
                elif final == "l" and self.alt is not None:
                    self.grid, self.r, self.c = self.alt
                    self.alt = None
            if nums and nums[0] == 25:
                self.cursor_visible = final == "h"
            return
        if inter == " " and final == "q":
            return
        if final == "A":
            self.r = max(0, self.r - n)
        elif final == "B":
            self.r = min(self.rows - 1, self.r + n)
        elif final == "C":
            self.c = min(self.cols - 1, self.c + n)
        elif final == "D":
            self.c = max(0, self.c - n)
        elif final == "K":
            mode = nums[0] if nums else 0
            rng = range(self.cols) if mode == 2 else range(self.c, self.cols) if mode == 0 else range(0, self.c + 1)
            for x in rng:
                self.grid[self.r][x] = BLANK
        elif final == "J":
            mode = nums[0] if nums else 0
            if mode != 0:
                self.problems.add(f"clear screen ESC[{mode}J used")
            for x in range(self.c, self.cols):
                self.grid[self.r][x] = BLANK
            for y in range(self.r + 1, self.rows):
                self.grid[y] = [BLANK] * self.cols
        elif final == "m":
            self.sgr(nums or [0])
        elif final in "Hf":
            if self.alt is None:
                self.problems.add("absolute cursor positioning on the main screen")
            row = nums[0] if nums and nums[0] else 1
            col = nums[1] if len(nums) > 1 and nums[1] else 1
            self.r, self.c = min(row, self.rows) - 1, min(col, self.cols) - 1
        else:
            self.problems.add(f"unhandled CSI {params}{inter}{final}")

    def text(self):
        return "\n".join("".join(ch for ch, _ in row).rstrip() for row in self.grid)

    def word_at_cursor(self):
        row = "".join(ch for ch, _ in self.grid[self.r])
        return row[self.c:].split(" ")[0]

    def first_bold_fg(self):
        """The colour of the first bold cell on screen (the lit mode in the header)."""
        for row in self.grid:
            for ch, (attrs, fg) in row:
                if ch != " " and 1 in attrs:
                    return fg
        return None


DARK = dict(bg=(30, 30, 34), fg=(214, 214, 214), red=(232, 108, 117), yellow=(229, 192, 123), green=(152, 195, 121))
LIGHT = dict(bg=(250, 250, 250), fg=(40, 40, 40), red=(200, 40, 40), yellow=(160, 120, 0), green=(40, 140, 40))
FONT = "/System/Library/Fonts/Menlo.ttc"


def xterm256(n):
    if n >= 232:
        g = 8 + (n - 232) * 10
        return (g, g, g)
    n -= 16
    lv = [0, 95, 135, 175, 215, 255]
    return (lv[n // 36], lv[(n // 6) % 6], lv[n % 6])


def colour(fg, theme):
    if fg is None:
        return theme["fg"]
    if fg[0] == "rgb":
        return tuple(fg[1:4])
    if fg[0] == "256":
        return xterm256(fg[1])
    return {31: theme["red"], 33: theme["yellow"], 32: theme["green"]}.get(fg[1], theme["fg"])


def render(t: Term, path, theme):
    size = 15
    reg, bold = ImageFont.truetype(FONT, size, index=0), ImageFont.truetype(FONT, size, index=1)
    cw = int(reg.getlength("M"))
    ch = int(size * 1.4)
    img = Image.new("RGB", (cw * t.cols + 24, ch * t.rows + 24), theme["bg"])
    d = ImageDraw.Draw(img)
    for y, row in enumerate(t.grid):
        for x, (c, (attrs, fg)) in enumerate(row):
            if c == " ":
                continue
            col = colour(fg, theme)
            if 2 in attrs:
                col = tuple((a + b) // 2 for a, b in zip(col, theme["bg"]))
            px, py = 12 + x * cw, 12 + y * ch
            if c in "▁▂▃▄▅▆▇█":
                k = "▁▂▃▄▅▆▇█".index(c) + 1
                h = ch * k // 8
                d.rectangle([px, py + ch - h, px + cw - 1, py + ch - 1], fill=col)
            elif c == "▀":
                d.rectangle([px, py, px + cw - 1, py + ch // 2 - 1], fill=col)
            elif 0x2800 <= ord(c) <= 0x28FF:
                bits = ord(c) - 0x2800
                dots = [(0, 0, 0x01), (0, 1, 0x02), (0, 2, 0x04), (0, 3, 0x40),
                        (1, 0, 0x08), (1, 1, 0x10), (1, 2, 0x20), (1, 3, 0x80)]
                for dx, dy, bit in dots:
                    if bits & bit:
                        cx = px + cw * (1 + 2 * dx) // 4
                        cy = py + ch * (1 + 2 * dy) // 8
                        d.ellipse([cx - 1.6, cy - 1.6, cx + 1.6, cy + 1.6], fill=col)
            else:
                d.text((px, py + 3), c, font=bold if 1 in attrs else reg, fill=col)
            if 4 in attrs:
                d.line([px, py + ch - 2, px + cw - 1, py + ch - 2], fill=col)
    if t.cursor_visible:
        px, py = 12 + t.c * cw, 12 + t.r * ch
        d.rectangle([px, py + 2, px + 1, py + ch - 2], fill=theme["fg"])
    img.save(path)


def main():
    data_home = tempfile.mkdtemp(prefix="typr-look-data-")
    config_home = tempfile.mkdtemp(prefix="typr-look-config-")
    t = Term(COLS, ROWS)
    for line in PROMPT:
        t.feed((line + "\r\n").encode())

    pid, fd = pty.fork()
    if pid == 0:
        os.environ["XDG_DATA_HOME"] = data_home
        os.environ["XDG_CONFIG_HOME"] = config_home
        os.environ.pop("TERM_PROGRAM", None)
        if A.no_truecolor:
            os.environ.pop("COLORTERM", None)
        else:
            os.environ["COLORTERM"] = "truecolor"
        os.execv(BIN, [BIN] + ARGS)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))

    def pump(secs=0.15):
        end = time.time() + secs
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], max(0, end - time.time()))
            if r:
                try:
                    data = os.read(fd, 65536)
                except OSError:
                    return False
                if not data:
                    return False
                t.feed(data)
        return True

    def send(b, wait=0.03):
        os.write(fd, b)
        return pump(wait)

    def keys(s, wait=0.05):
        for c in s:
            send(c.encode(), 0.01)
        pump(wait)

    def snap(label):
        render(t, f"{OUT}/{label}-dark.png", DARK)
        render(t, f"{OUT}/{label}-light.png", LIGHT)
        with open(f"{OUT}/{label}.txt", "w") as f:
            f.write(t.text() + "\n")

    def finish_test(label="2-typing"):
        typed = 0
        rng = random.Random(1)
        for i in range(400):
            if "correct ·" in t.text():
                break
            w = t.word_at_cursor()
            if not w:
                pump(0.3)  # the emulator may have caught a frame half drawn; let it finish
                w = t.word_at_cursor()
            if not w:
                break
            if i % 7 == 3:  # typo, then fix it
                send(b"q")
                send(b"\x7f")
            if i % 9 == 5:  # typo left in
                w = w[:-1] + ("z" if w[-1] != "z" else "y")
            pace = rng.choice([0.03, 0.04, 0.05, 0.07, 0.1])  # human-ish: speed varies word to word
            for c in w:
                send(c.encode(), pace)
            typed += 1
            if i == 10:
                snap(label)
                if QUIT_MID:
                    return typed
            if "correct ·" in t.text():
                break
            send(b" ", 0.06)
        pump(0.7)  # typr ignores keys for 0.5 s after a test ends
        return typed

    pump(0.5)
    snap("1-start")
    notes = []

    if A.scenario == "menu":
        before = t.first_bold_fg()
        send(ESC, 0.3)
        snap("2-menu")
        keys("theme")
        send(ENTER, 0.2)
        snap("3-theme-menu")
        send(DOWN, 0.1)
        send(DOWN, 0.2)
        preview = t.first_bold_fg()
        snap("4-theme-preview")
        send(ESC, 0.2)
        notes.append(f"preview changed colours: {preview != before}")
        notes.append(f"esc restored the theme: {t.first_bold_fg() == before}")
        send(ESC, 0.3)
        notes.append(f"menu closed: {'type to search' not in t.text()}")
        send(ESC, 0.3)
        keys("theme")
        send(ENTER, 0.2)
        keys("nord")
        send(ENTER, 0.3)
        send(ESC, 0.3)
        keys("punc")
        send(ENTER, 0.3)
        snap("5-nord-punctuation")
        typed = finish_test("5b-typing")
        snap("6-results")
        send(b"l", 0.3)
        snap("7-log")
        send(CTRL_C, 0.5)
    else:
        typed = finish_test()
        if QUIT_MID:
            send(CTRL_C, 0.5)
        else:
            snap("3-results")
            send(b"l", 0.3)
            snap("4-log")
            send(b"l", 0.3)
            send(CTRL_C, 0.5)
    pump(0.5)
    snap("9-after-exit")
    _, status = os.waitpid(pid, 0)

    after = t.text().splitlines()
    print(f"typed {typed} words, exit status {status}")
    print("prompt intact:", all(any(p in line for line in after) for p in PROMPT[:3]))
    print("still on alternate screen:", t.alt is not None)
    if QUIT_MID and not FULL:
        print("leftover lines:", [l for l in after if l.strip() and not any(p in l for p in PROMPT)])
    for n in notes:
        print(n)
    print("problems:", sorted(t.problems) or "none")
    hist = os.path.join(data_home, "typr", "history.tsv")
    print("history:", open(hist).read().strip() if os.path.exists(hist) else "none")
    cfg = os.path.join(config_home, "typr", "config")
    print("config:", open(cfg).read().strip() if os.path.exists(cfg) else "none")


main()
