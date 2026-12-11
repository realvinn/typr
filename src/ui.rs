//! Draws each view into a `Screen`. Layout only; no state changes here.
//!
//! Inline (`typr`): header, content, hints, stacked under the prompt.
//! Full (`typr -g`): header pinned to the top, content centred, hints pinned to the bottom.

use crate::history::{self, Group, History};
use crate::palette;
use crate::screen::{Screen, Style};
use crate::theme::{self, THEMES};
use crate::typing::{Mode, Summary, Test};
use crate::{App, View};

const SPARKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// How much room this frame has.
struct Frame {
    full: bool,
    rows: usize,
    /// Content width (words wrap at this).
    width: usize,
}

/// Draws the current view. `last` is the final inline frame left in scrollback on exit: no key hints.
pub fn draw(app: &App, scr: &mut Screen, last: bool) {
    let (cols, rows) = crate::term::size();
    if scr.theme() != app.theme {
        scr.set_theme(app.theme, theme::table(&THEMES[app.theme], app.truecolor));
    }
    let width = if app.full {
        cols.saturating_sub(8).clamp(16, 76)
    } else {
        cols.saturating_sub(4).clamp(16, 72)
    };
    // the log table and the menu are narrower than the words, so centre them by their own width
    let block = if app.palette.is_some() {
        44
    } else if app.view == View::Log {
        56
    } else {
        width
    };
    let margin = if app.full {
        cols.saturating_sub(block) / 2
    } else {
        2
    };
    let f = Frame {
        full: app.full,
        rows,
        width,
    };
    let (hint, short) = match (app.palette.is_some(), app.view) {
        (true, _) => (
            "↑↓ choose · enter select · esc back · ctrl-c quit",
            "↑↓ · enter · esc back · ^c quit",
        ),
        (_, View::Test) => (
            "tab restart · shift-tab repeat · esc menu · ctrl-c quit",
            "tab new · ⇧tab again · esc menu · ^c quit",
        ),
        (_, View::Result) => (
            "tab next · shift-tab repeat · l log · esc menu · ctrl-c quit",
            "tab next · l log · esc menu · ^c quit",
        ),
        (_, View::Log) => (
            "l back · tab new test · esc menu · ctrl-c quit",
            "l back · tab new · esc menu · ^c quit",
        ),
    };
    // on a narrow terminal, the short hints keep "quit" visible
    let hint = if hint.chars().count() + 4 > cols {
        short
    } else {
        hint
    };

    let caret = if f.full {
        // measure the content first, then centre it between the header and the footer
        scr.begin(cols, rows, margin);
        content(app, scr, &f);
        let height = scr.line() + 1;
        scr.begin(cols, rows, margin);
        scr.nl();
        mode_bar(app, scr, Some(cols));
        scr.pad_lines_to(3 + rows.saturating_sub(height + 6) / 2);
        let caret = content(app, scr, &f);
        scr.pad_lines_to(rows.saturating_sub(2));
        scr.pad_to(cols.saturating_sub(hint.chars().count()) / 2);
        scr.put(Style::Dim, hint);
        caret
    } else {
        scr.begin(cols, rows, margin);
        if last {
            scr.put(Style::Dim, "typr ");
            scr.put(Style::Accent, &app.group().label());
        } else {
            mode_bar(app, scr, None);
        }
        scr.nl();
        scr.nl();
        let caret = content(app, scr, &f);
        if !last {
            scr.nl();
            scr.nl();
            scr.put(Style::Dim, hint);
        }
        caret
    };
    scr.finish(caret);
}

fn content(app: &App, scr: &mut Screen, f: &Frame) -> Option<(usize, usize)> {
    if app.palette.is_some() {
        return palette_view(app, scr, f);
    }
    match app.view {
        View::Test => test_view(app, scr, f),
        View::Result => {
            result_view(app, scr, f);
            None
        }
        View::Log => {
            let recent = f
                .rows
                .saturating_sub(app.history.groups().len() + 14)
                .clamp(3, 12);
            log(scr, &app.history, recent, history::now());
            None
        }
    }
}

