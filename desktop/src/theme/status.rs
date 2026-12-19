//! The state colours of the bars, and the conversation's own inks: in light iter-864's `[status]`, `[bar]` and `[agent]` sections; in dark the theme's tokens, which those sections equal there.

use gpui::Hsla;

use super::{Theme, hex};

/// The bars' states, modes and readings.
pub struct Status {
    pub norm: Hsla,
    pub insert: Hsla,
    pub visual: Hsla,
    pub term: Hsla,
    pub hint: Hsla,
    pub prompt: Hsla,
    pub add: Hsla,
    pub change: Hsla,
    pub del: Hsla,
    pub work: Hsla,
    /// A reading's levels (the temperature, the memory).
    pub ok: Hsla,
    pub warn: Hsla,
    pub crit: Hsla,
    /// A setting's warning.
    pub setting: Hsla,
    /// The strongest ink on a bar (the clock).
    pub label_on: Hsla,
}

/// Syntax tokens the app draws itself (the completion kinds' icons).
pub struct Syntax {
    pub keyword: Hsla,
    pub function: Hsla,
    pub string: Hsla,
    pub number: Hsla,
    pub ty: Hsla,
}

impl Theme {
    pub fn status(&self) -> Status {
        let c = |light: u32, dark: Hsla| if self.dark { dark } else { hex(light, 1.0) };
        Status {
            norm: c(0x57606a, self.bar_muted),
            insert: c(0x0969da, self.blue),
            visual: c(0x8250df, self.purple),
            term: c(0x1a7f37, self.green),
            hint: c(0xbc4c00, self.yellow),
            prompt: c(0xe8590c, self.yellow),
            add: c(0x1a7f37, self.green),
            change: c(0xe8590c, self.yellow),
            del: c(0xcf222e, self.red),
            work: c(0x0969da, self.blue),
            ok: c(0x3a8a5a, self.green),
            warn: c(0xc9861a, self.yellow),
            crit: c(0xcf3434, self.red),
            setting: c(0xb07614, self.yellow),
            label_on: c(0x2a2a2f, self.accent),
        }
    }

    pub fn syntax(&self) -> Syntax {
        let c = |light: u32, dark: u32| hex(if self.dark { dark } else { light }, 1.0);
        Syntax {
            keyword: c(0xd63384, 0xff7b72),
            function: if self.dark {
                self.purple
            } else {
                hex(0x1487d6, 1.0)
            },
            string: c(0xd18a12, 0xa5d6ff),
            number: c(0x7b61c9, 0x79c0ff),
            ty: c(0x0e9bb7, 0xffa657),
        }
    }

    /// The theme of a bubble's words: on light's near-black bubble the selection is a light one.
    pub fn on_bubble(&self) -> Self {
        let mut t = self.clone();
        if !t.dark {
            t.sel = t.bubble_fg.opacity(0.3);
        }
        t
    }

    /// The theme a conversation and a review are drawn in: light's `[agent]` ink, card ground
    /// and hairline in the workspace's place.
    pub fn conversation(self) -> Self {
        if self.dark {
            return self;
        }
        Theme {
            text: hex(0x0d0d0d, 1.0),
            bg_2: self.code_bg,
            line: hex(0x000000, 0.10),
            ..self
        }
    }
}

/// A mode word's colour (iter-864's `mode_colour`): NORM grey, inserting blue, visual violet,
/// TERM green, hints and prompts amber.
pub fn mode_colour(mode: &str, theme: &Theme) -> Hsla {
    let s = theme.status();
    match mode {
        "INSR" | "RPLC" => s.insert,
        "VISL" | "VLIN" | "VBLK" | "SLCT" => s.visual,
        "TERM" | "COPY" => s.term,
        "HINT" | "PRFX" => s.hint,
        "FILE" | "CMND" | "FIND" | "SHEL" | "MORE" | "EDIT" => s.prompt,
        _ => s.norm,
    }
}
