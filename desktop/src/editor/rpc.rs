//! The `nvim --embed` process and its msgpack-RPC pipe: calls go out as notifications (nvim reports their errors as `nvim_error_event`), written by a thread (an nvim too busy to read never holds the window), its notifications come in on a channel read by another, and a request is refused at once (so nvim never waits on us) unless the app answers it (the clipboard, an overlay's hand-off).

use std::ffi::OsStr;
use std::io::{self, BufReader, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use rmpv::Value;

use super::down::Ended;

/// What nvim said.
#[derive(Debug)]
pub enum In {
    /// A notification: `redraw`, `nvim_buf_lines_event`, or our shim's `valerie_*`.
    Notify(String, Vec<Value>),
    /// A request the app answers (`valerie_clipboard_*`, see clip.rs); nvim waits for `respond`.
    Request(Value, String, Vec<Value>),
    /// nvim's output closed: it quit or crashed; nothing follows.
    Exited,
}

type Pipe = Arc<Mutex<Option<mpsc::Sender<Vec<u8>>>>>;
/// How the process ended and the tail of its stderr, once it has.
type End = Arc<Mutex<Option<(Ended, String)>>>;

/// A running `nvim --embed`. Dropping it closes nvim's input, which ends nvim.
pub struct Nvim {
    pipe: Pipe,
    end: End,
}

impl Nvim {
    /// Starts `nvim --embed ARGS` in `cwd`. Nothing is drawn until `ui_attach`.
    pub fn spawn(args: &[&OsStr], cwd: &Path) -> io::Result<(Nvim, UnboundedReceiver<In>)> {
        let mut cmd = Command::new("nvim");
        cmd.arg("--embed").args(args).current_dir(cwd);
        Self::run(cmd)
    }

    /// Starts `cmd`, an `nvim --embed` here or over ssh (session.rs).
    pub fn run(mut cmd: Command) -> io::Result<(Nvim, UnboundedReceiver<In>)> {
        let mut child = cmd
            // not inside tmux even when the app was started from one (its clipboard can't work)
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let errs = child
            .stderr
            .take()
            .map(|e| std::thread::spawn(move || keep_tail(e)));
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("nvim without pipes"));
        };
        let pipe: Pipe = Arc::new(Mutex::new(Some(writer(stdin))));
        let (tx, rx) = unbounded();
        let (reader_pipe, end) = (pipe.clone(), End::default());
        let ended = end.clone();
        std::thread::spawn(move || {
            read(BufReader::with_capacity(1 << 16, stdout), &reader_pipe, &tx);
            reader_pipe.lock().map(|mut p| p.take()).ok();
            let status = Ended::of(child.wait());
            let stderr = errs.and_then(|t| t.join().ok()).unwrap_or_default();
            ended.lock().map(|mut e| *e = Some((status, stderr))).ok();
            let _ = tx.unbounded_send(In::Exited);
        });
        Ok((Nvim { pipe, end }, rx))
    }

    /// How nvim ended and its stderr's tail, once `In::Exited` has come.
    pub fn ended(&self) -> Option<(Ended, String)> {
        self.end.lock().ok().and_then(|e| e.clone())
    }

    /// Calls an API function without waiting for its answer.
    pub fn call(&self, method: &str, args: Vec<Value>) {
        let msg = Value::Array(vec![2.into(), method.into(), Value::Array(args)]);
        write(&self.pipe, &msg);
    }

    /// Keys in `nvim_input` notation (`ihello<Esc>`, `<lt>` for `<`).
    pub fn input(&self, keys: &str) {
        self.call("nvim_input", vec![keys.into()]);
    }

    /// Answers a request: its result, or an error nvim raises in the caller.
    pub fn respond(&self, id: Value, result: Result<Value, String>) {
        let (err, ok) = match result {
            Ok(v) => (Value::Nil, v),
            Err(e) => (e.into(), Value::Nil),
        };
        write(&self.pipe, &Value::Array(vec![1.into(), id, err, ok]));
    }

    /// Runs Lua with `...` bound to `args`.
    pub fn lua(&self, code: &str, args: Vec<Value>) {
        self.call("nvim_exec_lua", vec![code.into(), Value::Array(args)]);
    }
}

impl Drop for Nvim {
    fn drop(&mut self) {
        self.pipe.lock().map(|mut p| p.take()).ok();
    }
}

/// Writes what it is sent to nvim, in order; nvim's input closes once the sender is gone.
fn writer(mut stdin: ChildStdin) -> mpsc::Sender<Vec<u8>> {
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        for buf in rx {
            if stdin.write_all(&buf).is_err() {
                return;
            }
        }
    });
    tx
}

fn write(pipe: &Pipe, msg: &Value) {
    let mut buf = Vec::with_capacity(64);
    if rmpv::encode::write_value(&mut buf, msg).is_err() {
        return;
    }
    let Ok(mut pipe) = pipe.lock() else { return };
    if pipe.as_ref().is_some_and(|w| w.send(buf).is_err()) {
        *pipe = None;
    }
}

/// The last 16 KiB nvim wrote to stderr (ssh's words when its connection drops).
fn keep_tail(mut err: impl io::Read) -> String {
    let (mut kept, mut buf) = (Vec::new(), [0u8; 4096]);
    while let Ok(n) = err.read(&mut buf) {
        if n == 0 {
            break;
        }
        kept.extend_from_slice(&buf[..n]);
        let over = kept.len().saturating_sub(1 << 14);
        kept.drain(..over);
    }
    String::from_utf8_lossy(&kept).into_owned()
}

/// Reads messages until nvim's output closes or the app stops listening.
fn read(mut out: impl io::Read, pipe: &Pipe, tx: &UnboundedSender<In>) {
    while let Ok(Value::Array(msg)) = rmpv::decode::read_value(&mut out) {
        match msg.first().and_then(Value::as_u64) {
            Some(0) => {
                let id = msg.get(1).cloned().unwrap_or(Value::Nil);
                let (method, args) = method_args(msg, 2);
                if !super::clip::is_request(&method) && method != "valerie_overlay" {
                    let refusal = "valerie: no requests answered";
                    write(
                        pipe,
                        &Value::Array(vec![1.into(), id, refusal.into(), Value::Nil]),
                    );
                } else if tx.unbounded_send(In::Request(id, method, args)).is_err() {
                    return;
                }
            }
            Some(1) => {
                if let Some(err) = msg.get(2).filter(|e| !e.is_nil()) {
                    eprintln!("valerie: nvim: {err}");
                }
            }
            Some(2) => {
                let (method, args) = method_args(msg, 1);
                if method == "nvim_error_event" {
                    eprintln!("valerie: nvim: {}", Value::Array(args));
                } else if tx.unbounded_send(In::Notify(method, args)).is_err() {
                    return;
                }
            }
            _ => {}
        }
    }
}

/// A message's method name at `at` and its argument list after it.
fn method_args(msg: Vec<Value>, at: usize) -> (String, Vec<Value>) {
    let mut it = msg.into_iter().skip(at);
    let method = it.next().and_then(|m| m.as_str().map(str::to_owned));
    let args = match it.next() {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    };
    (method.unwrap_or_default(), args)
}
