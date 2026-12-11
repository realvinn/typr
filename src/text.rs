//! Where the words come from: natural sentences (the default) or random common words, with optional
//! punctuation and numbers. Everything is driven by one seeded RNG, so the same seed and options always
//! give the same text. That's how "repeat test" works, including the extra words a timed test pulls in.

use crate::words::{self, Rng};
use std::collections::VecDeque;
use std::sync::OnceLock;

const SENTENCES: &str = include_str!("sentences.txt");

/// Every sentence in `sentences.txt`, one per line.
pub fn sentences() -> &'static [&'static str] {
    static LIST: OnceLock<Vec<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| {
        SENTENCES
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect()
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Sentences,
    Words,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Sentences => "sentences",
            Source::Words => "words",
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        match s {
            "sentences" | "sentence" | "s" => Some(Source::Sentences),
            "words" | "word" | "w" => Some(Source::Words),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextOpts {
    pub source: Source,
    pub punct: bool,
    pub numbers: bool,
}

impl Default for TextOpts {
    fn default() -> TextOpts {
        TextOpts {
            source: Source::Sentences,
            punct: false,
            numbers: false,
        }
    }
}

impl TextOpts {
    /// Short tag for the history log: results with punctuation or numbers are averaged separately.
    pub fn tags(self) -> String {
        let mut t = String::new();
        if self.punct {
            t.push('p');
        }
        if self.numbers {
            t.push('n');
        }
        t
    }
}

pub struct TextGen {
    pub opts: TextOpts,
    rng: Rng,
    list: &'static [&'static str],
    pending: VecDeque<String>,
    bag: Vec<usize>,
    last_word: &'static str,
}

impl TextGen {
    pub fn new(opts: TextOpts, seed: u64) -> TextGen {
        TextGen {
            opts,
            rng: Rng::new(seed),
            list: words::list(),
            pending: VecDeque::new(),
            bag: Vec::new(),
            last_word: "",
        }
    }

    /// Random words from a fixed list, no punctuation or numbers (for tests).
    #[cfg(test)]
    pub fn from_list(list: &'static [&'static str], seed: u64) -> TextGen {
        let mut g = TextGen::new(
            TextOpts {
                source: Source::Words,
                punct: false,
                numbers: false,
            },
            seed,
        );
        g.list = list;
        g
    }

    pub fn next_word(&mut self) -> String {
        if self.pending.is_empty() {
            self.refill();
        }
        self.pending.pop_front().unwrap_or_default()
    }

    fn refill(&mut self) {
        let chunk: Vec<String> = match (self.opts.source, self.opts.punct) {
            (Source::Sentences, punct) => {
                let s = self.next_sentence();
                s.split_whitespace()
                    .map(|w| if punct { w.to_string() } else { plain(w) })
                    .filter(|w| !w.is_empty())
                    .collect()
            }
            (Source::Words, false) => vec![self.random_word().to_string()],
            (Source::Words, true) => self.pseudo_sentence(),
        };
        for w in chunk {
            // numbers mode slips a number in front of roughly one word in ten
            if self.opts.numbers && self.rng.below(10) == 0 {
                // 1 to 4 digits, equally likely (not almost always four)
                let lo = 10usize.pow(self.rng.below(4) as u32);
                let n = if lo == 1 {
                    self.rng.below(10)
                } else {
                    lo + self.rng.below(lo * 9)
                };
                self.pending.push_back(n.to_string());
            }
            self.pending.push_back(w);
        }
    }

    /// Sentences come out of a shuffled bag, so none repeats until all have been used.
    fn next_sentence(&mut self) -> &'static str {
        let all = sentences();
        if self.bag.is_empty() {
            self.bag = (0..all.len()).collect();
            for i in (1..self.bag.len()).rev() {
                let j = self.rng.below(i + 1);
                self.bag.swap(i, j);
            }
        }
        all[self.bag.pop().unwrap_or(0)]
    }

    fn random_word(&mut self) -> &'static str {
        let mut w = self.list[self.rng.below(self.list.len())];
        // no immediate repeats ("the the")
        while self.list.len() > 1 && w == self.last_word {
            w = self.list[self.rng.below(self.list.len())];
        }
        self.last_word = w;
        w
    }

    /// Random words shaped like a sentence: capital first, a comma now and then, and an end mark.
    fn pseudo_sentence(&mut self) -> Vec<String> {
        let len = 4 + self.rng.below(9);
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let mut w = self.random_word().to_string();
            if i == 0 {
                w[..1].make_ascii_uppercase();
            }
            if i + 1 == len {
                w.push(['.', '.', '.', '?', '!'][self.rng.below(5)]);
            } else if i > 0 && self.rng.below(8) == 0 {
                w.push(',');
            }
            out.push(w);
        }
        out
    }
}

