//! The one CEF host every browser column shares: started by the first column that needs it,
//! its events routed by page id to the column holding that page (a host gone reaches them
//! all), quit when the last column lets go of it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use browser_wire::{Cmd, Event, Id};

use super::host::{Host, Msg};

type Routes = Arc<Mutex<HashMap<Id, async_channel::Sender<Msg>>>>;

pub struct Shared {
    host: Host,
    routes: Routes,
    /// False once the host is gone: the next column to need one starts another.
    alive: Arc<AtomicBool>,
}

thread_local! {
    static RUNNING: RefCell<Weak<Shared>> = RefCell::default();
}

/// Page ids are never reused, so a late event of a closed page reaches nobody.
static NEXT: AtomicU64 = AtomicU64::new(1);

impl Shared {
    /// The running host, else a new one from `bin`.
    pub fn get(bin: &Path, dark: bool) -> std::io::Result<Rc<Shared>> {
        let running = RUNNING.with(|r| r.borrow().upgrade());
        if let Some(running) = running.filter(|s| s.alive.load(Ordering::Relaxed)) {
            return Ok(running);
        }
        let (host, events) = Host::spawn(bin, dark)?;
        let routes = Routes::default();
        let alive = Arc::new(AtomicBool::new(true));
        let (to, live) = (routes.clone(), alive.clone());
        std::thread::Builder::new()
            .name("browser-route".into())
            .spawn(move || route(&events, &to, &live))?;
        let shared = Rc::new(Shared {
            host,
            routes,
            alive,
        });
        RUNNING.with(|r| *r.borrow_mut() = Rc::downgrade(&shared));
        Ok(shared)
    }

    /// A new page id and where its events arrive.
    pub fn page(&self) -> (Id, async_channel::Receiver<Msg>) {
        let id = NEXT.fetch_add(1, Ordering::Relaxed) as Id;
        let (tx, rx) = async_channel::unbounded();
        lock(&self.routes).insert(id, tx);
        (id, rx)
    }

    /// The page is gone: the host closes it and its events stop.
    pub fn close(&self, id: Id) {
        lock(&self.routes).remove(&id);
        self.host.send(Cmd::Close { id });
    }

    pub fn send(&self, cmd: Cmd) {
        self.host.send(cmd);
    }

    pub fn sender(&self) -> mpsc::Sender<Cmd> {
        self.host.sender()
    }
}

fn lock(routes: &Routes) -> std::sync::MutexGuard<'_, HashMap<Id, async_channel::Sender<Msg>>> {
    routes.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a message goes: one page, every page (the host is gone), or nowhere.
enum To {
    Page(Id),
    All,
    Nobody,
}

fn to(msg: &Msg) -> To {
    use Event as E;
    match msg {
        Msg::Frame { id, .. } => To::Page(*id),
        Msg::Exited(_) => To::All,
        Msg::Event(
            E::Url { id, .. }
            | E::Title { id, .. }
            | E::Loading { id, .. }
            | E::Editable { id, .. }
            | E::Cursor { id, .. }
            | E::Found { id, .. }
            | E::Reply { id, .. }
            | E::LoadError { id, .. }
            | E::NewTab { id, .. }
            | E::PopupGone { id, .. }
            | E::Favicon { id, .. }
            | E::Frame { id, .. },
        ) => To::Page(*id),
        Msg::Event(E::Ready { .. } | E::Error { .. }) => To::Nobody,
    }
}

fn route(events: &async_channel::Receiver<Msg>, routes: &Routes, alive: &AtomicBool) {
    while let Ok(msg) = events.recv_blocking() {
        match to(&msg) {
            To::Page(id) => {
                let tx = lock(routes).get(&id).cloned();
                if let Some(tx) = tx {
                    let _ = tx.send_blocking(msg);
                }
            }
            To::All => {
                let Msg::Exited(why) = msg else { continue };
                alive.store(false, Ordering::Relaxed);
                let everyone: Vec<_> = lock(routes).values().cloned().collect();
                for tx in everyone {
                    let _ = tx.send_blocking(Msg::Exited(why.clone()));
                }
            }
            To::Nobody => {}
        }
    }
}
