//! The typing test itself: words, what was typed, and the numbers that come out of it.
//!
//! Definitions (same idea as most typing sites):
//! - **wpm**: characters of correctly typed words, plus the space after each, divided by 5, per minute.
//!   The word in progress counts while it's still a correct prefix.
//! - **raw**: every character keystroke (spaces included, backspaces not), divided by 5, per minute.
//! - **accuracy**: correct keystrokes / all keystrokes. Errors you later fix still count against it.
//! - **consistency**: how steady your raw speed was from second to second (100% = perfectly even).

use crate::text::TextGen;
use std::fmt;

/// How many characters past the end of a word we accept before ignoring keys.
pub const MAX_EXTRA: usize = 10;
/// Timed tests keep at least this many words queued ahead of the cursor.
const LOOKAHEAD: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Time(u32),
    Words(u32),
}

impl Mode {
    /// Accepts `30`, `30s`, `100w` and `w100`.
    pub fn parse(s: &str) -> Option<Mode> {
        let s = s.trim().to_ascii_lowercase();
        let (num, words) = if let Some(n) = s.strip_suffix('w') {
            (n, true)
        } else if let Some(n) = s.strip_prefix('w') {
            (n, true)
        } else {
            (s.strip_suffix('s').unwrap_or(&s), false)
        };
        match (words, num.parse::<u32>().ok()?) {
            (true, n @ 1..=1000) => Some(Mode::Words(n)),
            (false, n @ 1..=3600) => Some(Mode::Time(n)),
            _ => None,
        }
    }

