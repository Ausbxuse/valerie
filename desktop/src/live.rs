//! Agent-only layout preview and geometry. A request invalidates cached views. The final paint
//! callback acknowledges its generation so a capture never races a previous layout.
use std::{cell::RefCell, collections::BTreeMap, fs, path::PathBuf};

use futures::StreamExt;
use gpui::{App, Div, Styled, canvas, prelude::*, px};
use serde_json::{Value, json};

#[derive(Default)]
struct Preview {
    values: BTreeMap<String, f32>,
    boxes: BTreeMap<String, [f32; 4]>,
    pending: Option<(PathBuf, u64)>,
}

thread_local! {
    static STATE: RefCell<Preview> = RefCell::default();
}

pub fn get(key: &str) -> Option<f32> {
    STATE.with_borrow(|s| s.values.get(key).copied())
}

pub fn follow(cx: &mut App) {
    let Some(dir) = std::env::var_os("VALERIE_LIVE_DIR").map(PathBuf::from) else {
        return;
    };
    let path = dir.join("request");
    let (tx, mut rx) = futures::channel::mpsc::unbounded();
    crate::watch::file(&path, crate::watch::REPLACED, tx);
    let _ = fs::write(dir.join("scale"), crate::theme::size::scale().to_string());
    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            let Some(req) = fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let Some(id) = req["id"].as_u64() else {
                continue;
            };
            STATE.with_borrow_mut(|s| {
                if let Ok(values) = serde_json::from_value(req["values"].clone()) {
                    s.values = values;
                }
                s.pending = Some((dir.clone(), id));
                s.boxes.clear();
            });
            cx.update(|cx| {
                crate::still::changed();
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

/// Absolute canvases do not participate in flex layout or take pointer events.
pub fn mark(d: Div, key: impl FnOnce() -> String + 'static) -> Div {
    if !STATE.with_borrow(|s| s.pending.is_some()) {
        return d;
    }
    d.child(
        canvas(
            |_, _, _| {},
            move |b, _, _, _| {
                let (o, s) = (b.origin, b.size);
                let rect = [o.x, o.y, s.width, s.height].map(|n| n / px(1.));
                STATE.with_borrow_mut(|s| {
                    s.boxes.insert(key(), rect);
                });
            },
        )
        .absolute()
        .inset_0(),
    )
}

pub fn finish(d: Div, moving: bool) -> Div {
    if !STATE.with_borrow(|s| s.pending.is_some()) {
        return d;
    }
    d.child(
        canvas(|_, _, _| {}, move |_, _, _, _| write_frame(moving))
            .absolute()
            .size_0(),
    )
}

fn write_frame(moving: bool) {
    STATE.with_borrow_mut(|s| {
        let Some((dir, id)) = s.pending.take() else {
            return;
        };
        let result = json!({
            "id":id, "boxes":s.boxes, "values":s.values,
            "moving":moving, "scale":crate::theme::size::scale()
        });
        let temp = dir.join("frame.tmp");
        if fs::write(&temp, result.to_string()).is_ok() {
            let _ = fs::rename(temp, dir.join("frame.json"));
        }
    });
}
