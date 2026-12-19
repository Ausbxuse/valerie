//! The viewers' key reader: keys fed one at a time, a count, the `g` prefix and the `/` or `?`
//! query line gathered, then the key looked up in its table (`keys::command`).

use super::{Cmd, Table, command};

/// What [`KeyParser::feed`] made of a key.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    /// Part of a count, a prefix or the query line.
    Pending,
    Cmd(Cmd),
    /// Not a viewer key: it goes on to the window.
    Other,
}

/// A `/` or `?` query being typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub backward: bool,
}

/// Reads keys one at a time: counts, the `g` prefix and the query line.
#[derive(Clone, Debug, Default)]
pub struct KeyParser {
    count: Option<u32>,
    g_prefix: bool,
    pub query: Option<Query>,
}

impl KeyParser {
    pub fn feed(&mut self, table: Table, key: &str) -> Parsed {
        if self.query.is_some() {
            return self.feed_query(table, key);
        }
        if self.feed_count(table, key) {
            return Parsed::Pending;
        }
        let key = if std::mem::take(&mut self.g_prefix) {
            format!("g{key}")
        } else if key == "g" {
            self.g_prefix = true;
            return Parsed::Pending;
        } else {
            key.to_string()
        };
        if (key == "/" || key == "?") && table == Table::Pdf {
            self.count = None;
            self.query = Some(Query {
                text: String::new(),
                backward: key == "?",
            });
            return Parsed::Pending;
        }
        let count = self.count.take().unwrap_or(0);
        command(table, &key, count, None).map_or(Parsed::Other, Parsed::Cmd)
    }

    /// The pending count, prefix or query, for the header.
    pub fn pending(&self) -> String {
        if let Some(q) = &self.query {
            let lead = if q.backward { '?' } else { '/' };
            return format!("{lead}{}", q.text);
        }
        let mut s = self.count.map(|c| c.to_string()).unwrap_or_default();
        if self.g_prefix {
            s.push('g');
        }
        s
    }

    /// A digit extends the count; a bare `0` is a key, and a video's digits are volume keys.
    fn feed_count(&mut self, table: Table, key: &str) -> bool {
        let digit = key.chars().next().filter(|_| key.len() == 1);
        let Some(digit) = digit.and_then(|c| c.to_digit(10)) else {
            return false;
        };
        if table == Table::Video || (digit == 0 && self.count.is_none()) || self.g_prefix {
            return false;
        }
        let so_far = self.count.unwrap_or(0);
        self.count = Some((so_far.saturating_mul(10) + digit).min(1_000_000));
        true
    }

    fn feed_query(&mut self, table: Table, key: &str) -> Parsed {
        let Some(q) = self.query.as_mut() else {
            return Parsed::Pending;
        };
        match key {
            "<CR>" => {
                let q = self.query.take().unwrap_or_default();
                let key = if q.backward { "?" } else { "/" };
                return command(table, key, 0, Some(&q.text)).map_or(Parsed::Pending, Parsed::Cmd);
            }
            "<Esc>" | "<C-c>" => self.query = None,
            "<BS>" => {
                if q.text.pop().is_none() {
                    self.query = None;
                }
            }
            "<Space>" => q.text.push(' '),
            "<lt>" => q.text.push('<'),
            k if !k.starts_with('<') => q.text.push_str(k),
            _ => {}
        }
        Parsed::Pending
    }
}
