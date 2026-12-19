//! The field above the page, for an address or (`/`) find's query (composer model, drawn by
//! `typing`), and the platform's typing and input-method text into it or, with the field
//! closed, into the page's focused text input (shared handler in `typed`).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;

use browser_wire::Cmd;

use gpui::{Bounds, Context, Pixels, div, prelude::*, px};

use super::view::BrowserView;
use crate::agents::composer::{Composer, Key};
use crate::theme::{Theme, size as sz};
use crate::typed::{Draft, Typed};
use crate::typing::{caret_el, draft_text, input_layer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An address to go to (`new`: in a new tab).
    Address {
        new: bool,
    },
    Find,
}

pub struct Field {
    pub kind: Kind,
    pub draft: Composer,
    /// The address bar's picked row (addr.rs), Firefox's: the first while typing.
    pub sel: Option<usize>,
    /// The text it opened with: until it changes, the rows are the recent pages.
    opened_with: String,
    /// The caret's bounds as last painted: where the input method puts its candidates.
    caret: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Field {
    /// The address field holding `url`, caret at its end.
    pub fn address(url: &str, new: bool) -> Self {
        let mut f = Field::find();
        f.kind = Kind::Address { new };
        f.draft.key(Key::Paste(url));
        f.opened_with = url.into();
        f
    }

    pub fn find() -> Self {
        Field {
            kind: Kind::Find,
            draft: Composer::default(),
            sel: None,
            opened_with: String::new(),
            caret: Rc::default(),
        }
    }

    /// What the address bar's rows are matched against ("" as opened: the recent pages).
    pub fn query(&self) -> &str {
        match self.draft.text == self.opened_with {
            true => "",
            false => &self.draft.text,
        }
    }

    /// The text changed: the first row (the typed text) is picked while there is a query.
    pub fn edited(&mut self) {
        self.sel = (!self.query().trim().is_empty()).then_some(0);
    }
}

impl BrowserView {
    /// The field's row while it is open.
    pub(super) fn field_row(
        &self,
        t: &Theme,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let f = self.field.as_ref()?;
        let c = &f.draft;
        let pre = c.preedit().len();
        let text = draft_text(c, t.text);
        let layout = text.layout().clone();
        let colour = if focused { t.accent } else { t.text_3 };
        let caret = caret_el(layout, c.cursor + pre, c.cursor, colour, f.caret.clone());
        let line = div().relative().flex_1().child(text).child(caret);
        let find = f.kind == Kind::Find;
        let row = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .px(px(sz::BUBBLE_PAD_X()))
            .h(px(sz::REPLY_LINE() + 8.0))
            .text_size(px(sz::REPLY_FONT()))
            .bg(t.bg_2)
            .gap(px(sz::BROWSER_FIND_GAP()))
            .when(find, |r| r.child(div().text_color(t.text_3).child("/")))
            .child(line)
            .child(input_layer(self.focus.clone(), cx.entity()));
        Some(row)
    }
}

/// The input method's preedit in the page's focused text input, shown by the page itself.
#[derive(Default)]
pub struct PageIme {
    text: String,
    pub tx: Option<mpsc::Sender<Cmd>>,
    pub page: browser_wire::Id,
}

impl Draft for PageIme {
    fn preedit(&self) -> &str {
        &self.text
    }
    fn set_preedit(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        let cursor = text.encode_utf16().count() as u32;
        if let Some(tx) = &self.tx {
            let _ = tx.send(Cmd::Preedit {
                id: self.page,
                text: text.into(),
                cursor,
            });
        }
    }
    fn cancel_preedit(&mut self) -> bool {
        // a commit follows at once, which replaces the page's composition
        !std::mem::take(&mut self.text).is_empty()
    }
}

impl Typed for BrowserView {
    fn draft(&mut self) -> Option<&mut dyn Draft> {
        match self.field.as_mut() {
            Some(f) => Some(&mut f.draft),
            None if self.tab.editable && self.host.is_some() => Some(&mut self.ime),
            None => None,
        }
    }

    fn commit(&mut self, text: &str, _: &mut Context<Self>) {
        match self.field.as_mut() {
            Some(f) => {
                f.draft.key(Key::Char(&text.replace(['\r', '\n'], " ")));
                f.edited();
                self.find_typed();
            }
            None => self.send(Cmd::Commit {
                id: self.tab.id,
                text: text.into(),
            }),
        }
    }

    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>> {
        self.field.as_ref()?.caret.get()
    }
}
