//! The results log: one TSV line per finished test, appended to a plain text file you can read or grep.
//!
//! Columns: ts mode wpm raw acc secs correct wrong extra missed [consistency tags]
//! The last two came later and are optional, so older lines still load. `tags` marks text options that
//! change your speed ("p" punctuation, "n" numbers); those results are averaged separately.

use crate::typing::{Mode, Summary};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const HEADER: &str =
    "# ts\tmode\twpm\traw\tacc\tsecs\tcorrect\twrong\textra\tmissed\tconsistency\ttags\n";

/// Results are compared within a group: the same mode with the same text options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub mode: Mode,
    pub tags: String,
}

impl Group {
    /// "30s", or "30s+p" with punctuation, "30s+pn" with punctuation and numbers.
    pub fn label(&self) -> String {
        if self.tags.is_empty() {
            self.mode.to_string()
        } else {
            format!("{}+{}", self.mode, self.tags)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub ts: u64,
    pub mode: Mode,
    pub wpm: f64,
    pub raw: f64,
    pub acc: f64,
    pub secs: f64,
    pub correct: u32,
    pub wrong: u32,
    pub extra: u32,
    pub missed: u32,
    pub consistency: Option<f64>,
    pub tags: String,
}

impl Entry {
    pub fn from_summary(s: &Summary, ts: u64) -> Entry {
        Entry {
            ts,
            mode: s.mode,
            wpm: s.wpm,
            raw: s.raw,
            acc: s.acc,
            secs: s.secs,
            correct: s.correct,
            wrong: s.wrong,
            extra: s.extra,
            missed: s.missed,
            consistency: Some(s.consistency),
            tags: s.tags.clone(),
        }
    }

    pub fn group(&self) -> Group {
        Group {
            mode: self.mode,
            tags: self.tags.clone(),
        }
    }

    fn to_line(&self) -> String {
        format!(
            "{}\t{}\t{:.1}\t{:.1}\t{:.1}\t{:.2}\t{}\t{}\t{}\t{}\t{:.1}\t{}\n",
            self.ts,
            self.mode,
            self.wpm,
            self.raw,
            self.acc,
            self.secs,
            self.correct,
            self.wrong,
            self.extra,
            self.missed,
            self.consistency.unwrap_or(0.0),
            self.tags
        )
    }

    fn parse(line: &str) -> Option<Entry> {
        let f: Vec<&str> = line.split('\t').map(str::trim).collect();
        let num = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok());
        let count = |i: usize| num(i).unwrap_or(0.0) as u32;
        Some(Entry {
            ts: f.first()?.parse().ok()?,
            mode: Mode::parse(f.get(1)?)?,
            wpm: num(2)?,
            raw: num(3)?,
            acc: num(4)?,
            secs: num(5).unwrap_or(0.0),
            correct: count(6),
            wrong: count(7),
            extra: count(8),
            missed: count(9),
            consistency: num(10),
            tags: f
                .get(11)
                .map(|t| t.chars().filter(|c| matches!(c, 'p' | 'n')).collect())
                .unwrap_or_default(),
        })
    }
}

pub struct Stats {
    pub count: usize,
    pub avg: f64,
    pub best: f64,
    pub last10: f64,
    pub acc: f64,
}

impl Stats {
    fn of<'a>(entries: impl DoubleEndedIterator<Item = &'a Entry> + Clone) -> Option<Stats> {
        let count = entries.clone().count();
        if count == 0 {
            return None;
        }
        let n = count as f64;
        let recent = count.min(10);
        Some(Stats {
            count,
            avg: entries.clone().map(|e| e.wpm).sum::<f64>() / n,
            best: entries.clone().map(|e| e.wpm).fold(0.0, f64::max),
            last10: entries
                .clone()
                .rev()
                .take(recent)
                .map(|e| e.wpm)
                .sum::<f64>()
                / recent as f64,
            acc: entries.map(|e| e.acc).sum::<f64>() / n,
        })
    }
}

pub struct History {
    path: Option<PathBuf>,
    pub entries: Vec<Entry>,
}

impl History {
    /// `$XDG_DATA_HOME/typr/history.tsv`, else `~/.local/share/typr/history.tsv`.
    pub fn default_path() -> Option<PathBuf> {
        let base = env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(base.join("typr").join("history.tsv"))
    }

