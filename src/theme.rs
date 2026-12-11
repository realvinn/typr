//! Colour themes. They only ever change *text* colours; the terminal's own background is never painted.
//!
//! `terminal` (the default) uses the 16 ANSI colours, so your terminal theme decides how it looks.
//! The others use 24-bit colour when the terminal supports it, else the nearest of the 256 xterm colours.

use crate::screen::STYLES;
use std::env;

pub enum Palette {
    /// The terminal's own 16 colours.
    Ansi,
    /// No colour at all: bold, dim and underline only.
    Mono,
    Rgb {
        /// Accent: caret line, timer, wpm, chart, the current mode.
        main: u32,
        /// Untyped words, labels, hints.
        sub: u32,
        /// Correctly typed letters and plain numbers.
        text: u32,
        error: u32,
        good: u32,
    },
}

pub struct Theme {
    pub name: &'static str,
    pub palette: Palette,
}

const fn rgb(main: u32, sub: u32, text: u32, error: u32, good: u32) -> Palette {
    Palette::Rgb {
        main,
        sub,
        text,
        error,
        good,
    }
}

pub const THEMES: &[Theme] = &[
    Theme {
        name: "terminal",
        palette: Palette::Ansi,
    },
    Theme {
        name: "mono",
        palette: Palette::Mono,
    },
    Theme {
        name: "nord",
        palette: rgb(0x88c0d0, 0x616e88, 0xeceff4, 0xbf616a, 0xa3be8c),
    },
    Theme {
        name: "dracula",
        palette: rgb(0xbd93f9, 0x6272a4, 0xf8f8f2, 0xff5555, 0x50fa7b),
    },
    Theme {
        name: "gruvbox",
        palette: rgb(0xfabd2f, 0x928374, 0xebdbb2, 0xfb4934, 0xb8bb26),
    },
    Theme {
        name: "catppuccin",
        palette: rgb(0xcba6f7, 0x6c7086, 0xcdd6f4, 0xf38ba8, 0xa6e3a1),
    },
    Theme {
        name: "rose pine",
        palette: rgb(0xebbcba, 0x6e6a86, 0xe0def4, 0xeb6f92, 0x9ccfd8),
    },
    Theme {
        name: "tokyo night",
        palette: rgb(0x7aa2f7, 0x565f89, 0xc0caf5, 0xf7768e, 0x9ece6a),
    },
    Theme {
        name: "everforest",
        palette: rgb(0xa7c080, 0x7a8478, 0xd3c6aa, 0xe67e80, 0x83c092),
    },
    Theme {
        name: "solarized",
        palette: rgb(0xb58900, 0x657b83, 0x93a1a1, 0xdc322f, 0x859900),
    },
    Theme {
        name: "ember",
        palette: rgb(0xff8c42, 0x6f6a66, 0xece6df, 0xff5d73, 0x9bd17a),
    },
    Theme {
        name: "matcha",
        palette: rgb(0x9cc57e, 0x66705f, 0xe4e9d6, 0xe5737a, 0x9cc57e),
    },
    Theme {
        name: "ocean",
        palette: rgb(0x4fd1c5, 0x56708a, 0xd7e6f2, 0xff6b81, 0x7ee787),
    },
    Theme {
        name: "sakura",
        palette: rgb(0xf2a7c3, 0x7f6d7a, 0xf3e9ef, 0xff6188, 0xa9dc76),
    },
    Theme {
        name: "paper",
        palette: rgb(0xb5651d, 0x9e9e9e, 0x2b2b2b, 0xd32f2f, 0x2e7d32),
    },
];

impl Theme {
    /// Themes with dark text are made for light terminal backgrounds.
    pub fn for_light(&self) -> bool {
        match self.palette {
            Palette::Rgb { text, .. } => {
                let (r, g, b) = ((text >> 16) & 0xff, (text >> 8) & 0xff, text & 0xff);
                r * 299 + g * 587 + b * 114 < 128_000
            }
            _ => false,
        }
    }
}

/// Finds a theme by name, ignoring case, spaces, dashes and underscores ("rose-pine" = "rose pine").
pub fn find(name: &str) -> Option<usize> {
    let key = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let want = key(name);
    THEMES.iter().position(|t| key(t.name) == want)
}

/// Does this terminal do 24-bit colour? `COLORTERM` is the standard signal; a few terminals are known to.
/// Apple Terminal gets the 256-colour fallback unless `COLORTERM` says otherwise.
pub fn truecolor() -> bool {
    if let Ok(v) = env::var("COLORTERM")
        && (v == "truecolor" || v == "24bit")
    {
        return true;
    }
    matches!(
        env::var("TERM_PROGRAM").as_deref(),
        Ok("iTerm.app" | "WezTerm" | "ghostty" | "vscode" | "Hyper" | "rio")
    )
}