/// `10s  30s  60s  ·  25w  50w  100w  ·  sentences +punctuation` with the current mode lit.
/// Centred when `center` has the width.
fn mode_bar(app: &App, scr: &mut Screen, center: Option<usize>) {
    let mut parts: Vec<(Style, String)> = Vec::with_capacity(app.modes.len() * 2);
    for (i, m) in app.modes.iter().enumerate() {
        if i > 0 {
            let new_group = app.modes[i - 1].sort_key().0 != m.sort_key().0;
            parts.push((Style::Dim, if new_group { "  ·  " } else { "  " }.into()));
        }
        let style = if i == app.mode {
            Style::AccentBold
        } else {
            Style::Dim
        };
        parts.push((style, m.to_string()));
    }
    let mut extra: Vec<(Style, String)> = vec![
        (Style::Dim, "  ·  ".into()),
        (Style::Dim, app.opts.source.name().into()),
    ];
    if app.opts.punct {
        extra.push((Style::Accent, "  punctuation".into()));
    }
    if app.opts.numbers {
        extra.push((Style::Accent, "  numbers".into()));
    }
    let len = |v: &[(Style, String)]| -> usize { v.iter().map(|(_, s)| s.chars().count()).sum() };
    let room = center.map_or(scr.room(), |cols| cols.saturating_sub(2));
    if len(&parts) + len(&extra) > room {
        // narrow terminal: keep the modes, shorten the rest to "+pn"
        let tags = app.opts.tags();
        extra = if tags.is_empty() {
            Vec::new()
        } else {
            vec![(Style::Accent, format!("  +{tags}"))]
        };
    }
    parts.extend(extra);
    if let Some(cols) = center {
        let len: usize = parts.iter().map(|(_, s)| s.chars().count()).sum();
        scr.pad_to(cols.saturating_sub(len) / 2);
    }
    for (style, s) in &parts {
        scr.put(*style, s);
    }
}

/// Timer line, then three lines of words (with air between them in full screen). Returns the caret.
fn test_view(app: &App, scr: &mut Screen, f: &Frame) -> Option<(usize, usize)> {
    let t = &app.test;
    let ms = app.elapsed_ms();
    match (t.mode, app.start.is_some()) {
        (Mode::Time(s), false) => scr.put(Style::Dim, &s.to_string()),
        (Mode::Time(s), true) => {
            let left = (u64::from(s) * 1000).saturating_sub(ms).div_ceil(1000);
            scr.put(Style::AccentBold, &left.to_string());
        }
        (Mode::Words(n), started) => {
            let style = if started {
                Style::AccentBold
            } else {
                Style::Dim
            };
            scr.put(style, &format!("{}/{n}", t.cur()));
        }
    }
    if app.start.is_some() && ms >= 1000 {
        scr.put(Style::Dim, &format!("   {:.0} wpm", t.wpm_at(ms)));
    }

    let (lines, cur_line) = t.layout(f.width);
    let first = cur_line.saturating_sub(1);
    let mut caret = None;
    for k in 0..3 {
        scr.nl();
        if f.full {
            scr.nl();
        }
        let Some(&(start, end)) = lines.get(first + k) else {
            continue;
        };
        for i in start..end {
            if i > start {
                scr.space(1);
            }
            if i == t.cur() {
                caret = Some((scr.line(), scr.col() + t.input[i].len()));
            }
            word(scr, t, i);
        }
    }
    caret
}

fn word(scr: &mut Screen, t: &Test, i: usize) {
    let target = t.words[i].as_bytes();
    let typed: &[u8] = t.input.get(i).map_or(&[], Vec::as_slice);
    let past = i < t.cur();
    for j in 0..target.len().max(typed.len()) {
        let (style, c) = match (target.get(j), typed.get(j)) {
            (Some(&a), Some(&b)) if a == b => (Style::Plain, a),
            (Some(&a), Some(_)) => (Style::Wrong, a),
            (None, Some(&b)) => (Style::Faded, b),
            (Some(&a), None) if past => (Style::Faded, a),
            (Some(&a), None) => (Style::Dim, a),
            (None, None) => continue,
        };
        scr.putc(style, c as char);
    }
}