    /// Ordering for lists: timed modes first, then word modes, each by size.
    pub fn sort_key(self) -> (u8, u32) {
        match self {
            Mode::Time(n) => (0, n),
            Mode::Words(n) => (1, n),
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = match self {
            Mode::Time(n) => format!("{n}s"),
            Mode::Words(n) => format!("{n}w"),
        };
        f.pad(&s)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(u8),
    Space,
    Back,
    BackWord,
}

pub struct Test {
    pub mode: Mode,
    pub words: Vec<String>,
    /// What was typed for each word so far. Always `cur() + 1` long.
    pub input: Vec<Vec<u8>>,
    pub keys: u32,
    pub good_keys: u32,
    /// Correct and wrong keystrokes bucketed by second, for the graph.
    good: Vec<u16>,
    bad: Vec<u16>,
    pub done: bool,
    text: TextGen,
}

pub struct Summary {
    pub mode: Mode,
    pub secs: f64,
    pub wpm: f64,
    pub raw: f64,
    pub acc: f64,
    pub correct: u32,
    pub wrong: u32,
    pub extra: u32,
    pub missed: u32,
    /// Speed in each second (correct keystrokes, as wpm).
    pub per_sec: Vec<f64>,
    /// Wrong keystrokes in each second.
    pub err_sec: Vec<u32>,
    pub consistency: f64,
    /// Words you finished with a mistake in them, first few, no repeats.
    pub missed_words: Vec<String>,
    /// History tags for the text options ("p" punctuation, "n" numbers).
    pub tags: String,
}

impl Test {
    pub fn new(mode: Mode, text: TextGen) -> Test {
        let n = match mode {
            Mode::Words(n) => n as usize,
            Mode::Time(_) => LOOKAHEAD * 2,
        };
        let mut t = Test {
            mode,
            words: Vec::with_capacity(n),
            input: vec![Vec::new()],
            keys: 0,
            good_keys: 0,
            good: Vec::new(),
            bad: Vec::new(),
            done: false,
            text,
        };
        t.add_words(n);
        t
    }

    fn add_words(&mut self, n: usize) {
        for _ in 0..n {
            let w = self.text.next_word();
            self.words.push(w);
        }
    }

    /// The text options this test was generated with.
    pub fn gen_opts(&self) -> crate::text::TextOpts {
        self.text.opts
    }

    pub fn cur(&self) -> usize {
        self.input.len() - 1
    }

    fn is_last(&self, i: usize) -> bool {
        matches!(self.mode, Mode::Words(_)) && i + 1 == self.words.len()
    }

    /// You may backspace into the previous word only if it has a mistake in it.
    fn can_go_back(&self) -> bool {
        let cur = self.cur();
        cur > 0 && self.input[cur - 1] != self.words[cur - 1].as_bytes()
    }

    /// Applies one key at `ms` since the test started. Returns true when the test is finished.
    pub fn key(&mut self, key: Key, ms: u64) -> bool {
        if self.done {
            return true;
        }
        let cur = self.cur();
        let target = self.words[cur].as_bytes();
        match key {
            Key::Char(c) => {
                let last = self.is_last(cur);
                let typed = &mut self.input[cur];
                if typed.len() >= target.len() + MAX_EXTRA {
                    return false;
                }
                let ok = target.get(typed.len()) == Some(&c);
                typed.push(c);
                let finished = last && typed.as_slice() == target;
                self.record(ok, ms);
                self.done = finished;
            }
            Key::Space => {
                if self.input[cur].is_empty() {
                    return false;
                }
                let ok = self.input[cur] == target;
                self.record(ok, ms);
                if self.is_last(cur) {
                    self.done = true;
                } else {
                    self.input.push(Vec::new());
                    if matches!(self.mode, Mode::Time(_))
                        && self.words.len() < self.input.len() + LOOKAHEAD
                    {
                        self.add_words(LOOKAHEAD);
                    }
                }
            }
            Key::Back => {
                if self.input[cur].pop().is_none() && self.can_go_back() {
                    self.input.pop();
                }
            }
            Key::BackWord => {
                if self.input[cur].is_empty() && self.can_go_back() {
                    self.input.pop();
                }
                let c = self.cur();
                self.input[c].clear();
            }
        }
        self.done
    }

    fn record(&mut self, ok: bool, ms: u64) {
        self.keys += 1;
        let i = (ms / 1000) as usize;
        if self.good.len() <= i {
            self.good.resize(i + 1, 0);
            self.bad.resize(i + 1, 0);
        }
        if ok {
            self.good_keys += 1;
            self.good[i] = self.good[i].saturating_add(1);
        } else {
            self.bad[i] = self.bad[i].saturating_add(1);
        }
    }

    /// Characters that count toward wpm right now.
    pub fn net_chars(&self) -> usize {
        let cur = self.cur();
        let mut n = 0;
        for i in 0..cur {
            if self.input[i] == self.words[i].as_bytes() {
                n += self.words[i].len() + 1;
            }
        }
        if self.words[cur].as_bytes().starts_with(&self.input[cur]) {
            n += self.input[cur].len();
        }
        n
    }

    pub fn wpm_at(&self, ms: u64) -> f64 {
        if ms == 0 {
            return 0.0;
        }
        self.net_chars() as f64 / 5.0 / (ms as f64 / 60_000.0)
    }

    /// Display width of word `i`: typed extras make a word longer.
    pub fn width_of(&self, i: usize) -> usize {
        let w = self.words[i].len();
        self.input.get(i).map_or(w, |t| t.len().max(w))
    }

    /// Wraps words into lines no wider than `width`, as `(first, end)` word ranges.
    /// Only lays out as far as the screen needs. Also returns the line holding the cursor.
    pub fn layout(&self, width: usize) -> (Vec<(usize, usize)>, usize) {
        let cur = self.cur();
        let mut lines: Vec<(usize, usize)> = Vec::with_capacity(8);
        let mut x = 0;
        let mut cur_line = 0;
        for i in 0..self.words.len() {
            let w = self.width_of(i);
            match lines.last_mut() {
                Some(line) if x + 1 + w <= width => {
                    line.1 = i + 1;
                    x += 1 + w;
                }
                _ => {
                    if i > cur && lines.len() >= (cur_line + 2).max(3) {
                        break;
                    }
                    lines.push((i, i + 1));
                    x = w;
                }
            }
            if i == cur {
                cur_line = lines.len() - 1;
            }
        }
        (lines, cur_line)
    }

    pub fn summary(&self, ms: u64) -> Summary {
        let secs = match self.mode {
            Mode::Time(t) => f64::from(t),
            Mode::Words(_) => (ms as f64 / 1000.0).max(0.1),
        };
        let mins = secs / 60.0;
        let cur = self.cur();
        let (mut correct, mut wrong, mut extra, mut missed) = (0, 0, 0, 0);
        let mut missed_words: Vec<String> = Vec::new();
        for (i, typed) in self.input.iter().enumerate() {
            let target = self.words[i].as_bytes();
            for (j, &c) in typed.iter().enumerate() {
                match target.get(j) {
                    Some(&t) if t == c => correct += 1,
                    Some(_) => wrong += 1,
                    None => extra += 1,
                }
            }
            // the word still in progress when time runs out isn't "missed"
            if i < cur || matches!(self.mode, Mode::Words(_)) {
                missed += target.len().saturating_sub(typed.len()) as u32;
                if typed.as_slice() != target
                    && missed_words.len() < 12
                    && !missed_words.contains(&self.words[i])
                {
                    missed_words.push(self.words[i].clone());
                }
            }
        }

        let n = (secs.round() as usize).max(1);
        let mut good = vec![0u32; n];
        let mut bad = vec![0u32; n];
        for (i, (&g, &b)) in self.good.iter().zip(&self.bad).enumerate() {
            let k = i.min(n - 1);
            good[k] += u32::from(g);
            bad[k] += u32::from(b);
        }
        let span = |i: usize| {
            if i + 1 < n {
                1.0
            } else {
                (secs - (n - 1) as f64).max(0.1)
            }
        };
        let per_sec = good
            .iter()
            .enumerate()
            .map(|(i, &g)| f64::from(g) * 12.0 / span(i))
            .collect();
        let raw_sec: Vec<f64> = good
            .iter()
            .zip(&bad)
            .enumerate()
            .map(|(i, (&g, &b))| f64::from(g + b) * 12.0 / span(i))
            .collect();

        Summary {
            mode: self.mode,
            secs,
            wpm: self.net_chars() as f64 / 5.0 / mins,
            raw: f64::from(self.keys) / 5.0 / mins,
            acc: if self.keys == 0 {
                0.0
            } else {
                f64::from(self.good_keys) * 100.0 / f64::from(self.keys)
            },
            correct,
            wrong,
            extra,
            missed,
            per_sec,
            err_sec: bad,
            consistency: consistency(&raw_sec),
            missed_words,
            tags: self.text.opts.tags(),
        }
    }
}

/// 100% when every second had the same raw speed, falling as it varies more.
/// Squashes the coefficient of variation with tanh of its odd power series, so it stays in 0–100.
pub fn consistency(vals: &[f64]) -> f64 {
    if vals.len() < 2 {
        return 100.0;
    }
    let n = vals.len() as f64;
    let mean = vals.iter().sum::<f64>() / n;
    if mean <= 0.0 {
        return 0.0;
    }
    let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    let cv = var.sqrt() / mean;
    let k = cv + cv.powi(3) / 3.0 + cv.powi(5) / 5.0;
    (100.0 * (1.0 - k.tanh())).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    static LIST: [&str; 2] = ["abcd", "efgh"];

    fn test(mode: Mode) -> Test {
        Test::new(mode, TextGen::from_list(&LIST, 1))
    }

    fn type_str(t: &mut Test, s: &str, ms: u64) -> bool {
        let mut done = false;
        for b in s.bytes() {
            let k = if b == b' ' { Key::Space } else { Key::Char(b) };
            done = t.key(k, ms);
        }
        done
    }

    #[test]
    fn parses_modes() {
        assert_eq!(Mode::parse("30"), Some(Mode::Time(30)));
        assert_eq!(Mode::parse("10s"), Some(Mode::Time(10)));
        assert_eq!(Mode::parse("100w"), Some(Mode::Words(100)));
        assert_eq!(Mode::parse("W25"), Some(Mode::Words(25)));
        assert_eq!(Mode::parse("0"), None);
        assert_eq!(Mode::parse("abc"), None);
        assert_eq!(Mode::Words(100).to_string(), "100w");
        assert_eq!(format!("{:<5}|", Mode::Time(30)), "30s  |");
    }

    #[test]
    fn words_alternate_without_repeats() {
        let t = test(Mode::Words(20));
        assert_eq!(t.words.len(), 20);
        assert!(t.words.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn perfect_word_test_scores_by_the_definition() {
        let mut t = test(Mode::Words(3));
        let text = t.words.join(" ");
        assert!(type_str(&mut t, &text, 6_000));
        let s = t.summary(6_000);
        // 3 words × 4 chars + 2 spaces = 14 chars → 14/5 per 0.1 min = 28 wpm
        assert!((s.wpm - 28.0).abs() < 1e-9, "{}", s.wpm);
        assert!((s.raw - 28.0).abs() < 1e-9);
        assert_eq!(s.acc, 100.0);
        assert_eq!((s.correct, s.wrong, s.extra, s.missed), (12, 0, 0, 0));
        assert_eq!(s.per_sec.len(), 6);
    }

    #[test]
    fn mistakes_cost_wpm_and_accuracy() {
        let mut t = test(Mode::Words(2));
        let w0 = t.words[0].clone();
        let w1 = t.words[1].clone();
        // first word: one wrong letter, submitted anyway
        let bad: String = format!("{}x", &w0[..3]);
        type_str(&mut t, &bad, 0);
        type_str(&mut t, " ", 0);
        assert!(type_str(&mut t, &w1, 1_000));
        let s = t.summary(12_000);
        assert_eq!(t.keys, 9);
        assert_eq!(t.good_keys, 7); // the x and the space after a wrong word
        assert!((s.acc - 7.0 * 100.0 / 9.0).abs() < 1e-9);
        // only the last word counts: 4 chars / 5 / 0.2 min
        assert!((s.wpm - 4.0).abs() < 1e-9);
        assert_eq!((s.correct, s.wrong), (7, 1));
        assert_eq!(s.err_sec[0], 2);
        assert_eq!(s.missed_words, vec![w0.clone()]);
    }

    #[test]
    fn consistency_is_100_when_steady_and_drops_when_not() {
        assert_eq!(consistency(&[80.0, 80.0, 80.0]), 100.0);
        let bumpy = consistency(&[40.0, 120.0, 40.0, 120.0]);
        assert!(bumpy < 60.0 && bumpy > 0.0, "{bumpy}");
        assert!(consistency(&[70.0, 80.0, 75.0]) > bumpy);
        assert_eq!(consistency(&[0.0, 0.0]), 0.0);
    }

    #[test]
    fn backspace_returns_only_to_wrong_words() {
        let mut t = test(Mode::Time(30));
        let w0 = t.words[0].clone();
        type_str(&mut t, &w0, 0);
        type_str(&mut t, " ", 0);
        t.key(Key::Back, 0);
        assert_eq!(t.cur(), 1, "can't go back into a correct word");

        let mut t = test(Mode::Time(30));
        type_str(&mut t, "zz ", 0);
        t.key(Key::Back, 0);
        assert_eq!(t.cur(), 0);
        assert_eq!(t.input[0], b"zz");
        t.key(Key::BackWord, 0);
        assert!(t.input[0].is_empty());
    }

    #[test]
    fn extras_are_capped_and_double_space_ignored() {
        let mut t = test(Mode::Time(30));
        type_str(&mut t, &"q".repeat(50), 0);
        assert_eq!(t.input[0].len(), 4 + MAX_EXTRA);
        let mut t = test(Mode::Time(30));
        type_str(&mut t, " ", 0);
        assert_eq!((t.cur(), t.keys), (0, 0));
    }

    #[test]
    fn timed_tests_never_run_out_of_words() {
        let mut t = test(Mode::Time(60));
        for _ in 0..500 {
            let w = t.words[t.cur()].clone();
            type_str(&mut t, &w, 0);
            type_str(&mut t, " ", 0);
        }
        assert!(t.words.len() >= t.cur() + LOOKAHEAD);
    }

    #[test]
    fn layout_wraps_and_keeps_cursor_line_near_top() {
        let mut t = test(Mode::Words(40));
        // 4-char words: "abcd efgh abcd" = 14 wide, so 3 words per 14-col line
        let (lines, cur) = t.layout(14);
        assert_eq!(lines[0], (0, 3));
        assert_eq!(cur, 0);
        assert_eq!(lines.len(), 3, "only as many lines as the screen needs");
        for _ in 0..7 {
            let w = t.words[t.cur()].clone();
            type_str(&mut t, &w, 0);
            type_str(&mut t, " ", 0);
        }
        let (lines, cur) = t.layout(14);
        assert_eq!(cur, 2);
        assert_eq!(lines.len(), 4);
        // extra letters widen a word and can push it to the next line
        type_str(&mut t, "abcdzzzzzz", 0);
        assert_eq!(t.width_of(7), 10);
    }

    #[test]
    fn per_second_buckets_merge_a_short_tail() {
        let mut t = test(Mode::Words(1));
        let w = t.words[0].clone();
        let b = w.as_bytes();
        t.key(Key::Char(b[0]), 100);
        t.key(Key::Char(b[1]), 1_100);
        t.key(Key::Char(b[2]), 2_100);
        t.key(Key::Char(b[3]), 2_300);
        let s = t.summary(2_300);
        assert_eq!(s.per_sec.len(), 2);
        // last bucket covers 1.3 s with 3 chars
        assert!((s.per_sec[1] - 3.0 * 12.0 / 1.3).abs() < 1e-9);
    }
}
