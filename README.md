# Valerie

Valerie is a Linux desktop workspace for coding agents. It brings conversations, terminals, files, notes and a browser into one window. You can follow local Codex and Claude Code sessions or connect to a private hub for work across several machines.

## Install on Ubuntu

On x86-64 Linux with a recent Nix installation, run

```sh
nix --extra-experimental-features 'nix-command flakes' profile add github:Ausbxuse/valerie#local
```

Start `valerie` from a terminal or the application menu. The first build can take a while. To try it without installing, use `nix --extra-experimental-features 'nix-command flakes' run github:Ausbxuse/valerie#local`.

The desktop starts a private loopback server and stops it when you exit. No SSH account or remote workspace is required. Install and sign in to the agent tools you want to use separately. Run `valerie devices` to check the visible devices.

- [Installation, offline distribution and removal](docs/local-install.md)
- [Remote connections and per-machine settings](docs/connections.md)
- [Architecture and source map](ARCHITECTURE.md)

## Remote access

Keep hostnames and addresses in `~/.config/valerie/hosts.json` on each computer. Run `valerie --check-config` after changing settings. The persistent server can read files and control terminals. Use an SSH tunnel or a trusted private network and keep its API off the public internet.

## Development

```sh
nix develop
cargo test --locked --workspace
```

The development shell and Nix packages apply the same GPUI changes to a pinned public Zed revision. The [Apache license notice](LICENSE-APACHE) covers Zed's GPUI code, including the modified Linux platform in `vendor/gpui_linux` and changes in `nix/gpui.patch`.
