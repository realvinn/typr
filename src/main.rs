//! typr: a tiny typing test that lives inline in your terminal.

mod config;
mod history;
mod palette;
mod screen;
mod term;
mod text;
mod theme;
mod typing;
mod ui;
mod words;

use config::Config;
use history::{Entry, Group, History};
use palette::{Action, Menu, Palette};
use screen::{Kind, Screen, Style};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use text::{Source, TextGen, TextOpts};
use theme::THEMES;
use typing::{Key, Mode, Summary, Test};
use words::Rng;

const DEFAULT_MODES: [Mode; 6] = [
    Mode::Time(10),
    Mode::Time(30),
    Mode::Time(60),
    Mode::Words(25),
    Mode::Words(50),
    Mode::Words(100),
];

/// Keys pressed this soon after a test ends are leftovers from typing, not commands.
const GRACE: Duration = Duration::from_millis(500);

const HELP: &str = "\
typr: a tiny typing test that lives in your terminal

usage
  typr [mode] [options]   start a test (default: your saved mode, else 30s)
  typr stats [n]          averages per mode and your last n results (default 20)
  typr themes             list the colour themes

modes
  10  30s  60 ...         timed, in seconds
  25w  50w  w100 ...      a fixed number of words

options
  -g, --full              full screen, centred and roomier (also: typr-g)
  -p, --punctuation       capitals and punctuation
  -n, --numbers           mix in numbers
  --words, --sentences    random words, or real sentences (the default)
  --theme <name>          colour theme for this run (see typr themes)
  --seed <n>              the same text every time

keys
  just start typing       the timer starts on your first key
  tab                     restart with new text
  shift-tab               repeat the same text
  esc  or  ctrl-p         command menu: mode, text, punctuation, numbers, theme...
  ← →                     previous / next mode
  ctrl-w, opt-⌫, ctrl-⌫   delete the whole word
  ctrl-c                  quit
  after a test            tab next · shift-tab repeat · l log · q quit

wpm counts characters of correctly typed words (plus spaces) / 5 per minute.
raw counts every keystroke. accuracy is correct keystrokes / all keystrokes.
consistency is how even your speed was from second to second.
settings: $XDG_CONFIG_HOME/typr/config (default ~/.config)
results:  $XDG_DATA_HOME/typr/history.tsv (default ~/.local/share)
";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Test,
    Result,
    Log,
}

pub struct Outcome {
    pub summary: Summary,
    pub prev_best: Option<f64>,
    pub prev_avg: Option<f64>,
    pub saved: Result<(), String>,
}

pub struct App {
    /// Full-screen (`-g`) instead of inline.
    pub full: bool,
    pub truecolor: bool,
    pub modes: Vec<Mode>,
    pub mode: usize,
    pub opts: TextOpts,
    pub theme: usize,
    pub test: Test,
    /// The seed of the current text, so shift-tab can repeat it.
    seed: u64,
    pub start: Option<Instant>,
    pub view: View,
    log_return: View,
    pub result: Option<Outcome>,
    pub history: History,
    pub palette: Option<Palette>,
    config: Config,
    finished_at: Option<Instant>,
    rng: Rng,
}

