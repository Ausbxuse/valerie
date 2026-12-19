//! The settings sheet's model, as iter-864's sheet laid it out with the settings this app reads:
//! pages of groups of rows, each row a setting (its place in config.toml, the variable that wins
//! over it, its default and control), and stepping a row's value. Pure: no gpui, no I/O.

/// A row's control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    /// A segmented control: (value in the file, label).
    Choice(&'static [(&'static str, &'static str)]),
    Switch,
    /// A bounded number on a track, shown as a percentage.
    Slider {
        min: f32,
        max: f32,
    },
    /// − value + : whole seconds from 0 to `max` in iter-864's steps (100 s over a range of
    /// 500 or more, else 1), `zero` naming 0.
    Seconds {
        max: u32,
        zero: &'static str,
    },
}

/// h / l move a slider by this.
const STEP: f32 = 0.05;

/// One setting: a row on the sheet.
pub struct Setting {
    pub table: &'static str,
    pub key: &'static str,
    /// The variable that wins over the file (the row is then locked).
    pub env: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub default: &'static str,
    pub control: Control,
}

pub struct Group {
    pub title: Option<&'static str>,
    pub desc: Option<&'static str>,
    pub rows: &'static [Setting],
}

/// A sidebar page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Appearance,
    Glass,
    Browser,
    Terminal,
    Keys,
}

pub const PAGES: [Page; 5] = [
    Page::Appearance,
    Page::Glass,
    Page::Browser,
    Page::Terminal,
    Page::Keys,
];

use super::rows::{APPEARANCE, BROWSER_PAGE, GLASS_PAGE, TERMINAL_PAGE};

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Appearance => "Appearance",
            Page::Glass => "Glass",
            Page::Browser => "Browser and media",
            Page::Terminal => "Terminal",
            Page::Keys => "Keys",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Appearance => "s-sun",
            Page::Glass => "s-layers",
            Page::Browser => "s-eye",
            Page::Terminal => "terminal",
            Page::Keys => "keyboard",
        }
    }

    /// A separator above it in the sidebar (the old sheet's sections: look, places, keys).
    pub fn sep(self) -> bool {
        matches!(self, Page::Browser | Page::Keys)
    }

    /// The page's groups (Keys draws its own table).
    pub fn groups(self) -> &'static [Group] {
        match self {
            Page::Appearance => APPEARANCE,
            Page::Glass => GLASS_PAGE,
            Page::Browser => BROWSER_PAGE,
            Page::Terminal => TERMINAL_PAGE,
            Page::Keys => &[],
        }
    }

    /// Every row of the page, in order (j/k walk them across groups).
    pub fn rows(self) -> impl Iterator<Item = &'static Setting> {
        self.groups().iter().flat_map(|g| g.rows.iter())
    }

    /// Tab / J: the next page (wrapping); Shift-Tab / K: the one before.
    pub fn step(self, by: isize) -> Page {
        let i = PAGES.iter().position(|p| *p == self).unwrap_or(0) as isize;
        PAGES[(i + by).rem_euclid(PAGES.len() as isize) as usize]
    }
}

/// Every setting on the sheet.
pub fn all() -> impl Iterator<Item = &'static Setting> {
    PAGES.iter().flat_map(|p| p.rows())
}

impl Setting {
    /// Its name in config.toml: `ui.scale`.
    pub fn path(&self) -> String {
        match self.table {
            "" => self.key.into(),
            t => format!("{t}.{}", self.key),
        }
    }

    /// The value as compared: the file's or the variable's (None: the default), quotes, case
    /// and blanks dropped, synonyms folded.
    pub fn shown(&self, value: Option<&str>) -> String {
        let v = value.unwrap_or(self.default);
        let v = v.trim().trim_matches('"').to_ascii_lowercase();
        match (self.control, v.as_str()) {
            (Control::Choice(_), "blur" | "on" | "true") if self.key == "mode" => {
                "compositor".into()
            }
            (Control::Switch, "1" | "on" | "yes") => "true".into(),
            (Control::Slider { .. } | Control::Seconds { .. }, n) => {
                n.parse::<f32>().map_or(v.clone(), |f| f.to_string())
            }
            _ => v,
        }
    }

    pub fn on(&self, value: Option<&str>) -> bool {
        self.shown(value) == "true"
    }

    pub fn number(&self, value: Option<&str>) -> f32 {
        let d = self.default.parse().unwrap_or(0.0);
        self.shown(value).parse().unwrap_or(d)
    }

    /// The index of the shown choice (unknown: the default's, else the first).
    pub fn index(&self, value: Option<&str>) -> usize {
        let Control::Choice(values) = self.control else {
            return 0;
        };
        let v = self.shown(value);
        let at = |w: &str| values.iter().position(|(f, _)| *f == w);
        at(&v).or_else(|| at(self.default)).unwrap_or(0)
    }

    /// h / l (`by` −1 / +1), Enter (+1 on a switch): the value to write, held at the ends.
    pub fn step(&self, value: Option<&str>, by: isize) -> String {
        match self.control {
            Control::Choice(values) => {
                let i = (self.index(value) as isize + by).clamp(0, values.len() as isize - 1);
                values[i as usize].0.into()
            }
            Control::Switch => (!self.on(value)).to_string(),
            Control::Slider { min, max } => {
                let n = self.number(value) + STEP * by as f32;
                let n = ((n / STEP).round() * STEP).clamp(min, max);
                format!("{}", (n * 100.0).round() / 100.0)
            }
            Control::Seconds { max, .. } => {
                let step = if max >= 500 { 100 } else { 1 };
                let n = self.number(value).round() as i64 + step * by as i64;
                n.clamp(0, i64::from(max)).to_string()
            }
        }
    }

    /// Where the value sits on a slider's track (0…1).
    pub fn fraction(&self, value: Option<&str>) -> f32 {
        match self.control {
            Control::Slider { min, max } => {
                ((self.number(value) - min) / (max - min)).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// The value as the row reads it: a choice's label, on/off, a percentage.
    pub fn label(&self, value: Option<&str>) -> String {
        match self.control {
            Control::Choice(values) => values[self.index(value)].1.into(),
            Control::Switch => if self.on(value) { "on" } else { "off" }.into(),
            Control::Slider { .. } => format!("{}%", (self.number(value) * 100.0).round()),
            Control::Seconds { zero, .. } => match self.number(value).round() {
                0.0 => zero.into(),
                n => format!("{n} s"),
            },
        }
    }

    /// Whether `value` differs from the default (the footer's count).
    pub fn changed(&self, value: Option<&str>) -> bool {
        value.is_some() && self.shown(value) != self.shown(None)
    }
}

#[cfg(test)]
#[path = "pages_tests.rs"]
mod tests;
