//! A temporary vault (never the user's ~/Valkrie) served in-process, for the vault's tests.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use valerie_server::{router, Config};

pub const HOME: &str = "## Todo\n- [ ] Tea ➕ 2026-12-01\n- [x] Milk\n\n## Thoughts\n- a thought\n";

pub struct Vault(pub PathBuf);

impl Vault {
    pub fn new(name: &str) -> Vault {
        let dir = std::env::temp_dir().join(format!("valerie-vault-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        std::fs::write(dir.join("vault/Home.md"), HOME).unwrap();
        Vault(dir)
    }

    pub fn root(&self) -> PathBuf {
        self.0.join("vault")
    }

    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root().join(rel)).unwrap_or_default()
    }

    pub fn serve(&self) -> String {
        let config = Config {
            claude_dir: self.0.join("claude"),
            tmux_socket: Some("/nowhere".into()),
            vault: self.root(),
            data: self.0.join("data"),
            clients: vec![[127, 0, 0, 1].into()],
        };
        format!("http://{}", serve(config))
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn serve(config: Config) -> SocketAddr {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            let app = router(config).into_make_service_with_connect_info::<SocketAddr>();
            axum::serve(listener, app).await.unwrap();
        });
    });
    rx.recv().unwrap()
}

pub fn http() -> ureq::Agent {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10)));
    config.http_status_as_error(false).build().into()
}