fn result_view(app: &App, scr: &mut Screen, f: &Frame) {
    let Some(o) = &app.result else { return };
    let s = &o.summary;
    let secs = match s.mode {
        Mode::Time(n) => format!("{n}s"),
        Mode::Words(_) => format!("{:.1}s", s.secs),
    };
    let counts = format!(
        "{} correct · {} wrong · {} extra · {} missed",
        s.correct, s.wrong, s.extra, s.missed
    );
    if f.full {
        big_numbers(scr, s);
        scr.nl();
        scr.nl();
        scr.put(Style::Dim, "raw ");
        scr.put(Style::Plain, &format!("{:.0}", s.raw));
        scr.put(Style::Dim, "  ·  consistency ");
        scr.put(Style::Plain, &format!("{:.0}%", s.consistency));
        scr.put(Style::Dim, "  ·  ");
        scr.put(Style::Plain, &secs);
        scr.nl();
        scr.put(Style::Dim, &counts);
    } else {
        scr.put(Style::AccentBold, &format!("{:.0}", s.wpm));
        scr.put(Style::Dim, " wpm   ");
        scr.put(Style::Bold, &format!("{:.0}%", s.acc));
        scr.put(Style::Dim, " acc   raw ");
        scr.put(Style::Plain, &format!("{:.0}", s.raw));
        let cons = format!("{:.0}%", s.consistency);
        scr.gap_or_wrap(3, 12 + cons.len());
        scr.put(Style::Dim, "consistency ");
        scr.put(Style::Plain, &cons);
        scr.gap_or_wrap(3, secs.len());
        scr.put(Style::Plain, &secs);
        scr.nl();
        scr.put(Style::Dim, &counts);
    }
    scr.nl();
    missed_words(scr, &s.missed_words);
    scr.nl();
    let height = if f.full {
        f.rows.saturating_sub(19).clamp(4, 12)
    } else {
        f.rows.saturating_sub(16).clamp(3, 6)
    };
    chart(scr, s, f.width, height);
    scr.nl();
    let group = Group {
        mode: s.mode,
        tags: s.tags.clone(),
    };
    averages(scr, &app.history, &group, s.wpm, o.prev_best, o.prev_avg);
    if let Err(e) = &o.saved {
        scr.nl();
        scr.put(Style::Wrong, &format!("couldn't save to history: {e}"));
    }
}

/// The words you got wrong, so you know what to practise. ("missed" in the counts means skipped letters.)
fn missed_words(scr: &mut Screen, words: &[String]) {
    if words.is_empty() {
        scr.put(Style::Good, "no mistyped words");
        return;
    }
    scr.put(Style::Dim, "mistyped");
    for w in words {
        scr.put(Style::Dim, " ");
        scr.put(Style::Wrong, w);
    }
}

/// wpm and accuracy in a 3-row block font (with a small % like a superscript), labels underneath.
fn big_numbers(scr: &mut Screen, s: &Summary) {
    let wpm = format!("{:.0}", s.wpm);
    let acc = format!("{:.0}", s.acc);
    let (a, b) = (big(&wpm), big(&acc));
    let x0 = scr.col();
    let second = x0 + wpm.len() * 4 - 1 + 7;
    for r in 0..3 {
        if r > 0 {
            scr.nl();
        }
        scr.put(Style::Accent, &a[r]);
        scr.pad_to(second);
        scr.put(Style::Plain, &b[r]);
        if r == 0 {
            scr.put(Style::Dim, " %");
        }
    }
    scr.nl();
    scr.put(Style::Dim, "wpm");
    scr.pad_to(second);
    scr.put(Style::Dim, "accuracy");
}

/// Renders digits in a 3×5 pixel font using half blocks, so each glyph is 3 columns × 3 rows.
fn big(text: &str) -> [String; 3] {
    fn glyph(c: char) -> [u8; 5] {
        match c {
            '0' => [7, 5, 5, 5, 7],
            '1' => [6, 2, 2, 2, 7],
            '2' => [7, 1, 7, 4, 7],
            '3' => [7, 1, 7, 1, 7],
            '4' => [5, 5, 7, 1, 1],
            '5' => [7, 4, 7, 1, 7],
            '6' => [7, 4, 7, 5, 7],
            '7' => [7, 1, 1, 1, 1],
            '8' => [7, 5, 7, 5, 7],
            '9' => [7, 5, 7, 1, 7],
            _ => [0; 5],
        }
    }
    let mut rows = [String::new(), String::new(), String::new()];
    for (k, c) in text.chars().enumerate() {
        let g = glyph(c);
        for (r, row) in rows.iter_mut().enumerate() {
            if k > 0 {
                row.push(' ');
            }
            let top = g[r * 2];
            let bottom = g.get(r * 2 + 1).copied().unwrap_or(0);
            for bit in [4, 2, 1] {
                row.push(match (top & bit != 0, bottom & bit != 0) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                });
            }
        }
    }
    rows
}

