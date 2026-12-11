# Moshi and Herdr compatibility review, December 10, 2026

Neordr targets the Herdr TUI and Moshi's Herdr driver. Herdr Core (`hc`) and the
Herdr desktop app are separate products with a separate interface. A newer
release of either is not a reason to change the TUI contract pin.

## Herdr

The latest stable TUI release is still **0.9.5**, already pinned by Neordr.
The December 5 preview at `47171967debc` keeps protocol 22 and endpoint
generation 1. Its `src/protocol` tree and generated JSON API schema contents
match the stable pin. Its Rust API schema source now uses operation and CLI
projection macros, so the contract extractor needs work before the pin can
move even though the published wire contract is unchanged.

The official macOS ARM64 binaries for both versions passed the CLI requests,
editor rendering and editing, native tab creation and switching, terminal input,
stale input rejection, bracketed paste, resize, and clean detach checks. The
subsequent large semantic `TextCommit` check in Neordr's own endpoint fixture
failed with both versions on Neovim 0.12.6. That check runs after the actual
Herdr client detaches, so it is not evidence of a preview protocol break.

Keep the stable pin. Treat Herdr Core and desktop support as a separate adapter
project, including terminal identity, Spaces, lifecycle, and subscriptions.

[Herdr 0.9.5](https://github.com/herdrdev/herdr/releases/tag/v0.9.5),
[December 5 TUI preview](https://github.com/herdrdev/herdr/releases/tag/preview-2026-12-05-47171967debc),
[Herdr Core changelog](https://github.com/herdrdev/herdr-core/blob/master/CHANGELOG.md),
and [desktop changelog](https://github.com/herdrdev/herdr-app/blob/master/CHANGELOG.md).

## Moshi

The latest published host hook was **0.4.78**. The smoke fixtures now recognize
the renamed `agent-usage-collection` setting while retaining the older
`usage-collection` name for old hooks. The setup only touches disposable test
configuration. No live services or installations were changed.

The [binary-level Herdr contract audit](2026-12-10-moshi-hook-herdr-contract.md)
reproduces the worktree and pane-move failures and identifies the directional
layout and styled-capture gaps.

| Upstream feature | Neordr status |
| --- | --- |
| Herdr discovery, input, and Chat View | Verified using the real hook and isolated Claude/Codex fixtures. The native phone and desktop clients were not exercised. |
| Concurrent approval answers | Verified against 0.4.78. All 12 rounds returned one accepted answer and two conflicts, with input delivered once to the correct pane. This resolves the local reproduction from the November audit, not the separate native-client UI question. |
| Reorder within a workspace | The gateway accepted the operation, but moving a tab right landed one slot short. Neordr now passes the insertion boundary unchanged to Neovim. A direct backend check passed all 20 combinations across four tabs and five boundaries, preserving focus. The gateway test was not rerun after this change. |
| Move to Workspace | Unsupported for live panes and whole tabs. A Neordr workspace is a separate Neovim process that owns its terminal jobs. The existing `tab.move` only reorders tabs inside one editor. Moving a running job across editors needs a way to transfer ownership without restarting it. |
| Pane minimap | The JSON API projects terminal-window rectangles. Moshi's native minimap presentation and its behavior for hidden panes were not verified. |
| Chief and Hand Off | Not verified. Existing creation, capture and input primitives do not establish support for end-to-end orchestration or handoff. |
| Device-sealed approval forwarding and gentle-pi cards | Not covered by local Claude/Codex fixtures. |
| Herdr Core Spaces, worktrees and helper terminal trees | Unsupported through Neordr's Herdr TUI adapter. |

[Moshi 0.4.74](https://github.com/rjyo/homebrew-moshi/releases/tag/v0.4.74),
[Moshi 0.4.78](https://github.com/rjyo/homebrew-moshi/releases/tag/v0.4.78),
and [Moshi's Herdr Core integration](https://getmoshi.app/docs/herdr-core).

The local gateway smoke run reached workspace creation, terminal creation, fake
Claude/Codex launches, input, and stale-chat rejection before the reorder
assertion. The rest of that test, the legacy discovery test, and the web browser
test did not run in that invocation. The repository suite also found a stale
test expectation from the native-tab transition. The creation label belongs to
the pane, and the native tab defaults to its working directory. The test now
checks both and finds renamed tabs by stable ID.