    pub fn load(path: Option<PathBuf>) -> History {
        let text = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default();
        History {
            path,
            entries: parse_all(&text),
        }
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// Adds the entry in memory, then appends it to the file.
    pub fn append(&mut self, e: Entry) -> io::Result<()> {
        let line = e.to_line();
        self.entries.push(e);
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        if f.metadata()?.len() == 0 {
            f.write_all(HEADER.as_bytes())?;
        }
        f.write_all(line.as_bytes())
    }

    pub fn stats(&self, g: &Group) -> Option<Stats> {
        Stats::of(
            self.entries
                .iter()
                .filter(|e| e.mode == g.mode && e.tags == g.tags),
        )
    }

    pub fn overall(&self) -> Option<Stats> {
        Stats::of(self.entries.iter())
    }

    /// The last `n` wpm results for a group, oldest first.
    pub fn recent_wpm(&self, g: &Group, n: usize) -> Vec<f64> {
        let mut v: Vec<f64> = self
            .entries
            .iter()
            .rev()
            .filter(|e| e.mode == g.mode && e.tags == g.tags)
            .take(n)
            .map(|e| e.wpm)
            .collect();
        v.reverse();
        v
    }

    /// Every group that has results: timed first, then by size, plain before tagged.
    pub fn groups(&self) -> Vec<Group> {
        let mut g: Vec<Group> = self.entries.iter().map(Entry::group).collect();
        g.sort_by(|a, b| (a.mode.sort_key(), &a.tags).cmp(&(b.mode.sort_key(), &b.tags)));
        g.dedup();
        g
    }
}

fn parse_all(text: &str) -> Vec<Entry> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(Entry::parse)
        .collect()
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// "just now", "5m ago", "3h ago", "2d ago", "4mo ago".
pub fn ago(secs: u64) -> String {
    match secs {
        0..60 => "just now".into(),
        60..3_600 => format!("{}m ago", secs / 60),
        3_600..86_400 => format!("{}h ago", secs / 3_600),
        86_400..2_592_000 => format!("{}d ago", secs / 86_400),
        _ => format!("{}mo ago", secs / 2_592_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(ts: u64, mode: Mode, wpm: f64) -> Entry {
        Entry {
            ts,
            mode,
            wpm,
            raw: wpm + 5.0,
            acc: 95.0,
            secs: 30.0,
            correct: 100,
            wrong: 3,
            extra: 1,
            missed: 2,
            consistency: Some(80.0),
            tags: String::new(),
        }
    }

    fn group(mode: Mode, tags: &str) -> Group {
        Group {
            mode,
            tags: tags.into(),
        }
    }

    #[test]
    fn lines_round_trip_and_junk_is_skipped() {
        let mut e = entry(1_700_000_000, Mode::Words(100), 87.5);
        e.tags = "pn".into();
        let text = format!("{HEADER}{}garbage line\n\n{}", e.to_line(), e.to_line());
        let all = parse_all(&text);
        assert_eq!(all, vec![e.clone(), e]);
    }

    #[test]
    fn old_ten_column_lines_still_load() {
        // a real line written by the first version
        let old = "# ts\tmode\twpm\traw\tacc\tsecs\tcorrect\twrong\textra\tmissed\n\
                   1796098774\t10s\t109.2\t114.0\t95.8\t10.00\t75\t0\t0\t0\n";
        let h = parse_all(old);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].wpm, 109.2);
        assert_eq!(h[0].consistency, None);
        assert_eq!(h[0].group(), group(Mode::Time(10), ""));
    }

    #[test]
    fn appends_to_disk_with_one_header() {
        let dir = env::temp_dir().join(format!("typr-test-{}", std::process::id()));
        let path = dir.join("nested").join("history.tsv");
        let _ = fs::remove_dir_all(&dir);
        let mut h = History::load(Some(path.clone()));
        assert!(h.entries.is_empty());
        h.append(entry(1, Mode::Time(30), 80.0)).unwrap();
        h.append(entry(2, Mode::Time(30), 90.0)).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches('#').count(), 1);
        assert_eq!(History::load(Some(path)).entries.len(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stats_per_group() {
        let mut h = History::load(None);
        for i in 0..12 {
            h.append(entry(i, Mode::Time(30), 50.0 + i as f64)).unwrap();
        }
        h.append(entry(99, Mode::Time(10), 120.0)).unwrap();
        let mut p = entry(100, Mode::Time(30), 40.0);
        p.tags = "p".into();
        h.append(p).unwrap();

        let s = h.stats(&group(Mode::Time(30), "")).unwrap();
        assert_eq!(s.count, 12, "punctuation results are kept apart");
        assert!((s.avg - 55.5).abs() < 1e-9);
        assert_eq!(s.best, 61.0);
        assert!((s.last10 - 56.5).abs() < 1e-9);
        assert_eq!(h.stats(&group(Mode::Time(30), "p")).unwrap().count, 1);
        assert!(h.stats(&group(Mode::Words(25), "")).is_none());
        assert_eq!(
            h.groups(),
            vec![
                group(Mode::Time(10), ""),
                group(Mode::Time(30), ""),
                group(Mode::Time(30), "p")
            ]
        );
        assert_eq!(group(Mode::Time(30), "pn").label(), "30s+pn");
        assert_eq!(
            h.recent_wpm(&group(Mode::Time(30), ""), 3),
            vec![59.0, 60.0, 61.0]
        );
        assert_eq!(h.overall().unwrap().count, 14);
    }

    #[test]
    fn relative_times() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(125), "2m ago");
        assert_eq!(ago(7_200), "2h ago");
        assert_eq!(ago(3 * 86_400), "3d ago");
    }
}
