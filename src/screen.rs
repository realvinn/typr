//! Builds one frame of output in a reusable buffer.
//!
//! - **Inline** redraws a block of lines *below the prompt* with relative cursor moves only, so nothing else on
//!   screen is touched: no alternate screen, no clear-screen, no backgrounds.
//! - **Full** draws the whole alternate screen (`typr -g`), still foreground-only colours.
//! - **Print** is plain top-to-bottom output for `typr stats`.
//!
//! Every line is clipped to the terminal width so auto-wrap can't break cursor maths, and every line starts
//! with `margin` spaces so views can be indented or centred as a block.

use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Plain,
    Dim,
    Bold,
    Accent,
    AccentBold,
    AccentDim,
    Wrong,
    Faded,
    Good,
}

/// Number of `Style`s; a theme supplies one SGR escape for each (see `theme::table`).
pub const STYLES: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Inline,
    Full,
    Print,
}

pub struct Screen {
    buf: String,
    kind: Kind,
    sgr: [String; STYLES],
    theme: usize,
    color: bool,
    /// The style the terminal is in right now; `None` = freshly reset.
    style: Option<Style>,
    lines: usize,
    /// Cursor row inside the drawn block, counted from its top line (inline mode).
    row: usize,
    col: usize,
    limit: usize,
    margin: usize,
    max_lines: usize,
    clipped: bool,
}

impl Screen {
    pub fn new(kind: Kind, color: bool) -> Screen {
        Screen {
            buf: String::with_capacity(8192),
            kind,
            sgr: crate::theme::table(&crate::theme::THEMES[0], false),
            theme: 0,
            color,
            style: None,
            lines: 0,
            row: 0,
            col: 0,
            limit: 80,
            margin: 0,
            max_lines: usize::MAX,
            clipped: false,
        }
    }

    /// Which theme the styles currently come from.
    pub fn theme(&self) -> usize {
        self.theme
    }

    pub fn set_theme(&mut self, id: usize, sgr: [String; STYLES]) {
        self.hard_reset();
        self.theme = id;
        self.sgr = sgr;
    }

    pub fn begin(&mut self, cols: usize, rows: usize, margin: usize) {
        self.buf.clear();
        self.limit = cols.saturating_sub(1).max(1);
        self.lines = 1;
        self.style = None;
        self.clipped = false;
        self.margin = margin;
        // a newline on the last row of the alternate screen would scroll it
        self.max_lines = if self.kind == Kind::Full {
            rows.max(1)
        } else {
            usize::MAX
        };
        match self.kind {
            Kind::Inline => {
                self.buf.push_str("\x1b[?2026h\x1b[?25l");
                self.up(self.row);
                self.buf.push_str("\r\x1b[2K");
            }
            Kind::Full => self.buf.push_str("\x1b[?2026h\x1b[?25l\x1b[H\x1b[2K"),
            Kind::Print => {}
        }
        self.col = 0;
        self.space(margin);
    }

    pub fn nl(&mut self) {
        if self.lines >= self.max_lines {
            self.clipped = true;
            return;
        }
        self.hard_reset();
        self.buf.push_str(if self.kind == Kind::Print {
            "\n"
        } else {
            "\r\n\x1b[2K"
        });
        self.lines += 1;
        self.col = 0;
        self.space(self.margin);
    }

    /// Adds empty lines until the cursor is on line `line`.
    pub fn pad_lines_to(&mut self, line: usize) {
        while self.line() < line && !self.clipped {
            self.nl();
        }
    }

    /// The frame built so far (after `finish`, the bytes to write).
    pub fn bytes(&self) -> &[u8] {
        self.buf.as_bytes()
    }

    pub fn line(&self) -> usize {
        self.lines - 1
    }

    pub fn col(&self) -> usize {
        self.col
    }

    pub fn margin(&self) -> usize {
        self.margin
    }

    /// Columns left on this line.
    pub fn room(&self) -> usize {
        self.limit.saturating_sub(self.col)
    }

    /// Gets ready for a `len`-column piece that follows a `gap`: the gap if it fits on this line,
    /// else a new line (so a narrow terminal wraps between pieces instead of cutting them off).
    pub fn gap_or_wrap(&mut self, gap: usize, len: usize) {
        if gap + len > self.room() && self.col > self.margin {
            self.nl();
        } else {
            self.space(gap);
        }
    }

    pub fn put(&mut self, style: Style, text: &str) {
        let room = self.limit.saturating_sub(self.col);
        if room == 0 || text.is_empty() || self.clipped {
            return;
        }
        self.set(style);
        if text.is_ascii() && text.len() <= room {
            self.buf.push_str(text);
            self.col += text.len();
        } else {
            for c in text.chars().take(room) {
                self.buf.push(c);
                self.col += 1;
            }
        }
    }