impl App {
    fn new(
        modes: Vec<Mode>,
        mode: usize,
        opts: TextOpts,
        theme: usize,
        history: History,
        config: Config,
        mut rng: Rng,
    ) -> App {
        let seed = rng.next_u64();
        App {
            full: false,
            truecolor: false,
            test: Test::new(modes[mode], TextGen::new(opts, seed)),
            seed,
            modes,
            mode,
            opts,
            theme,
            start: None,
            view: View::Test,
            log_return: View::Test,
            result: None,
            history,
            palette: None,
            config,
            finished_at: None,
            rng,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.start.map_or(0, |s| s.elapsed().as_millis() as u64)
    }

    pub fn group(&self) -> Group {
        Group {
            mode: self.modes[self.mode],
            tags: self.opts.tags(),
        }
    }

    fn load_test(&mut self, seed: u64) {
        self.seed = seed;
        self.test = Test::new(self.modes[self.mode], TextGen::new(self.opts, seed));
        self.start = None;
        self.view = View::Test;
    }

    fn new_test(&mut self) {
        let seed = self.rng.next_u64();
        self.load_test(seed);
    }

    fn repeat_test(&mut self) {
        self.load_test(self.seed);
    }

    fn save(&self) {
        // settings are a convenience; a read-only config dir shouldn't stop the test
        let _ = self.config.save();
    }

    fn set_mode(&mut self, i: usize) {
        if i < self.modes.len() {
            self.mode = i;
            self.config.mode = Some(self.modes[i]);
            self.save();
            self.new_test();
        }
    }

    fn shift_mode(&mut self, by: isize) {
        let n = self.modes.len() as isize;
        self.set_mode((self.mode as isize + by).rem_euclid(n) as usize);
    }

    fn toggle_log(&mut self) {
        if self.view == View::Log {
            self.view = self.log_return;
        } else {
            self.log_return = self.view;
            self.view = View::Log;
        }
    }

    /// Returns false when it's time to quit.
    fn handle(&mut self, input: Input) -> bool {
        if self.palette.is_some() {
            return self.handle_palette(input);
        }
        let settling = self.finished_at.is_some_and(|t| t.elapsed() < GRACE);
        if self.view != View::Test && settling && input != Input::Quit {
            return true;
        }
        match (self.view, input) {
            (_, Input::Quit) => return false,
            (_, Input::Esc | Input::Menu) => {
                // a test running behind the menu would keep timing and log menu time as typing
                if self.view == View::Test && self.start.is_some() {
                    self.repeat_test();
                }
                self.palette = Some(Palette::new(self.theme));
            }
            (_, Input::Left) => self.shift_mode(-1),
            (_, Input::Right) => self.shift_mode(1),
            (_, Input::ShiftTab) => self.repeat_test(),
            (View::Test, Input::Tab) => self.new_test(),
            (View::Test, Input::Key(k)) => {
                if self.start.is_none() {
                    if !matches!(k, Key::Char(_)) {
                        return true;
                    }
                    self.start = Some(Instant::now());
                }
                let ms = self.elapsed_ms();
                // keys that were already queued when the time ran out don't count
                if let Mode::Time(t) = self.test.mode
                    && ms >= u64::from(t) * 1000
                {
                    self.finish(u64::from(t) * 1000);
                    return true;
                }
                if self.test.key(k, ms) {
                    self.finish(ms);
                }
            }
            (View::Result | View::Log, Input::Tab | Input::Enter) => self.new_test(),
            (View::Result | View::Log, Input::Key(Key::Char(b'q'))) => return false,
            (View::Result | View::Log, Input::Key(Key::Char(b'l'))) => self.toggle_log(),
            _ => {}
        }
        true
    }

    fn handle_palette(&mut self, input: Input) -> bool {
        let n = palette::items(self).len();
        let Some(p) = self.palette.as_mut() else {
            return true;
        };
        match input {
            Input::Quit => return false,
            Input::Esc => {
                self.theme = p.theme_before;
                if p.menu == Menu::Root {
                    self.palette = None;
                    return true;
                }
                p.menu = Menu::Root;
                p.query.clear();
                p.sel = 0;
            }
            Input::Up | Input::Menu | Input::ShiftTab if n > 0 => p.sel = (p.sel + n - 1) % n,
            Input::Down | Input::CtrlN | Input::Tab if n > 0 => p.sel = (p.sel + 1) % n,
            Input::Key(Key::Char(c)) => {
                p.query.push(c as char);
                p.sel = 0;
            }
            Input::Key(Key::Space) => {
                p.query.push(' ');
                p.sel = 0;
            }
            Input::Key(Key::Back) => {
                if p.query.pop().is_none() && p.menu != Menu::Root {
                    self.theme = p.theme_before;
                    p.menu = Menu::Root;
                }
                p.sel = 0;
            }
            Input::Key(Key::BackWord) => {
                p.query.clear();
                p.sel = 0;
            }
            Input::Enter => {
                let sel = p.sel;
                if let Some(it) = palette::items(self).get(sel) {
                    return self.run(it.action);
                }
            }
            _ => {}
        }
        self.preview();
        true
    }

    /// While browsing themes, show the highlighted one.
    fn preview(&mut self) {
        let Some(p) = &self.palette else { return };
        if p.menu != Menu::Theme {
            return;
        }
        let sel = p.sel;
        if let Some(palette::Item {
            action: Action::Theme(i),
            ..
        }) = palette::items(self).get(sel)
        {
            self.theme = *i;
        }
    }

    /// Runs a menu action. Returns false to quit.
    fn run(&mut self, action: Action) -> bool {
        if let Action::Open(menu) = action {
            let sel = palette::current_index(self, menu);
            if let Some(p) = self.palette.as_mut() {
                p.menu = menu;
                p.query.clear();
                p.sel = sel;
            }
            self.preview();
            return true;
        }
        self.palette = None;
        match action {
            Action::Mode(i) => self.set_mode(i),
            Action::Source(s) => {
                self.opts.source = s;
                self.config.source = Some(s);
                self.save();
                self.new_test();
            }
            Action::Punct => {
                self.opts.punct = !self.opts.punct;
                self.config.punct = Some(self.opts.punct);
                self.save();
                self.new_test();
            }
            Action::Numbers => {
                self.opts.numbers = !self.opts.numbers;
                self.config.numbers = Some(self.opts.numbers);
                self.save();
                self.new_test();
            }
            Action::Theme(i) => {
                self.theme = i;
                self.config.theme = Some(THEMES[i].name.to_string());
                self.save();
            }
            Action::Repeat => self.repeat_test(),
            Action::Restart => self.new_test(),
            Action::Log => {
                if self.view != View::Log {
                    self.toggle_log();
                }
            }
            Action::Quit => return false,
            Action::Open(_) => {}
        }
        true
    }

    /// Ends a timed test once its time is up.
    fn tick(&mut self) {
        if self.view != View::Test || self.start.is_none() {
            return;
        }
        if let Mode::Time(t) = self.test.mode {
            let end = u64::from(t) * 1000;
            if self.elapsed_ms() >= end {
                self.finish(end);
            }
        }
    }

    fn finish(&mut self, ms: u64) {
        let summary = self.test.summary(ms);
        let group = Group {
            mode: summary.mode,
            tags: summary.tags.clone(),
        };
        let prev = self.history.stats(&group);
        let saved = self
            .history
            .append(Entry::from_summary(&summary, history::now()))
            .map_err(|e| e.to_string());
        self.result = Some(Outcome {
            summary,
            prev_best: prev.as_ref().map(|p| p.best),
            prev_avg: prev.as_ref().map(|p| p.avg),
            saved,
        });
        self.view = View::Result;
        self.finished_at = Some(Instant::now());
    }

    /// How long to sleep: until the next whole second while a test runs (timer + live wpm), else forever.
    fn timeout(&self) -> Option<u64> {
        if self.view != View::Test {
            return None;
        }
        self.start?;
        let ms = self.elapsed_ms();
        let mut next = (ms / 1000 + 1) * 1000;
        if let Mode::Time(t) = self.test.mode {
            next = next.min(u64::from(t) * 1000);
        }
        Some(next.saturating_sub(ms).max(1))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    Key(Key),
    Tab,
    ShiftTab,
    Enter,
    Left,
    Right,
    Up,
    Down,
    Esc,
    /// ctrl-p: open the command menu (or move up inside it)
    Menu,
    /// ctrl-n: move down inside the command menu
    CtrlN,
    Quit,
    Other,
}

/// Turns raw terminal bytes into inputs. Handles arrows (CSI and SS3), shift-tab, alt-backspace and lone Esc.
fn parse_input(b: &[u8], out: &mut Vec<Input>) {
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        i += 1;
        out.push(match c {
            0x1b => match b.get(i) {
                None => Input::Esc,
                Some(b'[' | b'O') => {
                    i += 1;
                    let mut fin = 0;
                    while let Some(&x) = b.get(i) {
                        i += 1;
                        if (0x40..=0x7e).contains(&x) {
                            fin = x;
                            break;
                        }
                    }
                    match fin {
                        b'A' => Input::Up,
                        b'B' => Input::Down,
                        b'C' => Input::Right,
                        b'D' => Input::Left,
                        b'Z' => Input::ShiftTab,
                        _ => Input::Other,
                    }
                }
                Some(0x7f | 0x08) => {
                    i += 1;
                    Input::Key(Key::BackWord)
                }
                Some(0x1b) => Input::Esc,
                Some(_) => {
                    i += 1;
                    Input::Other
                }
            },
            0x03 | 0x04 => Input::Quit,
            0x10 => Input::Menu,
            0x0e => Input::CtrlN,
            b'\t' => Input::Tab,
            b'\r' | b'\n' => Input::Enter,
            0x7f => Input::Key(Key::Back),
            0x08 | 0x17 => Input::Key(Key::BackWord),
            b' ' => Input::Key(Key::Space),
            0x21..=0x7e => Input::Key(Key::Char(c)),
            _ => Input::Other,
        });
    }
}

/// What the command line asked for (only for this run; the menu is what saves settings).
#[derive(Default)]
struct Cli {
    mode: Option<Mode>,
    seed: Option<u64>,
    full: bool,
    theme: Option<usize>,
    source: Option<Source>,
    punct: bool,
    numbers: bool,
}

fn main() -> ExitCode {
    let mut args = std::env::args();
    // `typr-g` (a symlink or copy) is the same as `typr -g`
    let mut cli = Cli {
        full: args
            .next()
            .is_some_and(|a| a.rsplit('/').next() == Some("typr-g")),
        ..Cli::default()
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" | "help" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("typr {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "stats" | "log" => {
                let n = args.next().and_then(|n| n.parse().ok()).unwrap_or(20);
                return stats(n);
            }
            "themes" => return themes(),
            "-g" | "--full" => cli.full = true,
            "-p" | "--punctuation" => cli.punct = true,
            "-n" | "--numbers" => cli.numbers = true,
            "--words" => cli.source = Some(Source::Words),
            "--sentences" => cli.source = Some(Source::Sentences),
            "--theme" => match args.next().as_deref().and_then(theme::find) {
                Some(t) => cli.theme = Some(t),
                None => {
                    let names: Vec<&str> = THEMES.iter().map(|t| t.name).collect();
                    return usage_error(&format!("--theme needs one of: {}", names.join(", ")));
                }
            },
            "--seed" => match args.next().and_then(|s| s.parse().ok()) {
                Some(s) => cli.seed = Some(s),
                None => return usage_error("--seed needs a number"),
            },
            other => match Mode::parse(other) {
                Some(m) => cli.mode = Some(m),
                None => return usage_error(&format!("unknown argument '{other}'")),
            },
        }
    }
    if !term::is_tty(0) || !term::is_tty(1) {
        eprintln!("typr needs an interactive terminal (try `typr stats` for the log)");
        return ExitCode::FAILURE;
    }
    run(cli)
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("typr: {msg}\nrun `typr --help` for usage");
    ExitCode::from(2)
}

/// A printing screen in the saved theme (plain text when stdout isn't a terminal).
fn printer() -> Screen {
    let tty = term::is_tty(1);
    let config = Config::load(Config::default_path());
    let t = config.theme.as_deref().and_then(theme::find).unwrap_or(0);
    let mut scr = Screen::new(Kind::Print, tty);
    scr.set_theme(t, theme::table(&THEMES[t], theme::truecolor()));
    scr.begin(if tty { term::size().0 } else { 200 }, 0, 2);
    scr
}

fn stats(recent: usize) -> ExitCode {
    let h = History::load(History::default_path());
    let mut scr = printer();
    ui::log(&mut scr, &h, recent, history::now());
    if let Some(p) = h.path() {
        scr.nl();
        scr.nl();
        scr.put(Style::Dim, &p.display().to_string());
    }
    term::out(scr.finish(None));
    ExitCode::SUCCESS
}

/// Every theme, each line drawn in its own colours.
fn themes() -> ExitCode {
    let current = Config::load(Config::default_path())
        .theme
        .as_deref()
        .and_then(theme::find)
        .unwrap_or(0);
    let mut scr = printer();
    let tc = theme::truecolor();
    for (i, t) in THEMES.iter().enumerate() {
        if i > 0 {
            scr.nl();
        }
        scr.set_theme(i, theme::table(t, tc));
        scr.put(Style::Accent, if i == current { "› " } else { "  " });
        scr.put(Style::AccentBold, &format!("{:<13}", t.name));
        scr.put(Style::Plain, "typed text ");
        scr.put(Style::Wrong, "t");
        scr.put(Style::Plain, "ypo ");
        scr.put(Style::Dim, "still to type   ");
        scr.put(Style::AccentBold, "87");
        scr.put(Style::Dim, " wpm  ");
        scr.put(Style::AccentBold, "⣠⣴⣾");
        scr.put(Style::AccentDim, "⣿⣿⣿");
        if t.for_light() {
            scr.put(Style::Dim, "  for light terminals");
        }
    }
    scr.set_theme(0, theme::table(&THEMES[0], tc));
    scr.nl();
    scr.nl();
    scr.put(
        Style::Dim,
        "pick one in typr with esc → theme… (it previews live), or run typr --theme <name>",
    );
    term::out(scr.finish(None));
    ExitCode::SUCCESS
}

/// After leaving full screen, one line in normal scrollback so the session isn't lost.
fn print_session_line(app: &App) {
    let Some(o) = &app.result else { return };
    let s = &o.summary;
    let mut scr = Screen::new(Kind::Print, true);
    scr.set_theme(app.theme, theme::table(&THEMES[app.theme], app.truecolor));
    scr.begin(term::size().0, 0, 2);
    scr.put(Style::Dim, "typr ");
    let group = Group {
        mode: s.mode,
        tags: s.tags.clone(),
    };
    scr.put(Style::Accent, &group.label());
    scr.put(Style::Dim, "  ");
    scr.put(Style::AccentBold, &format!("{:.0}", s.wpm));
    scr.put(Style::Dim, " wpm  ");
    scr.put(Style::Bold, &format!("{:.0}%", s.acc));
    scr.put(Style::Dim, " acc  raw ");
    scr.put(Style::Plain, &format!("{:.0}", s.raw));
    if let Some(st) = app.history.stats(&group) {
        scr.put(Style::Dim, "  ·  avg ");
        scr.put(Style::Plain, &format!("{:.0}", st.avg));
        scr.put(Style::Dim, "  best ");
        scr.put(Style::Plain, &format!("{:.0}", st.best));
    }
    term::out(scr.finish(None));
}

fn run(cli: Cli) -> ExitCode {
    let config = Config::load(Config::default_path());
    let history = History::load(History::default_path());
    let wanted = cli
        .mode
        .or(config.mode)
        .or_else(|| history.entries.last().map(|e| e.mode))
        .unwrap_or(Mode::Time(30));
    let mut modes = DEFAULT_MODES.to_vec();
    if !modes.contains(&wanted) {
        modes.push(wanted);
        modes.sort_unstable_by_key(|m| m.sort_key());
    }
    let mode = modes.iter().position(|&m| m == wanted).unwrap_or(0);
    let mut opts = config.opts();
    if let Some(s) = cli.source {
        opts.source = s;
    }
    opts.punct |= cli.punct;
    opts.numbers |= cli.numbers;
    let theme = cli
        .theme
        .or_else(|| config.theme.as_deref().and_then(theme::find))
        .unwrap_or(0);
    let rng = cli.seed.map_or_else(Rng::from_clock, Rng::new);
    let mut app = App::new(modes, mode, opts, theme, history, config, rng);
    app.full = cli.full;
    app.truecolor = theme::truecolor();

    if let Err(e) = term::enable_raw() {
        eprintln!("typr: couldn't set up the terminal: {e}");
        return ExitCode::FAILURE;
    }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        term::restore();
        default_hook(info);
    }));
    if app.full {
        term::enter_alt_screen();
    }
    term::out(b"\x1b[6 q"); // steady bar caret while typing; restored on exit

    let mut scr = Screen::new(if app.full { Kind::Full } else { Kind::Inline }, true);
    let mut buf = [0u8; 512];
    let mut inputs = Vec::with_capacity(64);
    ui::draw(&app, &mut scr, false);
    term::out(scr.bytes());

    'main: loop {
        if term::wait(app.timeout()) {
            let mut n = term::read_input(&mut buf);
            if n == 0 {
                break;
            }
            // a lone Esc might be the start of an arrow key that hasn't fully arrived yet
            if buf[n - 1] == 0x1b && n < buf.len() && term::wait(Some(25)) {
                n += term::read_input(&mut buf[n..]);
            }
            inputs.clear();
            parse_input(&buf[..n], &mut inputs);
            for &input in &inputs {
                if !app.handle(input) {
                    break 'main;
                }
            }
        }
        app.tick();
        term::take_resized();
        ui::draw(&app, &mut scr, false);
        term::out(scr.bytes());
    }

    if app.palette.is_some() {
        // quitting from the menu: don't leave a half-previewed theme or the menu in scrollback
        app.theme = app.palette.take().map_or(app.theme, |p| p.theme_before);
    }
    if app.full {
        term::restore(); // back to the normal screen, exactly as it was
        print_session_line(&app);
    } else {
        if app.view == View::Test {
            term::out(scr.erase());
        } else {
            ui::draw(&app, &mut scr, true);
            term::out(scr.bytes());
            term::out(scr.release());
        }
        term::restore();
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::new(
            DEFAULT_MODES.to_vec(),
            1,
            TextOpts::default(),
            0,
            History::load(None),
            Config::load(None),
            Rng::new(2),
        )
    }

    fn press(a: &mut App, inputs: &[Input]) -> bool {
        inputs.iter().all(|&i| a.handle(i))
    }

    fn type_text(a: &mut App, text: &str) {
        for b in text.bytes() {
            let k = if b == b' ' { Key::Space } else { Key::Char(b) };
            press(a, &[Input::Key(k)]);
        }
    }

    #[test]
    fn keys_drive_modes_tests_and_views() {
        let mut a = app();
        assert_eq!(a.test.mode, Mode::Time(30));
        // arrows switch mode and wrap around
        press(&mut a, &[Input::Left, Input::Left]);
        assert_eq!(a.test.mode, Mode::Words(100));
        press(&mut a, &[Input::Right]);
        assert_eq!(a.test.mode, Mode::Time(10));
        // digits are just text now (numbers mode needs them)
        press(&mut a, &[Input::Key(Key::Char(b'4'))]);
        assert_eq!(a.test.mode, Mode::Time(10));
        assert!(a.start.is_some());
        // tab throws the attempt away; shift-tab brings back the same text
        let first = a.test.words[..5].to_vec();
        press(&mut a, &[Input::Tab]);
        assert!(a.start.is_none() && a.test.keys == 0);
        assert_ne!(a.test.words[..5], first[..]);
        let second = a.test.words[..5].to_vec();
        type_text(&mut a, "abc");
        press(&mut a, &[Input::ShiftTab]);
        assert_eq!(a.test.words[..5], second[..]);
        assert!(a.start.is_none());

        // finish a 25-word test (index 3)
        a.set_mode(3);
        let text = a.test.words.join(" ");
        type_text(&mut a, &text);
        assert_eq!(a.view, View::Result);
        let r = a.result.as_ref().unwrap();
        assert_eq!(r.summary.acc, 100.0);
        assert!(r.summary.missed_words.is_empty());
        assert_eq!(a.history.entries.len(), 1);

        // keys right after the end are ignored; ctrl-c still quits
        assert!(press(
            &mut a,
            &[Input::Key(Key::Char(b'q')), Input::Tab, Input::Esc]
        ));
        assert_eq!(a.view, View::Result);
        assert!(a.palette.is_none());
        a.finished_at = Some(Instant::now() - GRACE);
        press(&mut a, &[Input::Key(Key::Char(b'l'))]);
        assert_eq!(a.view, View::Log);
        press(&mut a, &[Input::Key(Key::Char(b'l'))]);
        assert_eq!(a.view, View::Result);
        // shift-tab on the results repeats the test you just did
        let done = a.test.words.clone();
        press(&mut a, &[Input::ShiftTab]);
        assert_eq!((a.view, &a.test.words), (View::Test, &done));
        assert!(!press(&mut a, &[Input::Quit]));
    }

    #[test]
    fn menu_toggles_settings_and_previews_themes() {
        let mut a = app();
        // esc opens the menu; typing filters it
        press(&mut a, &[Input::Esc]);
        assert!(a.palette.is_some());
        type_text(&mut a, "punc");
        assert_eq!(palette::items(&a).len(), 1);
        press(&mut a, &[Input::Enter]);
        assert!(a.palette.is_none());
        assert!(a.opts.punct);
        assert!(a.test.gen_opts().punct);

        // theme submenu previews as you move, esc puts the old theme back
        press(&mut a, &[Input::Menu]);
        type_text(&mut a, "theme");
        press(&mut a, &[Input::Enter]);
        assert_eq!(a.palette.as_ref().unwrap().menu, Menu::Theme);
        press(&mut a, &[Input::Down, Input::Down]);
        assert_eq!(a.theme, 2);
        press(&mut a, &[Input::Esc]);
        assert_eq!(a.theme, 0, "cancelled preview restores the theme");
        assert_eq!(a.palette.as_ref().unwrap().menu, Menu::Root);
        press(&mut a, &[Input::Esc]);
        assert!(a.palette.is_none());

        // pick one for real
        press(&mut a, &[Input::Esc]);
        type_text(&mut a, "theme");
        press(&mut a, &[Input::Enter]);
        type_text(&mut a, "nord");
        press(&mut a, &[Input::Enter]);
        assert_eq!(THEMES[a.theme].name, "nord");
        assert!(a.palette.is_none());

        // text source and mode from the menu
        press(&mut a, &[Input::Esc]);
        type_text(&mut a, "text");
        press(&mut a, &[Input::Enter]);
        type_text(&mut a, "words");
        press(&mut a, &[Input::Enter]);
        assert_eq!(a.opts.source, Source::Words);
        press(&mut a, &[Input::Esc]);
        type_text(&mut a, "mode");
        press(&mut a, &[Input::Enter, Input::Down, Input::Enter]);
        assert_eq!(a.test.mode, Mode::Time(60));

        // opening the menu mid-test resets it (same text) so menu time isn't timed
        type_text(&mut a, "ab");
        assert!(a.start.is_some());
        let words = a.test.words.clone();
        press(&mut a, &[Input::Esc]);
        assert!(a.start.is_none() && a.test.keys == 0);
        assert_eq!(a.test.words, words);
        press(&mut a, &[Input::Esc]);
        assert!(a.palette.is_none());

        // ctrl-c quits even with the menu open
        press(&mut a, &[Input::Esc]);
        assert!(!press(&mut a, &[Input::Quit]));
    }

    #[test]
    fn parses_keys_and_escape_sequences() {
        use Input::*;
        assert_eq!(
            parse(b"a \x7f\t\x1b[C\x1bOD\x1b\x7f\x17\x1b[Z\x1b[A\x1b[B\x10\x0e\x1b"),
            vec![
                Key(typing::Key::Char(b'a')),
                Key(typing::Key::Space),
                Key(typing::Key::Back),
                Tab,
                Right,
                Left,
                Key(typing::Key::BackWord),
                Key(typing::Key::BackWord),
                ShiftTab,
                Up,
                Down,
                Menu,
                CtrlN,
                Esc,
            ]
        );
        assert_eq!(parse(b"\x1b[1;5C\x03"), vec![Right, Quit]);
        assert_eq!(parse("é".as_bytes()), vec![Other, Other]);
    }

    fn parse(b: &[u8]) -> Vec<Input> {
        let mut v = Vec::new();
        parse_input(b, &mut v);
        v
    }
}