/// A cell of the braille chart: the character, and whether the line passes through it.
type Cell = (char, bool);

/// Line + area chart. Each terminal cell is a 2×4 grid of braille dots, so a `w`×`h` chart has
/// `2w`×`4h` dots. Values are joined by straight segments; everything under the line is the area.
fn plot(vals: &[f64], top: f64, w: usize, h: usize) -> Vec<Cell> {
    let (dw, dh) = (w * 2, h * 4);
    let n = vals.len();
    let height_at = |x: usize| -> usize {
        let v = match n {
            0 => 0.0,
            1 => vals[0],
            _ => {
                let t = x as f64 * (n - 1) as f64 / (dw - 1).max(1) as f64;
                let i = (t as usize).min(n - 2);
                let frac = t - i as f64;
                vals[i] * (1.0 - frac) + vals[i + 1] * frac
            }
        };
        ((v / top).clamp(0.0, 1.0) * (dh - 1) as f64).round() as usize
    };
    // braille dot bits, by (column in cell, row in cell from the top)
    const BITS: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let mut line = vec![0u8; w * h];
    let mut area = vec![0u8; w * h];
    let set = |layer: &mut Vec<u8>, x: usize, y: usize| {
        let from_top = dh - 1 - y;
        layer[(from_top / 4) * w + x / 2] |= BITS[x % 2][from_top % 4];
    };
    let mut prev = height_at(0);
    for x in 0..dw {
        let y = height_at(x);
        // join to the previous column so steep segments stay continuous
        let (lo, hi) = match prev.cmp(&y) {
            std::cmp::Ordering::Less => (prev + 1, y),
            std::cmp::Ordering::Greater => (y, prev - 1),
            std::cmp::Ordering::Equal => (y, y),
        };
        for yy in lo..=hi {
            set(&mut line, x, yy);
        }
        for yy in 0..y {
            set(&mut area, x, yy);
        }
        prev = y;
    }
    line.iter()
        .zip(&area)
        .map(|(&l, &a)| {
            // cells on the line are drawn bright (line + the shading under it, so there's no gap);
            // cells below are the dim shaded area
            let bits = l | a;
            let c = if bits == 0 {
                ' '
            } else {
                char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ')
            };
            (c, l != 0)
        })
        .collect()
}

/// Per-second speed as a line with a shaded area under it, and a red × under each second with a mistake.
fn chart(scr: &mut Screen, s: &Summary, width: usize, height: usize) {
    const LEFT: usize = 5; // "120 ┤"
    let w = width.saturating_sub(LEFT + 1).max(8);
    let n = s.per_sec.len();
    let top = nice_max(s.per_sec.iter().copied().fold(0.0, f64::max));
    let cells = plot(&s.per_sec, top, w, height);
    for r in 0..height {
        scr.nl();
        if r == 0 {
            scr.put(Style::Dim, &format!("{top:>3.0} ┤"));
        } else if height.is_multiple_of(2) && r == height / 2 {
            scr.put(Style::Dim, &format!("{:>3.0} ┤", top / 2.0));
        } else {
            scr.put(Style::Dim, "    │");
        }
        for &(c, on_line) in &cells[r * w..(r + 1) * w] {
            if c == ' ' {
                scr.space(1);
            } else {
                let style = if on_line {
                    Style::AccentBold
                } else {
                    Style::AccentDim
                };
                scr.putc(style, c);
            }
        }
    }

    scr.nl();
    scr.put(Style::Dim, "  0 └");
    let mut marks = vec![false; w];
    for (i, &e) in s.err_sec.iter().enumerate() {
        if e > 0 {
            let x = if n > 1 { i * (2 * w - 1) / (n - 1) } else { 0 };
            marks[(x / 2).min(w - 1)] = true;
        }
    }
    for m in marks {
        if m {
            scr.putc(Style::Wrong, '×');
        } else {
            scr.putc(Style::Dim, '─');
        }
    }

    scr.nl();
    let base = scr.margin() + LEFT;
    scr.pad_to(base);
    scr.put(Style::Dim, "1s");
    let legend_len = "wpm each second   × mistake".chars().count();
    if w >= legend_len + 10 {
        scr.pad_to(base + (w - legend_len) / 2);
        scr.put(Style::Dim, "wpm each second   ");
        scr.put(Style::Wrong, "×");
        scr.put(Style::Dim, " mistake");
    }
    if n > 1 {
        let end = format!("{n}s");
        scr.pad_to((base + w).saturating_sub(end.len()).max(scr.col() + 1));
        scr.put(Style::Dim, &end);
    }
}