    pub fn putc(&mut self, style: Style, c: char) {
        if self.col < self.limit && !self.clipped {
            self.set(style);
            self.buf.push(c);
            self.col += 1;
        }
    }

    /// Spaces look the same in every foreground style, so don't switch styles for them.
    pub fn space(&mut self, n: usize) {
        if self.clipped {
            return;
        }
        let n = n.min(self.limit.saturating_sub(self.col));
        for _ in 0..n {
            self.buf.push(' ');
        }
        self.col += n;
    }

    pub fn pad_to(&mut self, col: usize) {
        self.space(col.saturating_sub(self.col));
    }

    /// Ends the frame. `cursor` is (line, col) in this frame; `None` hides the cursor.
    pub fn finish(&mut self, cursor: Option<(usize, usize)>) -> &[u8] {
        self.hard_reset();
        match self.kind {
            Kind::Inline => {
                self.buf.push_str("\x1b[J");
                let last = self.lines - 1;
                match cursor {
                    Some((r, c)) => {
                        let r = r.min(last);
                        self.up(last - r);
                        self.buf.push('\r');
                        if c > 0 {
                            let _ = write!(self.buf, "\x1b[{c}C");
                        }
                        self.buf.push_str("\x1b[?25h");
                        self.row = r;
                    }
                    None => self.row = last,
                }
                self.buf.push_str("\x1b[?2026l");
            }
            Kind::Full => {
                self.buf.push_str("\x1b[J");
                if let Some((r, c)) = cursor {
                    let _ = write!(self.buf, "\x1b[{};{}H\x1b[?25h", r + 1, c + 1);
                }
                self.buf.push_str("\x1b[?2026l");
            }
            Kind::Print => self.buf.push('\n'),
        }
        self.buf.as_bytes()
    }

    /// Erases the whole inline block and leaves the cursor where the block started.
    pub fn erase(&mut self) -> &[u8] {
        self.buf.clear();
        self.up(self.row);
        self.buf.push_str("\r\x1b[J\x1b[?25h");
        self.row = 0;
        self.buf.as_bytes()
    }

    /// Leaves the last inline frame in scrollback and moves to a fresh line under it.
    pub fn release(&mut self) -> &[u8] {
        self.buf.clear();
        self.buf.push_str("\r\n");
        self.row = 0;
        self.buf.as_bytes()
    }

    fn set(&mut self, style: Style) {
        if self.style != Some(style) {
            if self.color {
                self.buf.push_str(&self.sgr[style as usize]);
            }
            self.style = Some(style);
        }
    }

    /// Back to the terminal's defaults (a theme's "plain" text colour isn't the default).
    fn hard_reset(&mut self) {
        if self.style.take().is_some() && self.color {
            self.buf.push_str("\x1b[0m");
        }
    }

    fn up(&mut self, n: usize) {
        if n > 0 {
            let _ = write!(self.buf, "\x1b[{n}A");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &mut Screen, cursor: Option<(usize, usize)>) -> String {
        String::from_utf8(s.finish(cursor).to_vec()).unwrap()
    }

    #[test]
    fn clips_to_width_and_never_paints_backgrounds() {
        let mut s = Screen::new(Kind::Inline, true);
        s.begin(10, 24, 0);
        s.put(Style::Accent, "abcdefghijklmnop");
        s.nl();
        s.put(Style::Wrong, "xy");
        let out = text(&mut s, Some((0, 3)));
        assert!(out.contains("abcdefghi") && !out.contains("abcdefghij"));
        assert!(
            !out.contains("\x1b[?1049h"),
            "inline must not use the alternate screen"
        );
        assert!(
            !crate::theme::has_background(&out),
            "background colour in output"
        );
        // the next frame starts by moving back up to the cursor row it left on (row 0 → no move)
        s.begin(10, 24, 0);
        assert!(!text(&mut s, None).contains("\x1b[1A"));
    }

    #[test]
    fn full_screen_never_writes_past_the_last_row() {
        let mut s = Screen::new(Kind::Full, false);
        s.begin(20, 3, 2);
        for _ in 0..10 {
            s.put(Style::Plain, "x");
            s.nl();
        }
        assert_eq!(s.line(), 2);
        let out = text(&mut s, Some((1, 4)));
        assert_eq!(out.matches("\r\n").count(), 2);
        assert!(out.contains("  x") && out.ends_with("\x1b[2;5H\x1b[?25h\x1b[?2026l"));
    }
}
