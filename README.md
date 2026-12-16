<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="site/assets/neordr-wordmark-dark.svg">
    <img src="site/assets/neordr-wordmark.svg" alt="Neordr" width="360">
  </picture>
</p>

<p align="center"><strong>Neovim is your multiplexer.</strong></p>

<p align="center">
  <a href="https://github.com/derekstavis/neordr/actions/workflows/ci.yml">CI</a> ·
  <a href="https://github.com/derekstavis/neordr/releases">Releases</a> ·
  <a href="docs/installation.md">Installation</a> ·
  <a href="https://derekstavis.github.io/neordr/">Website</a>
</p>

Neordr turns **Neovim into a multiplexer for [Moshi](https://getmoshi.app/docs/herdr)**.
Pick up your work from a phone, tablet, or desktop, anywhere you can reach
your host. Chat with a coding agent, switch to its terminal, then edit the
file beside it with your own plugins and keymaps.

| In Neovim | In Moshi with Neordr on main |
| --- | --- |
| Each connected Neovim instance | A workspace in the Herdr picker |
| Each tabpage | A tab in that workspace |
| Each running terminal buffer | A pane you can select and type into |
| A supported agent in a managed terminal | **Chat** when Moshi's hooks detect its conversation |
| Your full editor, including file windows and terminals | **Term** with the selected pane focused |

Imagine checking a coupon fix on your phone. Open the storefront workspace
and ask the agent about discounts larger than the order. Switch from Chat to
Term to inspect the calculation, select the test pane, then check a migration
in a second Neovim workspace. Both editors keep running on your host.

[Try the interactive walkthrough](https://derekstavis.github.io/neordr/#demo)
· [Connect Moshi](docs/installation.md#connect-moshi)
· [Compatibility limits](#compatibility-and-limits)

## Get started

**Try main without editing your config.** On macOS or Linux, install Neovim
0.12+, Git, rustup, and Python 3.10+. Run this in a terminal. The first run
builds the CLI. No client account, agent, or plugin manager is needed.

```sh
git clone https://github.com/derekstavis/neordr.git
cd neordr
git submodule update --init vendor/herdr
python3 scripts/demo.py
```

1. In the **storefront** shell, run `python3 checkout.py`. After the first check,
   press **Ctrl-B**, then **q** to detach.
2. Choose **2** and press Enter to open the scripted review pane. Press Enter
   in the pane to see the result. Detach again and choose **3** to open the
   **accounts** workspace. Run `python3 migrate.py` there.
3. Detach and choose **1**. Press Enter to finish the checkout tests right
   where you left off. Detach and enter **q** at the menu to discard both editors.

This CLI demo shows how workspaces and panes map to Neovim. For Chat View,
[set up Moshi and its hooks](docs/installation.md#connect-moshi) and start
Claude Code or Codex in a new `:NeordrTerm`.

The demo runs real commands as your user in a temporary home. Use only trusted
commands. See the [example projects](examples/demo) and
[how recordings are generated](docs/development.md#website-demos).

## Use your own config

**Published v0.1.0** comes with a matching Lua plugin and prebuilt binaries for
macOS and Linux on ARM64 and x86-64. Follow the
[archive or plugin manager instructions](docs/installation.md#install-a-release).
Run `:NeordrTerm`, then use `neordr session list` in another terminal and
`neordr session attach SESSION_NAME` with the name it prints.

**Development version on main (planned v0.2.0)** adds grouped workspaces,
`:checkhealth neordr`, `:help neordr`, and service management.
[Build from source](docs/installation.md#build-from-source) and use the plugin
from that checkout. Attach with `neordr session attach default`. The sections
below describe main.

- **Moshi** — [Configure the host, hooks and Herdr alias](docs/installation.md#connect-moshi).
  Start Claude or Codex in a fresh `:NeordrTerm`. Choose Term to edit or Chat
  to follow a detected conversation. Answer approvals from one client at a time.
- **Herdr** — [Use the original TUI](docs/installation.md#connect-herdrs-interactive-interface)
  to switch between workspaces and terminal buffers.
- **Existing terminal plugin** — [Connect Lua callbacks](docs/local-setup.md#terminal-plugin-adapters)
  to keep your own splits and job lifecycle.

## How it fits together

```mermaid
flowchart LR
  M[Moshi and moshi-hook] --> R[Neordr session router]
  R --> B[Per-editor bridge]
  H[Herdr interactive client] --> R
  B --> N[Neovim RPC and remote UI]
  N --> E[Editor buffers]
  N --> T[Terminal jobs: shells, Claude, Codex]
```

Neovim owns editor state, terminal processes, and rendering. The default session
groups editors: each Neovim process is one workspace, each native Neovim tabpage
becomes a Herdr tab, and running terminal buffers become Herdr panes within that
tab. File windows remain part of the full Neovim editor view and are not listed
as Herdr panes.
Creating a workspace launches a detached headless editor in its directory,
loading your Neovim configuration. Several workspaces can use the same directory.
Closing a workspace exits its editor and jobs, including editors opened locally;
modified file buffers must be saved first. Disconnecting a client or stopping
Neordr leaves editors running.
Moshi reads the agents' own transcripts; Neordr does not parse conversations or
run a model.

The complete Herdr API and endpoint schema is generated from an **unmodified,
pinned upstream Git submodule**. Dispatch, routing, and endpoint messages use
those types without maintaining a second schema or building Herdr's terminal
engine. Full schema coverage does not imply support for every Herdr operation.
See [contract generation](build_support/README.md) and the
[architecture notes](docs/design.md).

## Diagnostics and Moshi control mode

Run `neordr restart` to replace the shared router and reachable editor bridges
without stopping Neovim, modified buffers, or terminal jobs. Remote clients may
need to reconnect. This restarts Neordr processes; it does not reload Lua already
in a running editor. See [operating notes](docs/local-setup.md#restarting-neordr).

Run `neordr doctor` (or `neordr doctor --json`) to compare registered editors,
attached UI sizes, bridge/router health, Moshi discovery and saved hook records.
Use `--session NAME doctor` to inspect one editor or `doctor --gateway-port PORT`
for a nondefault local Moshi gateway. `:checkhealth neordr` includes the current
editor's report. These checks never start services, send input, or change agent
settings. Conversation discovery and transcript readability are distinct checks;
the doctor reports discovery and does not open chat contents.

Moshi's Herdr control mode is supported through
`herdr [--session NAME] terminal session control PANE_ID --takeover --cols 80 --rows 24`.
It focuses the requested terminal and renders the **full Neovim editor**.
`--takeover` accepts control without evicting other attached clients. All clients
still share the editor's layout, focus and size constraints. Closing a control
connection detaches only that remote UI.

## Compatibility and limits

| Area | Current behavior |
| --- | --- |
| Moshi | Discovery, Term view, Claude/Codex Chat View, terminal management, local approval flows, and Git worktree listing, opening, and creation. [Coverage and gaps](docs/audits/2026-12-10-moshi-herdr-update.md). |
| Herdr interactive UI | The default session groups editor workspaces; full editor rendering, terminal selection, creation, input, resizing, and detach. [Compatibility details](docs/herdr-interface.md). |
| Multiple clients | All clients share Neovim's focus and layout. The smallest attached UI constrains the editor size. |
| Agent status | Foreground Claude/Codex detection with activity inferred from observed terminal screens and titles; unrecognized states remain `unknown` or retain the last known state. |
| Capture | Visible and bounded recent terminal text. ANSI capture preserves rendered colors and styles for verifiable on-screen rows. Hidden or off-screen rows fall back to text. Exact soft-wrap reconstruction is unavailable. |
| Herdr features | Supported operations are a subset. Terminal panes group by Neovim tabpage; editor file windows, plugins, and direct binary terminal control/observation are not exposed as Herdr panes. Moshi uses the supported JSON-lines CLI adapter. |
| Platforms | macOS and Linux targets; no Windows support. Published build and test results are recorded in CI. |

Session and pane identities include the owning editor's generation. Stale
targets fail instead of silently selecting another terminal. The default Moshi
router also rejects Chat View input after a supported agent exits.

Moshi-hook 0.4.47 could deliver the same approval answer more than once.
With 0.4.78, Neordr's local test confirmed single delivery across 12 rounds of
three simultaneous submissions. A previously observed Moshi question card could
also remain on “Submitting” after Codex received the answer. Native-client card
completion was not part of this check. See the
[approval investigation](docs/audits/2026-10-16-codex-approval-completion.md).

See [operating notes](docs/local-setup.md) for shortcuts, socket ownership,
terminal adapters, remote-client lifetime, and known client limitations.

## Build and contribute

```sh
git clone https://github.com/derekstavis/neordr.git
cd neordr
git submodule update --init vendor/herdr
cargo build --release --locked
```

Only the top-level Herdr submodule is needed. If you already cloned without
submodules, run `git submodule update --init vendor/herdr` before building.
Rust tooling uses the repository's pinned toolchain. Run `bash scripts/check.sh`
for the CI suite, and `bash scripts/check-moshi.sh` for optional synthetic
compatibility tests against an installed Moshi hook.

Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the
[development guide](docs/development.md) for tests, architecture boundaries, and
release conventions. Third-party client binaries are supplied separately and
are not redistributed with Neordr.

Neordr is an independent project. Thanks to
[Neovim](https://neovim.io/), [Herdr](https://github.com/herdrdev/herdr), and
[Moshi](https://getmoshi.app/) for the interfaces that make it possible.
