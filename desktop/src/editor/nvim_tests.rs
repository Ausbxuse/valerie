//! The editor's session against a real `nvim --embed --clean`: a file opens and draws, keys edit it, `:w` writes it; a note's lines follow every change.

use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedReceiver;

use super::notes::{Ask, Notes};
use super::redraw::Screen;
use super::rpc::In;
use super::session::{Session, launch_args};

struct Probe {
    session: Session,
    rx: UnboundedReceiver<In>,
    screen: Screen,
    notes: Notes,
    /// The clipboard requests nvim made, each answered with `answer`.
    asked: Vec<(String, Vec<rmpv::Value>)>,
    answer: rmpv::Value,
}

impl Probe {
    fn start(dir: &std::path::Path, file: &std::path::Path) -> Probe {
        let (session, rx) =
            Session::start(None, dir, &launch_args(&[file], &[]), (40, 8), true, true)
                .expect("nvim starts");
        let (screen, notes) = (Screen::default(), Notes::default());
        Probe {
            session,
            rx,
            screen,
            notes,
            asked: Vec::new(),
            answer: rmpv::Value::Nil,
        }
    }

    /// Whether `done` holds within `wait`, taking nvim's messages meanwhile.
    fn within(&mut self, wait: Duration, done: impl Fn(&Probe) -> bool) -> bool {
        let end = Instant::now() + wait;
        while Instant::now() < end {
            if done(self) {
                return true;
            }
            self.take_one("a message");
        }
        done(self)
    }

