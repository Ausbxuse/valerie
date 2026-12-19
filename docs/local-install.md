# Local Valerie on Ubuntu

Use a recent Nix on x86-64 Linux. From a checkout of this tree, install into your user profile with one command.

```sh
nix --extra-experimental-features 'nix-command flakes' profile add .#local
```

Run `valerie` or open **Valerie** in the app menu. If your desktop session does not see Nix profile entries, `valerie setup` writes a user launcher and `valerie setup --remove` removes it. To try the app without adding it to the profile, use `nix run .#local` with flakes enabled. Install only one Valerie desktop variant per profile. Both provide the same command and desktop entry.

## What runs

The local package starts its own server on a free IPv4 loopback port, with a fresh random API path sent over a pipe. The server exits with the desktop. A separate worker already on port 7900 can keep running. There is no background user service to configure, and the app does not need SSH, Tailscale, a remote hub, or another machine's Git checkout.

`valerie devices` should list this computer alone. Agent and note directories can appear after the first launch. The local session lives under `~/.local/state/valerie-new/local/` and its transfer records under `~/.local/share/valerie/local/`. Existing desktop preferences and local agent files are shared. Local mode controls host connections. Websites, remote images, and tools you run can still access the network.

To opt into a hub for a launch, use `VALERIE_SERVER=http://your-hub:7900 valerie`. This switches to the network session. For persistent settings see [Connecting Valerie to other machines](connections.md). A configured desktop hub also opts the local package into network mode. The default flake package is the standalone app.

## Offline installation

On a build machine, run `scripts/local-cache /path/to/valerie-local` with a new directory outside the checkout. Copy that directory intact to the Ubuntu machine. Run the installer from its parent directory.

```sh
./valerie-local/install
```

The installer imports a content-addressed Nix binary cache and adds the app to your profile. It needs Bash and Nix. It works without a compiler, source checkout, signing-key changes or network access. Only run installers from a trusted source. The copied directory can be removed after installation.

Use `nix profile list` to find the installed entry and `nix profile remove NAME` to remove it. Removing a profile entry preserves your notes, agent data, settings and sessions.

## Packaging checks

Nix packages and `nix develop` both use the public Zed revision pinned in Cargo and apply `nix/gpui.patch` in the vendored sources. Use the dev shell for Cargo commands. When changing the revision, refresh the patch against that public base and update the fixed vendor hash in `package.nix`.

For an isolated integration check on a Linux system with user namespaces, Python 3, util-linux and iproute2, run the following from the checkout.

```sh
app=$(nix build --no-link --print-out-paths .#local)
scripts/local-test "$app/bin/valerie" "$app/libexec/valerie-server"
```