/// Lowercase letters and digits only, for typing without punctuation.
fn plain(w: &str) -> String {
    w.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_opts() -> Vec<TextOpts> {
        let mut v = Vec::new();
        for source in [Source::Sentences, Source::Words] {
            for punct in [false, true] {
                for numbers in [false, true] {
                    v.push(TextOpts {
                        source,
                        punct,
                        numbers,
                    });
                }
            }
        }
        v
    }

    #[test]
    fn sentences_are_typeable_ascii() {
        let s = sentences();
        assert!(s.len() >= 150, "only {} sentences", s.len());
        for line in s {
            assert!(
                line.bytes().all(|b| (0x20..=0x7e).contains(&b)),
                "non-ASCII in {line:?}"
            );
            assert!(!line.contains("  "), "double space in {line:?}");
            assert!(line.ends_with(['.', '?', '!']), "no end mark: {line:?}");
        }
    }

    #[test]
    fn same_seed_same_text_for_every_option() {
        for opts in all_opts() {
            let (mut a, mut b) = (TextGen::new(opts, 42), TextGen::new(opts, 42));
            let wa: Vec<String> = (0..300).map(|_| a.next_word()).collect();
            let wb: Vec<String> = (0..300).map(|_| b.next_word()).collect();
            assert_eq!(wa, wb, "{opts:?}");
            assert!(wa.iter().all(|w| !w.is_empty() && !w.contains(' ')));
            let mut c = TextGen::new(opts, 43);
            let wc: Vec<String> = (0..300).map(|_| c.next_word()).collect();
            assert_ne!(wa, wc, "different seeds should differ: {opts:?}");
        }
    }

    #[test]
    fn options_shape_the_text() {
        let plain_sentences: Vec<String> = {
            let mut g = TextGen::new(TextOpts::default(), 1);
            (0..200).map(|_| g.next_word()).collect()
        };
        assert!(
            plain_sentences
                .iter()
                .all(|w| w.bytes().all(|b| b.is_ascii_lowercase()))
        );

        let mut g = TextGen::new(
            TextOpts {
                punct: true,
                ..TextOpts::default()
            },
            1,
        );
        let words: Vec<String> = (0..200).map(|_| g.next_word()).collect();
        assert!(words.iter().any(|w| w.ends_with('.')));
        assert!(
            words
                .iter()
                .any(|w| w.starts_with(|c: char| c.is_ascii_uppercase()))
        );

        let mut g = TextGen::new(
            TextOpts {
                numbers: true,
                ..TextOpts::default()
            },
            1,
        );
        let words: Vec<String> = (0..300).map(|_| g.next_word()).collect();
        let nums = words
            .iter()
            .filter(|w| w.bytes().all(|b| b.is_ascii_digit()))
            .count();
        assert!((10..=60).contains(&nums), "{nums} numbers in 300 words");
    }

    #[test]
    fn sentences_read_in_order() {
        // the first words of a sentence stream are a real sentence from the file, lowercased
        let mut g = TextGen::new(TextOpts::default(), 9);
        let first: Vec<String> = (0..4).map(|_| g.next_word()).collect();
        let joined = first.join(" ");
        assert!(
            sentences()
                .iter()
                .any(|s| plain_line(s).starts_with(&joined)),
            "{joined:?} isn't the start of any sentence"
        );
    }

    fn plain_line(s: &str) -> String {
        s.split_whitespace()
            .map(plain)
            .collect::<Vec<_>>()
            .join(" ")
    }
}
