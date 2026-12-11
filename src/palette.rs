//! The command menu (esc or ctrl-p): type to filter, ↑↓ to choose, enter to run, esc to go back.
//! Picking a theme previews it live; esc puts the old one back.

use crate::App;
use crate::text::Source;
use crate::theme::THEMES;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    Root,
    Mode,
    Text,
    Theme,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Open(Menu),
    Mode(usize),
    Source(Source),
    Punct,
    Numbers,
    Theme(usize),
    Repeat,
    Restart,
    Log,
    Quit,
}

pub struct Item {
    pub label: String,
    pub value: String,
    pub action: Action,
    /// The current setting in a submenu.
    pub current: bool,
}

pub struct Palette {
    pub menu: Menu,
    pub query: String,
    pub sel: usize,
    /// The theme to restore if a preview is cancelled.
    pub theme_before: usize,
}

impl Palette {
    pub fn new(theme: usize) -> Palette {
        Palette {
            menu: Menu::Root,
            query: String::new(),
            sel: 0,
            theme_before: theme,
        }
    }

    pub fn crumb(&self) -> &'static str {
        match self.menu {
            Menu::Root => "",
            Menu::Mode => "mode › ",
            Menu::Text => "text › ",
            Menu::Theme => "theme › ",
        }
    }
}

fn item(label: &str, value: impl Into<String>, action: Action) -> Item {
    Item {
        label: label.into(),
        value: value.into(),
        action,
        current: false,
    }
}

/// Every item in `menu`, before filtering.
fn all(app: &App, menu: Menu) -> Vec<Item> {
    let on = |b: bool| if b { "on" } else { "off" };
    match menu {
        Menu::Root => vec![
            item(
                "mode…",
                app.modes[app.mode].to_string(),
                Action::Open(Menu::Mode),
            ),
            item("text…", app.opts.source.name(), Action::Open(Menu::Text)),
            item("punctuation", on(app.opts.punct), Action::Punct),
            item("numbers", on(app.opts.numbers), Action::Numbers),
            item("theme…", THEMES[app.theme].name, Action::Open(Menu::Theme)),
            item("repeat test", "shift-tab", Action::Repeat),
            item("new test", "tab", Action::Restart),
            item("history log", "l", Action::Log),
            item("quit", "ctrl-c", Action::Quit),
        ],
        Menu::Mode => app
            .modes
            .iter()
            .enumerate()
            .map(|(i, m)| Item {
                current: i == app.mode,
                ..item(&m.to_string(), "", Action::Mode(i))
            })
            .collect(),
        Menu::Text => [
            (Source::Sentences, "real sentences"),
            (Source::Words, "random common words"),
        ]
        .into_iter()
        .map(|(s, about)| Item {
            current: s == app.opts.source,
            ..item(s.name(), about, Action::Source(s))
        })
        .collect(),
        Menu::Theme => THEMES
            .iter()
            .enumerate()
            .map(|(i, t)| Item {
                current: Some(i) == app.palette.as_ref().map(|p| p.theme_before),
                ..item(
                    t.name,
                    if t.for_light() {
                        "for light terminals"
                    } else {
                        ""
                    },
                    Action::Theme(i),
                )
            })
            .collect(),
    }
}

/// The items to show: the open menu filtered by the query (case-insensitive substring).
pub fn items(app: &App) -> Vec<Item> {
    let Some(p) = &app.palette else {
        return Vec::new();
    };
    let q = p.query.to_lowercase();
    all(app, p.menu)
        .into_iter()
        .filter(|it| it.label.to_lowercase().contains(&q))
        .collect()
}

/// Where the selection starts when a submenu opens: on the current setting.
pub fn current_index(app: &App, menu: Menu) -> usize {
    all(app, menu).iter().position(|i| i.current).unwrap_or(0)
}