    /// Takes nvim's messages as the view does until `done` holds (at a flush or on disk).
    fn until(&mut self, what: &str, mut done: impl FnMut(&Probe) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}:\n{}",
                self.text()
            );
            self.take_one(what);
        }
    }

    /// One message from nvim taken as the view does (a short sleep when none waits).
    fn take_one(&mut self, what: &str) {
        match self.rx.try_recv() {
            Ok(In::Notify(method, args)) if method == "redraw" => {
                self.screen.apply(&args);
            }
            Ok(In::Notify(method, args)) => {
                if let Some(Ask::Attach(buf)) = self.notes.notify(&method, &args) {
                    self.session.attach(buf);
                }
            }
            Ok(In::Request(id, method, args)) => {
                self.session.nvim.respond(id, Ok(self.answer.clone()));
                self.asked.push((method, args));
            }
            Ok(In::Exited) => panic!("nvim exited waiting for {what}"),
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }

    fn text(&self) -> String {
        (0..self.screen.grid.height)
            .map(|r| self.screen.grid.row_text(r) + "\n")
            .collect()
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("valerie-editor-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn opens_edits_and_writes_a_file() {
    let dir = temp_dir("write");
    let file = dir.join("a.txt");
    std::fs::write(&file, "hello\n").unwrap();
    let mut p = Probe::start(&dir, &file);
    p.until("the file drawn", |p| {
        p.screen.grid.row_text(0).starts_with("hello")
    });
    p.session.nvim.input("Aworld<Esc>");
    p.until("the edit drawn", |p| {
        p.screen.grid.row_text(0).starts_with("helloworld")
    });
    assert_eq!(p.screen.mode, "normal");
    assert_eq!(p.screen.cursor, (0, 9));
    p.session.nvim.input(":w<CR>");
    p.until("the file written", |_| {
        std::fs::read_to_string(&file).is_ok_and(|s| s == "helloworld\n")
    });
    p.session.resize((30, 5));
    p.until("the resize", |p| {
        (p.screen.grid.width, p.screen.grid.height) == (30, 5)
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_note_follows_its_lines() {
    let dir = temp_dir("note");
    let note = dir.join("n.md");
    std::fs::write(&note, "# Title\n\nbody\n").unwrap();
    let mut p = Probe::start(&dir, &dir.join("a.txt"));
    p.session.open(&note, None);
    p.until("the note's lines", |p| {
        p.notes.rich().is_some_and(|l| l.len() == 3)
    });
    p.session.nvim.input("Gonew line<Esc>");
    let want = ["# Title", "", "body", "new line"];
    p.until("the edit followed", |p| {
        let note = p.notes.buffers.iter().find(|b| b.path.ends_with("n.md"));
        p.notes.rich().is_some_and(|l| l == want)
            && p.screen.mode == "normal"
            && p.notes.line == (4, 4)
            && note.is_some_and(|b| b.modified)
    });
    p.session.nvim.input(":echo \"one\\ntwo\"<CR>");
    p.until("the message, no Press ENTER", |p| {
        p.screen
            .ext
            .message
            .as_ref()
            .is_some_and(|m| m.text == "one\ntwo")
            && p.screen.mode == "normal"
    });
    p.session.nvim.input(":ValerieRaw<CR>");
    p.until("raw", |p| p.notes.rich().is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn command_line_and_clipboard_reach_the_app() {
    let dir = temp_dir("ext");
    let file = dir.join("a.txt");
    std::fs::write(&file, "alpha\nalps\n").unwrap();
    let mut p = Probe::start(&dir, &file);
    p.until("the file drawn", |p| {
        p.screen.grid.row_text(0).starts_with("alpha")
    });
    p.session.nvim.input(":ech");
    p.until("the command line", |p| {
        p.screen
            .ext
            .cmdline
            .as_ref()
            .is_some_and(|c| c.firstc == ":" && c.text == "ech")
    });
    p.session.nvim.input("o 'hi'<CR>");
    p.until("the message", |p| {
        p.screen.ext.cmdline.is_none()
            && p.screen
                .ext
                .message
                .as_ref()
                .is_some_and(|m| m.text == "hi")
    });
    p.session.nvim.input("Goal<C-n>");
    p.until("the completion menu", |p| {
        p.screen
            .ext
            .menu
            .as_ref()
            .is_some_and(|m| m.items.len() == 2 && m.at.0 == 2)
    });
    p.session.nvim.input("<Esc>gg\"+yy");
    p.until("the yank sent to the desktop", |p| {
        p.asked.iter().any(|(m, a)| {
            m == "valerie_clipboard_set"
                && a.get(1).is_some_and(|l| l.to_string().contains("alpha"))
        })
    });
    p.answer = "pasted\n".into();
    p.session.nvim.input("\"+p");
    p.until("the desktop's text pasted", |p| {
        p.screen.grid.row_text(1).starts_with("pasted")
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn vsplit_draws_two_windows_and_ctrl_w_moves() {
    let dir = temp_dir("split");
    let file = dir.join("s.txt");
    std::fs::write(&file, "same\n").unwrap();
    let mut p = Probe::start(&dir, &file);
    p.until("the file", |p| p.text().contains("same"));
    p.session.nvim.input(":vsplit<CR>");
    let two = |p: &Probe| p.screen.grid.row_text(0).matches("same").count() == 2;
    p.until("two windows", two);
    let row = p.screen.grid.row_text(0);
    assert!(
        row.contains('│') || row.contains('|'),
        "separator in {row:?}"
    );
    assert!(
        p.screen.cursor.1 < 20,
        "starts on the left: {:?}",
        p.screen.cursor
    );
    p.session.nvim.input("<C-w>l");
    p.until("the right window", |p| p.screen.cursor.1 >= 20);
}

#[test]
fn code_never_wraps_and_a_winbar_set_by_a_plugin_goes() {
    let dir = temp_dir("window");
    let file = dir.join("w.rs");
    std::fs::write(&file, format!("// {}\nfn second() {{}}\n", "x".repeat(60))).unwrap();
    let mut p = Probe::start(&dir, &file);
    let plain = |p: &Probe| {
        let row = |r| p.screen.grid.row_text(r);
        row(0).starts_with("// x") && row(1).starts_with("fn second")
    };
    p.until("one row a line", plain);
    p.session
        .nvim
        .input(":setlocal winbar=BAR<CR>Gofn third() {}<Esc>");
    p.until("the winbar gone", |p| {
        plain(p) && p.text().contains("third")
    });
}

#[test]
fn a_yank_in_a_note_says_its_range() {
    let dir = temp_dir("yank");
    let file = dir.join("y.md");
    std::fs::write(&file, "one two\nthree\n").unwrap();
    let mut p = Probe::start(&dir, &file);
    p.until("the note", |p| p.notes.rich().is_some());
    p.session.nvim.input("wyw");
    let words = Some(((1, 4), (1, 6), false));
    p.until("the word", |p| p.notes.yanked == words);
    p.session.nvim.input("yy");
    p.until("the line", |p| p.notes.yanked.is_some_and(|y| y.2));
}

#[test]
fn a_file_sent_while_nvim_starts_opens_with_its_filetype() {
    let dir = temp_dir("early");
    let (first, second) = (dir.join("a.txt"), dir.join("b.md"));
    std::fs::write(&first, "a\n").unwrap();
    std::fs::write(&second, "x\ny\n").unwrap();
    let mut p = Probe::start(&dir, &first);
    p.session.open(&second, Some(2));
    p.until("the second file", |p| {
        (p.notes.filetype.as_str(), p.notes.line.0) == ("markdown", 2)
    });
}

#[test]
fn a_pasted_picture_is_saved_beside_the_note() {
    let dir = temp_dir("paste");
    let note = dir.join("my note.md");
    std::fs::write(&note, "# Pictures\n").unwrap();
    let mut p = Probe::start(&dir, &note);
    p.until("the note's lines", |p| p.notes.rich().is_some());
    let png = |n: u8| rmpv::Value::Array(vec![vec![n; 3].into(), "png".into()]);
    for n in 1..=2 {
        p.answer = png(n);
        let file = dir.join(format!("assets/my-note-{n}.png"));
        let want = format!("![](assets/my-note-{n}.png)");
        let done = |p: &Probe| {
            std::fs::read(&file).is_ok_and(|b| b == [n; 3])
                && p.notes.rich().is_some_and(|l| l.contains(&want))
        };
        // the note's `p` is mapped by an autocmd that may run after its lines show: a `p` before
        // it is the plain put of an empty register (nothing), so it is pressed again
        for _ in 0..5 {
            p.session.nvim.input("p");
            if p.within(Duration::from_secs(2), done) {
                break;
            }
        }
        p.until("the picture saved and embedded", done);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
