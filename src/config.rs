//! Remembered settings: `$XDG_CONFIG_HOME/typr/config` (default `~/.config/typr/config`).
//! Plain `key = value` lines. Only what you change in the menu or with ←/→ gets saved; command-line flags
//! apply to that run only.

use crate::text::{Source, TextOpts};
use crate::typing::Mode;
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

#[derive(Default)]
pub struct Config {
    path: Option<PathBuf>,
    pub theme: Option<String>,
    pub mode: Option<Mode>,
    pub source: Option<Source>,
    pub punct: Option<bool>,
    pub numbers: Option<bool>,
}

impl Config {
    pub fn default_path() -> Option<PathBuf> {
        let base = env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("typr").join("config"))
    }

    pub fn load(path: Option<PathBuf>) -> Config {
        let text = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default();
        let mut c = Config::parse(&text);
        c.path = path;
        c
    }

    fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let flag = matches!(v, "on" | "true" | "yes" | "1");
            match k {
                "theme" => c.theme = Some(v.to_string()),
                "mode" => c.mode = Mode::parse(v),
                "text" => c.source = Source::parse(v),
                "punctuation" => c.punct = Some(flag),
                "numbers" => c.numbers = Some(flag),
                _ => {}
            }
        }
        c
    }

    /// The text options to start with.
    pub fn opts(&self) -> TextOpts {
        let d = TextOpts::default();
        TextOpts {
            source: self.source.unwrap_or(d.source),
            punct: self.punct.unwrap_or(d.punct),
            numbers: self.numbers.unwrap_or(d.numbers),
        }
    }

    fn render(&self) -> String {
        let mut out = String::from("# typr settings (changed from the esc menu)\n");
        let on = |b: bool| if b { "on" } else { "off" };
        if let Some(t) = &self.theme {
            out += &format!("theme = {t}\n");
        }
        if let Some(m) = self.mode {
            out += &format!("mode = {m}\n");
        }
        if let Some(s) = self.source {
            out += &format!("text = {}\n", s.name());
        }
        if let Some(p) = self.punct {
            out += &format!("punctuation = {}\n", on(p));
        }
        if let Some(n) = self.numbers {
            out += &format!("numbers = {}\n", on(n));
        }
        out
    }

    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, self.render())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_ignores_junk() {
        let c = Config::parse(
            "# hi\ntheme = rose pine\nmode = 100w\ntext = words\npunctuation = on\nnumbers = off\nbogus\nx = y\n",
        );
        assert_eq!(c.theme.as_deref(), Some("rose pine"));
        assert_eq!(c.mode, Some(Mode::Words(100)));
        let o = c.opts();
        assert_eq!((o.source, o.punct, o.numbers), (Source::Words, true, false));
        let again = Config::parse(&c.render());
        assert_eq!(again.render(), c.render());
    }

    #[test]
    fn empty_config_means_defaults() {
        let c = Config::parse("");
        assert_eq!(c.opts(), TextOpts::default());
        assert!(c.theme.is_none() && c.mode.is_none());
    }

    #[test]
    fn saves_to_disk() {
        let dir = env::temp_dir().join(format!("typr-config-test-{}", std::process::id()));
        let path = dir.join("typr").join("config");
        let mut c = Config::load(Some(path.clone()));
        c.theme = Some("nord".into());
        c.save().unwrap();
        assert_eq!(Config::load(Some(path)).theme.as_deref(), Some("nord"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
