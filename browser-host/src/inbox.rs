//! Input from valerie: commands read on a thread, queued, and run on CEF's UI thread.

use super::*;

pub(crate) static READY: AtomicBool = AtomicBool::new(false);

pub(crate) fn inbox() -> &'static Mutex<VecDeque<Cmd>> {
    pub(crate) static IN: OnceLock<Mutex<VecDeque<Cmd>>> = OnceLock::new();
    IN.get_or_init(Default::default)
}

wrap_task! {
    pub(crate) struct Drain;
    impl Task {
        fn execute(&self) {
            drain();
        }
    }
}

wrap_task! {
    pub(crate) struct QuitLoop;
    impl Task {
        fn execute(&self) {
            quit_message_loop();
        }
    }
}

pub(crate) fn post_drain() {
    post_task(ThreadId::UI, Some(&mut Drain::new()));
}

pub(crate) fn reader() {
    let mut r = BufReader::new(io::stdin().lock());
    loop {
        let c = match wire::read_cmd(&mut r) {
            Ok(Some(c)) => c,
            Ok(None) => Cmd::Quit,
            Err(e) => {
                emit(Event::Error { msg: format!("bad command: {e}") });
                continue;
            }
        };
        let quit = c == Cmd::Quit;
        if dmabuf_on() {
            record_cmd(&c);
        }
        inbox().lock().unwrap().push_back(c);
        if READY.load(Ordering::Acquire) {
            post_drain();
        }
        if quit {
            // CEF closes the browsers and leaves its loop; if it hangs, go anyway
            std::thread::sleep(Duration::from_secs(3));
            std::process::exit(0);
        }
    }
}