/// Rounds the chart's top up to a tidy number.
fn nice_max(v: f64) -> f64 {
    let v = v.max(20.0);
    let step = if v <= 160.0 { 20.0 } else { 50.0 };
    (v / step).ceil() * step
}

fn averages(
    scr: &mut Screen,
    h: &History,
    g: &Group,
    wpm: f64,
    prev_best: Option<f64>,
    prev_avg: Option<f64>,
) {
    let Some(st) = h.stats(g) else { return };
    scr.nl();
    scr.put(Style::Accent, &g.label());
    scr.put(Style::Dim, "  avg ");
    scr.put(Style::Plain, &format!("{:.0}", st.avg));
    scr.put(Style::Dim, "  best ");
    scr.put(Style::Plain, &format!("{:.0}", st.best));
    let last10 = format!("{:.0}", st.last10);
    scr.gap_or_wrap(2, 8 + last10.len());
    scr.put(Style::Dim, "last 10 ");
    scr.put(Style::Plain, &last10);
    let plural = if st.count == 1 { "test" } else { "tests" };
    let count = format!("{} {plural}  ", st.count);
    let recent = h.recent_wpm(g, 20);
    scr.gap_or_wrap(2, count.len() + recent.len());
    scr.put(Style::Dim, &count);
    sparkline(scr, &recent);
    let (style, verdict) = match (prev_best, prev_avg) {
        (Some(best), _) if wpm > best => (Style::AccentBold, "new best!".to_string()),
        (_, Some(avg)) => {
            let d = wpm - avg;
            let style = if d >= 0.0 { Style::Good } else { Style::Wrong };
            (style, format!("{d:+.0} vs avg"))
        }
        _ => (Style::Dim, "first one!".to_string()),
    };
    scr.gap_or_wrap(2, verdict.len());
    scr.put(style, &verdict);
}

/// Recent results as ▁▂▃▅▇, the newest in the accent colour.
fn sparkline(scr: &mut Screen, vals: &[f64]) {
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(0.0, f64::max);
    for (i, &v) in vals.iter().enumerate() {
        let k = if hi - lo < 1.0 {
            3
        } else {
            ((v - lo) / (hi - lo) * 7.0).round() as usize
        };
        let style = if i + 1 == vals.len() {
            Style::Accent
        } else {
            Style::Dim
        };
        scr.putc(style, SPARKS[k.min(7)]);
    }
}