/// One SGR escape per `Style`, in `Style` order:
/// Plain, Dim, Bold, Accent, AccentBold, AccentDim, Wrong, Faded, Good.
pub fn table(theme: &Theme, truecolor: bool) -> [String; STYLES] {
    let s = |v: &str| format!("\x1b[{v}m");
    match theme.palette {
        Palette::Ansi => [
            s("0"),
            s("0;2"),
            s("0;1"),
            s("0;33"),
            s("0;1;33"),
            s("0;2;33"),
            s("0;31"),
            s("0;2;31"),
            s("0;32"),
        ],
        Palette::Mono => [
            s("0"),
            s("0;2"),
            s("0;1"),
            s("0;1"),
            s("0;1"),
            s("0;2"),
            s("0;4"),
            s("0;2;4"),
            s("0;1"),
        ],
        Palette::Rgb {
            main,
            sub,
            text,
            error,
            good,
        } => {
            let fg = |c: u32| fg(c, truecolor);
            [
                s(&format!("0;{}", fg(text))),
                s(&format!("0;{}", fg(sub))),
                s(&format!("0;1;{}", fg(text))),
                s(&format!("0;{}", fg(main))),
                s(&format!("0;1;{}", fg(main))),
                s(&format!("0;2;{}", fg(main))),
                s(&format!("0;{}", fg(error))),
                s(&format!("0;2;{}", fg(error))),
                s(&format!("0;{}", fg(good))),
            ]
        }
    }
}

fn fg(c: u32, truecolor: bool) -> String {
    let (r, g, b) = ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff);
    if truecolor {
        format!("38;2;{r};{g};{b}")
    } else {
        format!("38;5;{}", to_256(r, g, b))
    }
}

/// Nearest xterm-256 colour: the closer of the 6×6×6 cube and the 24-step grey ramp.
fn to_256(r: u32, g: u32, b: u32) -> u32 {
    const LEVELS: [u32; 6] = [0, 95, 135, 175, 215, 255];
    let near = |v: u32| (0..6).min_by_key(|&i| LEVELS[i].abs_diff(v)).unwrap_or(0);
    let (ri, gi, bi) = (near(r), near(g), near(b));
    let dist = |a: (u32, u32, u32)| {
        let d = |x: u32, y: u32| x.abs_diff(y).pow(2);
        d(a.0, r) + d(a.1, g) + d(a.2, b)
    };
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let avg = (r + g + b) / 3;
    let gi_ = (avg.saturating_sub(8) / 10).min(23);
    let grey = 8 + gi_ * 10;
    if dist((grey, grey, grey)) < dist(cube) {
        232 + gi_
    } else {
        16 + 36 * ri as u32 + 6 * gi as u32 + bi as u32
    }
}

/// True if an output stream sets a background colour anywhere (48;…, 40–47, 100–107),
/// reading `38;2;r;g;b` and `38;5;n` as single units so colour values aren't mistaken for codes.
#[cfg(test)]
pub fn has_background(out: &str) -> bool {
    let mut rest = out;
    while let Some(i) = rest.find("\x1b[") {
        rest = &rest[i + 2..];
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == ';'));
        let Some(end) = end else { break };
        if rest.as_bytes()[end] == b'm' {
            let codes: Vec<u32> = rest[..end]
                .split(';')
                .filter_map(|p| p.parse().ok())
                .collect();
            let mut k = 0;
            while k < codes.len() {
                match codes[k] {
                    38 => k += if codes.get(k + 1) == Some(&2) { 5 } else { 3 },
                    48 | 40..=47 | 100..=107 => return true,
                    _ => k += 1,
                }
            }
        }
        rest = &rest[end..];
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_findable() {
        for (i, t) in THEMES.iter().enumerate() {
            assert_eq!(find(t.name), Some(i));
        }
        assert_eq!(find("Rose-Pine"), find("rose pine"));
        assert_eq!(find("nope"), None);
        assert_eq!(THEMES[0].name, "terminal");
        let light: Vec<&str> = THEMES
            .iter()
            .filter(|t| t.for_light())
            .map(|t| t.name)
            .collect();
        assert_eq!(light, ["paper"]);
    }

    #[test]
    fn no_theme_ever_sets_a_background() {
        for t in THEMES {
            for tc in [true, false] {
                let all = table(t, tc).concat();
                assert!(!has_background(&all), "{} paints a background", t.name);
            }
        }
        // and the checker itself works
        assert!(has_background("\x1b[0;41m"));
        assert!(has_background("\x1b[48;2;1;2;3m"));
        assert!(!has_background("\x1b[0;38;2;40;140;40m"));
        assert!(!has_background("\x1b[38;5;45m"));
    }

    #[test]
    fn terminal_theme_is_unchanged_ansi() {
        let t = table(&THEMES[0], true);
        assert_eq!(t[0], "\x1b[0m");
        assert_eq!(t[3], "\x1b[0;33m");
        assert_eq!(t[6], "\x1b[0;31m");
    }

    #[test]
    fn colour_fallbacks() {
        assert_eq!(to_256(0, 0, 0), 16);
        assert_eq!(to_256(255, 255, 255), 231);
        assert_eq!(to_256(128, 128, 128), 244);
        assert_eq!(fg(0x88c0d0, true), "38;2;136;192;208");
        assert!(fg(0x88c0d0, false).starts_with("38;5;"));
    }
}
