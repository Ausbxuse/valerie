//! Server startup options. Explicit arguments override per-machine settings.
use std::net::SocketAddr;
use std::path::PathBuf;

use valerie_proto::connections::{self, Server, Worker};

#[derive(Default)]
pub struct Options {
    pub server: Server,
    pub tmux_socket: Option<String>,
    pub vault: Option<PathBuf>,
}

pub fn read(name: &str) -> Result<(Options, SocketAddr), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    // A private tmux world has no access to the daily app's network configuration.
    let server = if args.iter().any(|a| a == "--tmux-socket") {
        Server::default()
    } else {
        connections::load()?.server
    };
    let mut opts = Options {
        server,
        ..Default::default()
    };
    opts.apply(args)?;
    let addr = opts.server.validate(name)?;
    Ok((opts, addr))
}

impl Options {
    fn apply(&mut self, args: Vec<String>) -> Result<(), String> {
        let mut args = args.into_iter();
        let mut workers = vec![];
        let mut listen = None;
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} requires a value"));
            match arg.as_str() {
                "--tmux-socket" => {
                    let path =
                        std::fs::canonicalize(value()?).map_err(|e| format!("tmux socket: {e}"))?;
                    self.tmux_socket = Some(path.display().to_string());
                }
                "--vault" => self.vault = Some(PathBuf::from(value()?)),
                "--worker" => {
                    let spec = value()?;
                    let (name, url) = spec.split_once('=').ok_or("expected --worker NAME=URL")?;
                    workers.push(Worker {
                        name: name.into(),
                        url: url.into(),
                    });
                }
                "--clients" => {
                    self.server.clients = value()?
                        .split(',')
                        .map(|ip| ip.trim().parse())
                        .collect::<Result<_, _>>()
                        .map_err(|_| "invalid --clients IP list")?;
                }
                "--collect" => self.server.collect = Some(value()?),
                "--valkrie" => self.server.valkrie = Some(value()?),
                "--tailnet" => self.server.tailnet = true,
                _ if !arg.starts_with('-') && listen.is_none() => {
                    listen = Some(
                        arg.parse()
                            .map_err(|_| "expected a listen address IP:PORT")?,
                    );
                }
                _ => return Err("unknown option or extra listen address".into()),
            }
        }
        if !workers.is_empty() {
            self.server.workers = workers;
        }
        self.server.listen = listen.or(self.server.listen);
        Ok(())
    }
}