/// Averages per mode plus the most recent results. Shared by the in-app log and `typr stats`.
pub fn log(scr: &mut Screen, h: &History, recent: usize, now: u64) {
    if h.entries.is_empty() {
        scr.put(Style::Dim, "no results yet. run typr and finish a test");
        return;
    }
    scr.put(
        Style::Dim,
        &format!(
            "{:<8}{:>6}{:>6}{:>6}{:>9}{:>6}   trend",
            "mode", "tests", "avg", "best", "last 10", "acc"
        ),
    );
    let row = |scr: &mut Screen, label: &str, style: Style, st: &history::Stats| {
        scr.nl();
        scr.put(style, &format!("{label:<8}"));
        scr.put(
            Style::Plain,
            &format!(
                "{:>6}{:>6.0}{:>6.0}{:>9.0}{:>5.0}%",
                st.count, st.avg, st.best, st.last10, st.acc
            ),
        );
    };
    let groups = h.groups();
    for g in &groups {
        if let Some(st) = h.stats(g) {
            row(scr, &g.label(), Style::Accent, &st);
            scr.space(3);
            sparkline(scr, &h.recent_wpm(g, 20));
        }
    }
    if groups.len() > 1
        && let Some(all) = h.overall()
    {
        row(scr, "all", Style::Bold, &all);
    }

    scr.nl();
    scr.nl();
    scr.put(Style::Dim, "recent");
    for e in h.entries.iter().rev().take(recent) {
        scr.nl();
        scr.put(Style::Accent, &format!("{:<8}", e.group().label()));
        scr.put(Style::Bold, &format!("{:>4.0}", e.wpm));
        scr.put(Style::Dim, " wpm  ");
        scr.put(Style::Plain, &format!("{:>3.0}%", e.acc));
        scr.put(Style::Dim, &format!("  raw {:>3.0}   ", e.raw));
        scr.put(Style::Dim, &history::ago(now.saturating_sub(e.ts)));
    }
}

/// The command menu: a search line, then the matching items with their current values.
fn palette_view(app: &App, scr: &mut Screen, f: &Frame) -> Option<(usize, usize)> {
    let p = app.palette.as_ref()?;
    let items = palette::items(app);
    scr.put(Style::AccentBold, "› ");
    scr.put(Style::Dim, p.crumb());
    let caret = (scr.line(), scr.col());
    if p.query.is_empty() {
        scr.put(Style::Dim, "type to search");
    } else {
        scr.put(Style::Plain, &p.query);
    }
    let caret = if p.query.is_empty() {
        caret
    } else {
        (scr.line(), scr.col())
    };
    scr.nl();

    let rows = if f.full { 12 } else { 9 };
    let first = (p.sel + 1).saturating_sub(rows);
    let value_col = scr.margin() + 20;
    for (k, it) in items.iter().enumerate().skip(first).take(rows) {
        scr.nl();
        let on = k == p.sel;
        scr.put(Style::AccentBold, if on { "▸ " } else { "  " });
        scr.put(if on { Style::Bold } else { Style::Plain }, &it.label);
        if it.current {
            scr.put(Style::Accent, "  •");
        }
        if !it.value.is_empty() {
            scr.pad_to(value_col.max(scr.col() + 2));
            scr.put(Style::Dim, &it.value);
        }
    }
    if items.is_empty() {
        scr.nl();
        scr.put(Style::Dim, "  nothing matches");
    }
    // keep the block the same height while filtering so nothing jumps
    for _ in items.len().max(1).min(rows)..rows {
        scr.nl();
    }
    Some(caret)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(cells: &[Cell], w: usize) -> Vec<String> {
        cells
            .chunks(w)
            .map(|r| r.iter().map(|c| c.0).collect())
            .collect()
    }

    #[test]
    fn flat_line_sits_on_one_row_with_area_below() {
        // 2 rows = 8 dot rows; 50% of 7 rounds to dot row 4 from the bottom → top cell row's bottom dot
        let cells = plot(&[50.0, 50.0], 100.0, 4, 2);
        let r = rows(&cells, 4);
        assert!(
            cells[..4].iter().all(|c| c.1),
            "line runs along the top row: {r:?}"
        );
        assert!(
            cells[4..].iter().all(|c| c.0 == '⣿' && !c.1),
            "area fills under it: {r:?}"
        );
    }

    #[test]
    fn rising_line_is_continuous_and_area_fills_under_it() {
        let cells = plot(&[0.0, 100.0], 100.0, 4, 3);
        for x in 0..4 {
            assert!((0..3).any(|y| cells[y * 4 + x].1), "gap in column {x}");
        }
        // bottom-right is under the line → shaded, not part of it
        let br = cells[2 * 4 + 3];
        assert_eq!(br.0, '⣿');
        assert!(!br.1);
    }

    #[test]
    fn big_digits_are_three_rows_of_three_columns() {
        let b = big("807");
        assert_eq!(b[0], "█▀█ █▀█ ▀▀█");
        assert_eq!(b[1], "█▀█ █ █   █");
        assert_eq!(b[2], "▀▀▀ ▀▀▀   ▀");
    }
}
