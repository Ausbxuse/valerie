# Connecting Valerie to other machines

A fresh `nix run .` starts a private server on this computer. No host file, SSH setup or VPN is required. Install the same package with `nix profile add .#local`. The separate `.#valerie` client expects a persistent server, by default on `127.0.0.1:7900`.

Each machine reads **its own** `$XDG_CONFIG_HOME/valerie/hosts.json`, normally `~/.config/valerie/hosts.json`. Keep this file outside the checkout and restrict it to your user with `chmod 600`. For a separate profile set `VALERIE_HOSTS` to an explicit filename. A missing explicit file is an error. Run `valerie --check-config` to validate the desktop and server settings. Restart the affected process after changing them.

## Desktop

To connect to a hub through an SSH tunnel, forward a local port to the hub's loopback server, for example with `ssh -NT -o ExitOnForwardFailure=yes -L 127.0.0.1:17900:127.0.0.1:7900 my-hub`. Use an alias from your SSH config and keep that session running.

```json
{
  "desktop": {
    "hub": "http://127.0.0.1:17900"
  }
}
```

Set `desktop.local` to a second, distinct server origin only when the desktop also runs a worker. Its agent list and past sessions are merged with the hub's. The GNOME agent dots extension reads the same settings. Use HTTP or HTTPS origins with explicit ports. Keep passwords, paths and query strings out of the URLs.

For a single launch, `VALERIE_SERVER` replaces the configured hub and skips the host file. `VALERIE_LOCAL` overrides the second origin, and an empty value disables it. To run the standalone package privately again, unset these variables and use a host file containing `{}` or remove the desktop section.

## Persistent server

A bare `valerie-server` listens on loopback and has no workers. A hub can follow other servers through SSH forwards. Use each worker's short hostname, which should also resolve as an SSH alias for terminal and editor access. The list preserves display order.

```json
{
  "server": {
    "listen": "127.0.0.1:7900",
    "workers": [
      { "name": "worker-a", "url": "http://127.0.0.1:17901" }
    ]
  }
}
```

A worker can use `{}` and the default loopback listener. Forward port 17901 on the hub to port 7900 on that worker. Server-to-server links use HTTP with an explicit port. Keep them inside an authenticated SSH tunnel or a trusted private network.

**Do not expose the agent API to the public internet.** It can drive terminals and read files. A persistent server trusts permitted source IPs. Loopback also trusts other users on that computer. For a private network bind, set `server.listen` to the private IP and port and `server.clients` to an explicit list of permitted IPs. Startup fails without that list. IP filtering does not encrypt traffic or authenticate individual users.

Optional server settings include `collect` for a transfer inbox origin, `valkrie` for a compatible fallback service, and `tailnet: true` to list transfer devices through Tailscale. Command-line flags take precedence. Explicit `--worker` flags replace the entire configured list. `--tmux-socket` skips personal settings for an isolated workspace. `--local` always creates a private server with an unpredictable API path, independent of host files.

## Optional development tools

The `development` object is only for contributors. Without a builder, `scripts/build-host` runs locally. Set `builder` to an SSH alias and `workspace` to a dedicated mirror suffix on the build machine (default `daily`). The mirror at `~/src/public/valerie-<suffix>` is synchronized with deletion, so keep other work out of it. Set the same builder name on the build host. Use `demo_ip` and `demo_clients` there to allow a workstation to reach an isolated demo over a private network. The defaults use loopback.

Only enable `development.deploy` on a workstation intended to install builds and restart the hub's user service via `scripts/run`. An optional `worker` names an SSH destination reachable from the builder. A nonzero `reverse_port` installs a reverse SSH forward on the hub to the workstation's loopback port 7900. To retire a previously installed tunnel, disable its `valerie-tunnel-<builder>.service` user unit. Keep SSH identities, keys, host aliases and jump hosts in SSH configuration.
