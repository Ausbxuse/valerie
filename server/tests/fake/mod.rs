//! The fake agents of the API tests: a private tmux server whose one "agent" is bash, which
//! writes its session file and logs each line it reads into its transcript with a reply (or asks
//! a numbered question and logs the keys it gets), served in-process against a fake `~/.claude`.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

use valerie_server::Config;

const AGENT: &str = r#"
printf '{"pid":%s,"sessionId":"s1","cwd":"/fake","name":"fake","tmux":"t:@0.%s"}' $$ "$TMUX_PANE" > "$D/sessions/$$.json"
while IFS= read -r l; do
  printf '{"type":"user","message":{"content":"%s"}}\n' "$l" >> "$D/projects/-fake/s1.jsonl"
  printf '{"type":"assistant","message":{"content":[{"type":"text","text":"echo %s"}]}}\n' "$l" >> "$D/projects/-fake/s1.jsonl"
done"#;

/// Asks like Claude Code's permission prompt, logs the key that answers it, then (busy) logs
/// an Escape as an interrupt.
pub const ASKER: &str = r#"
S="$D/sessions/$$.json"; T="$D/projects/-fake/s1.jsonl"
session() {
  printf '{"pid":%s,"sessionId":"s1","cwd":"/fake","name":"fake","tmux":"t:@0.%s","status":"%s","statusUpdatedAt":%s}' $$ "$TMUX_PANE" "$1" "$2" > "$S.tmp"
  mv "$S.tmp" "$S"
}
: > "$T"
printf ' Bash command\n\n   rm -rf build\n   Clean the build\n\n Do you want to proceed?\n'
printf ' \342\235\257 1. Yes\n   2. No, and tell Claude what to do differently (esc)\n'
session waiting 1000
IFS= read -rsn1 k
printf '{"type":"user","message":{"content":"chose %s"}}\n' "$k" >> "$T"
clear
session busy 2000
IFS= read -rsn1 k
[ "$k" = $'\e' ] && printf '{"type":"user","message":{"content":"interrupted"}}\n' >> "$T"
session idle 3000
sleep 600"#;

pub struct Fake {
    pub dir: PathBuf,
    pub socket: String,
}

impl Fake {
    pub fn start(name: &str) -> Fake {
        Fake::run(name, AGENT)
    }

    pub fn run(name: &str, script: &str) -> Fake {
        let dir = std::env::temp_dir().join(format!("valerie-api-{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join("projects/-fake")).unwrap();
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let socket = dir.join("tmux").display().to_string();
        std::fs::write(dir.join("agent.sh"), script).unwrap();
        let agent = format!("D={0} bash {0}/agent.sh", dir.display());
        tmux(
            &socket,
            &[
                "new-session",
                "-d",
                "-s",
                "t",
                "-x",
                "120",
                "-y",
                "30",
                &agent,
            ],
        );
        Fake { dir, socket }
    }

    pub fn serve(&self, scope: &str) -> String {
        let config = Config {
            claude_dir: self.dir.clone(),
            tmux_socket: Some(scope.into()),
            vault: self.dir.join("vault"),
            data: self.dir.join("data"),
            clients: vec![[127, 0, 0, 1].into()],
        };
        format!("http://{}", crate::common::serve(config))
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        tmux(&self.socket, &["kill-session", "-t", "t"]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn tmux(socket: &str, args: &[&str]) -> String {
    let mut cmd = Command::new("tmux");
    // A bare server: not the user's config (plugins, resurrect), nor the outer TMUX.
    cmd.env_remove("TMUX")
        .args(["-f", "/dev/null", "-S", socket])
        .args(args);
    String::from_utf8(cmd.output().unwrap().stdout).unwrap()
}
