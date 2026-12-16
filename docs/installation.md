# Installation

Neordr consists of a Rust executable and a Neovim plugin in the same repository.
Install the binary and choose one plugin installation method below. Moshi and Herdr are optional clients, installed separately.

**Release status:** v0.1.0 is the latest published release. This guide also
describes upcoming v0.2.0 functionality on `main`, including health checks,
help, and router service management. To use those features before the release,
[build from source](#build-from-source) and install the matching `main` plugin.

To try a temporary editor with no permanent installation, follow the
[local demo](../README.md#get-started). Skip the release steps when using main.

## Requirements

- Linux or macOS, on x86-64 or AArch64 / Apple Silicon.
- Neovim **0.12+** on `PATH`. Testing uses **0.12.5**. Neordr depends on
  `--remote-ui`, `:detach`, and the experimental `nvim__exec_lua_fast` API;
  older Neovim releases are not supported.
- For direct downloads use `curl` and `tar`. For source builds: Git
  and Rust via rustup. Release archives can also be downloaded in a browser.

## Install a release

Check the [release list](https://github.com/derekstavis/neordr/releases) for a
published version. Release archives include the binary, Lua files, documentation,
and license notices. Select the target matching the **host running Neovim**:

| Host | Target |
| --- | --- |
| Linux, Intel / AMD 64-bit | `x86_64-unknown-linux-gnu` |
| Linux, ARM 64-bit | `aarch64-unknown-linux-gnu` |
| macOS, Intel | `x86_64-apple-darwin` |
| macOS, Apple Silicon | `aarch64-apple-darwin` |

Linux builds use Ubuntu 24.04 and target glibc 2.39 or newer; these are not
musl/Alpine binaries. macOS binaries target macOS 13 or newer. Neovim itself
must also support your operating-system version.

The example below selects Apple Silicon. Set `version` and `target` for your
release and machine, then run in a temporary directory:

```sh
version=v0.1.0
target=aarch64-apple-darwin
archive="neordr-${version}-${target}.tar.gz"

base="https://github.com/derekstavis/neordr/releases/download/$version"
curl -fLO "$base/$archive"
curl -fLO "$base/SHA256SUMS"
```

Verify the downloaded archive against `SHA256SUMS` before extracting it. On
macOS:

```sh
grep -F "  $archive" SHA256SUMS | shasum -a 256 --check
```

On Linux:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

Check that your selected archive is reported as `OK`. The checksum manifest
comes from the same release; it verifies archive integrity, not an independent
publisher signature.

```sh
mkdir package
tar -xzf "$archive" -C package --strip-components=1
mkdir -p "$HOME/.local/bin"
install -m 755 package/bin/neordr "$HOME/.local/bin/neordr.new"
mv "$HOME/.local/bin/neordr.new" "$HOME/.local/bin/neordr"
```

Add `~/.local/bin` to your shell's `PATH` if needed:

```sh
export PATH="$HOME/.local/bin:$PATH"
neordr --version
```

The release workflow packages binaries; it does not currently provide Apple
notarization. The binary is replaced atomically so a rebuild or upgrade cannot
truncate an executable that is already running.

## Install the Neovim plugin

Choose **one** method: a plugin manager, the release archive, or a source
checkout. Do not leave a second copy of `lua/neordr` on `runtimepath`; Neovim may
load an older module before your updated plugin.

Plugin-manager installation uses the repository's `lua/` and `doc/` directories.
It needs neither Cargo nor initialized Git submodules. The executable is
installed separately by the previous step; there is no build hook or automatic
binary download.

The examples below pin the plugin to the currently published v0.1.0. Use the
same tag for the plugin and binary. For a source build, use `main` for both.
Development versions may change, so update the binary when the plugin's
compatibility check requests it.

### vim.pack

Add this to `init.lua` before configuring plugins that start terminal jobs:

```lua
vim.pack.add({
  { src = 'https://github.com/derekstavis/neordr.git', version = 'v0.1.0' },
})
require('neordr').setup()
```

See [Neovim's package documentation](https://neovim.io/doc/user/pack/) for
installation and update behavior.

### lazy.nvim

Add this plugin specification to your existing `lazy.nvim` configuration:

```lua
{
  url = 'https://github.com/derekstavis/neordr.git',
  tag = 'v0.1.0',
  submodules = false,
  lazy = false,
  main = 'neordr',
  opts = {},
}
```

`opts` calls `require('neordr').setup()` at startup. Keep `lazy = false` so the
editor is discoverable before any Neordr command is invoked. If another plugin
starts terminal jobs during setup, make Neordr its dependency and use the
[terminal adapter contract](local-setup.md#terminal-plugin-adapters).
See [lazy.nvim's specification](https://lazy.folke.io/spec).

### Release archive without a plugin manager

After extracting the archive in the binary installation step:

```sh
mkdir -p "$HOME/.local/share/neordr"
cp -R package/share/neordr/. "$HOME/.local/share/neordr/"
```

Add this to `init.lua`:

```lua
vim.opt.runtimepath:prepend(vim.fn.expand('~/.local/share/neordr'))
require('neordr').setup({ bin = vim.fn.expand('~/.local/bin/neordr') })
```

New release archives include the help index; plugin managers generate it
automatically. When copying help files by hand, regenerate the index with
`:helptags ~/.local/share/neordr/doc`. The `v0.1.0` archive predates the help file.

### Verify setup

The default executable is `neordr` on Neovim's `PATH`. If your editor inherits a
different environment from your shell, set `bin` to its absolute path in
`setup` (or in `opts` for `lazy.nvim`).

The setup starts a bridge for this editor and ensures the shared router is
running. With v0.1.0, session names are generated from the initial directory
and editor identity. In the upcoming v0.2.0, editors appear as workspaces in
the default session.

With a source build of the upcoming v0.2.0, restart Neovim and run
`:checkhealth neordr`. Health checks inspect readiness without restarting your
editor or terminal jobs. See `:help neordr` for options. These commands are not
available in the v0.1.0 plugin.

Run `:NeordrTerm` to open a managed shell in a split, then `:NeordrStatus`
to see its session name. In another terminal:

```sh
neordr session list --json
neordr --session SESSION_NAME rpc pane.list
neordr session attach SESSION_NAME
```

Use a name returned by `session list` (`default` on the upcoming v0.2.0).
Attachments share your
editor's state. Detach with Ctrl-B, q or `:detach`; quitting Neovim stops its
terminal jobs.

## Run the router as a service

This feature is available on `main` and is planned for v0.2.0; it is not in
the v0.1.0 release.

The shared router starts on demand, but a router started from an ssh login or
another service passes that launch context to every workspace it creates. On
macOS this is the Background session: no display, no GUI services, so tools such
as `screencapture` fail and keychain access can be unavailable. Installing the
router as a user service gives it, and its workspaces, the clean session of your
own login instead.

```sh
neordr service install     # launchd agent (macOS) or systemd user unit (Linux)
neordr service status
neordr service restart     # replaces only the service router; workspaces keep running
neordr service uninstall   # workspaces keep running
```

To replace both the router and reachable editor bridges without stopping
Neovim or terminal jobs, run `neordr restart`. Remote clients may need to
reconnect. Running Lua modules are not reloaded by this command.

Installing is safe while Neovim workspaces and a router are running. It does not
stop the running router: the service's router waits behind it and takes over the
next time a router is needed after that process exits. `neordr doctor` reports
whether the service is installed.

- macOS writes `~/Library/LaunchAgents/dev.neordr.router.plist` and loads it into
  your GUI session, even when you run the command over ssh. With nobody logged in
  at the console it falls back to the per-user background domain and warns.
- Linux writes `~/.config/systemd/user/neordr.service`. Run
  `loginctl enable-linger $USER` to keep it running after you log out.
- The service captures your current `PATH` plus the usual tool locations. Re-run
  `install` after moving the binary; it records the binary's absolute path.
- Granting Screen Recording to workspace tools is a separate macOS permission and
  applies to the `neordr` binary. It may need to be granted again after an update
  unless the binary has a stable signing identity.

## Connect Moshi

For the workspace model shown on the website, [build main](#build-from-source)
and enable Neordr in your normal Neovim config. Open Neovim in two projects.
Run `:NeordrTerm` in each. Both editors appear as workspaces and every
running terminal buffer becomes a pane.

Install and configure Moshi's host service and Claude/Codex hooks following
[Moshi's documentation](https://getmoshi.app/docs/herdr). Neordr uses the
existing binaries and agent transcript readers.

Claude profiles using `CLAUDE_CONFIG_DIR` need Moshi hooks in that profile's
`settings.json` too. Hooks installed in `~/.claude/settings.json` do not cover
another configuration directory. Without them Moshi can detect the Claude
process while Chat View has no conversation ID or transcript to display.
Check the profile used by the agent, rather than only the shell's default profile.

Known limitation: Codex builds using a shared app-server daemon may leave Moshi
unable to associate the terminal process with its transcript. The daemon owns
the rollout files, and its inherited pane identity can belong to another editor.
Automatic discovery for this mode remains unresolved; changing personal agent
title settings is not a Neordr installation requirement. See the
[investigation](audits/2026-09-25.md#follow-up-retained-ui-and-shared-codex-daemon)
for the verified behavior and limits of the temporary title workaround.

Moshi expects a command named `herdr`. If that path is available, create the
compatibility alias:

```sh
ln -s neordr "$HOME/.local/bin/herdr"
command -v herdr
herdr --version
```

This deliberately does not overwrite an existing file. If you already use
Herdr, keep its real executable separately and arrange your Moshi host's `PATH`
so it resolves the intended alias. Neordr's router and a real Herdr server
cannot own the same default Herdr socket at the same time.

Reconnect Moshi to the host. On v0.1.0, choose the generated session name.
On main, select **default** in the **Herdr** picker. Its sidebar contains one
workspace per Neovim editor.
From your phone, tablet, or desktop, select a workspace and a pane. For a
new `claude` or `codex` process with a detected conversation, choose **Chat**
to send a message. Choose **Term** to see the same terminal alongside your
files and edit them in Neovim. Shell panes use Term directly.
Start agents after enabling the integration so they inherit its environment.

## Connect Herdr's interactive interface

On main, keep an actual Herdr executable at a separate path from the Moshi alias:

```sh
/path/to/herdr --session default
```

Herdr supplies its sidebar and terminal interface around Neovim's full editor.
The default session serves both Moshi's JSON API and Herdr's interactive UI.
See [Herdr interface compatibility](herdr-interface.md) for supported versions
and input behavior. Herdr is not included in Neordr release archives.

## Build from source

```sh
git clone https://github.com/derekstavis/neordr.git
cd neordr
git submodule update --init vendor/herdr
cargo build --release --locked
mkdir -p "$HOME/.local/bin"
install -m 755 target/release/neordr "$HOME/.local/bin/neordr.new"
mv "$HOME/.local/bin/neordr.new" "$HOME/.local/bin/neordr"
```

Run `pwd` inside the repository. Substitute its absolute path for `~/path/to/neordr`
below and add these lines to `init.lua`. Use this checkout as the Lua runtime:

```lua
vim.opt.runtimepath:prepend(vim.fn.expand('~/path/to/neordr'))
require('neordr').setup({ bin = vim.fn.expand('~/.local/bin/neordr') })
```

Only `vendor/herdr` needs initialization; its nested engine submodules are not
built. The generator requires the reviewed, clean upstream revision. See
[contract source](../build_support/README.md) for offline builds and updates.

## Terminal plugins and custom sockets

The built-in `:NeordrTerm` works without another terminal plugin. To preserve an
existing plugin's panel and job lifecycle, configure the callbacks in the
[operating notes](local-setup.md#terminal-plugin-adapters).

To bridge an already running editor with a custom `--listen` socket, run:

```sh
neordr router --background
neordr --session my-editor serve --nvim /path/to/nvim.socket
```

The bridge runs in the foreground until interrupted or the editor exits.
`neordr discover --socket /path/to/nvim.socket --json` validates that socket;
discovery alone does not register it as a Herdr session.
