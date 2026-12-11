# Moshi-hook 0.4.78 Herdr contract audit

**Original finding: Open worktree failed even with a valid workspace ID.** The hook's Herdr adapter
sends `worktree.open`, but Neordr has no handler for it. The router's generic
unsupported-method error becomes a misleading workspace error at the Moshi
gateway. Selecting the workspace again did not fix it.

The follow-up implementation adds worktree list, open, and create on the JSON
bridge, directional layout and focus, and pane moves between tabs in the same
editor. The table below records the baseline before these changes. Cross-editor
live moves remain unsupported. After the change, Moshi 0.4.78
passed `mux dump` and `mux restore --dry-run` against an isolated two-pane
workspace. Live migration and agent resumption were not verified.

## After adding ANSI capture

The bridge now accepts `pane.read` with `format: "ansi"`. The installed hook's
`HerdrAdapter.CaptureStyled` passes `visible` to the ANSI reader. Neordr can
return the colors and styles of rows that match the current rendered grid.
Off-screen, hidden, or obscured rows retain their text without styling. This
does not provide a full styled scrollback dump or prove how each native Moshi
client uses the result.

The remaining gaps found in the **Herdr TUI** paths of 0.4.78 are mostly partial
implementations or CLI semantics, not missing JSON method names:

| Moshi path | Remaining gap |
| --- | --- |
| Sidebar Move to Workspace | `pane.move` can move within one editor. The hook also sends moves to a different or new workspace, which Neordr rejects rather than restarting or losing the running job. |
| Live mux migration | `loopbackMigrateMux.CloseCommand` builds a `herdr … workspace close … --confirmed true` CLI command. Neordr handles `.close` over JSON, but its CLI does not accept that command. Restore also types resume commands through the bridge, which restricts what the default router may type into an idle shell. A successful dump and dry-run do not exercise either path. |
| Agent launch and input into idle shells | `createHerdrWorkspace`, `launchHerdrAgent`, and the migration and paste adapters use `pane.send_text` / `pane.send_keys`. Neordr routes them but limits idle-shell launch through the default router to fresh terminals, bare `claude` or `codex`, then Enter. Other launchers, command arguments, or literal input to an idle shell are not covered by that route. |
| Herdr sidebar setting and control takeover | Moshi's CLI calls to `config check`, `server reload-config`, and `terminal session control --takeover` are accepted. The Herdr sidebar setting has no effect on Neovim's UI, and takeover does not evict another UI. |

I did not find another wholly unhandled JSON verb on the Herdr paths traced in
this build. This is a bounded binary audit, not proof of all runtime branches
or a list of every API in the Herdr schema. Calls to the separate Herdr Core,
Rex, and tmux drivers were excluded.

## Evidence

The installed Darwin ARM64 binary at `/opt/homebrew/bin/moshi-hook` identifies
itself as `github.com/rjyo/moshi/app-hook` v0.4.78, revision
`8871b683fe6fa1167e3246991f3830b87e6639cd`, built with Go 1.27.5. Its SHA-256 is
`add1e7484a576a53d22f47ca9456be96b18493c7c0f57868178074625aa04724`.

The audit used the Mach-O Go function table to map ARM64 call targets and
string references to individual Herdr adapter functions. That matters because
the binary also contains Herdr Core, tmux, and Rex code. A string anywhere in
the executable does not establish a dependency of the Herdr TUI adapter.
I compared the references with Neordr's typed dispatch and ran the real hook
against an isolated Neordr router and editor for the operations below. No live
services, working trees, or agent sessions were modified.

| Feature | Binary evidence | Neordr result |
| --- | --- | --- |
| List, prepare, open, and create worktrees | `listHerdrWorktrees` and `prepareHerdrWorktree` use `worktree.list`. `openHerdrWorktree` uses `worktree.open`. `createHerdrWorktree` uses `worktree.create`. | All four HTTP actions returned 400 with the same unsupported-method message when given a real workspace ID. Without the ID, Open returned a different validation error naming `workspaceId` and `path`. |
| Move to Workspace | `moveHerdrPane` uses `pane.move`, including the path for a single-pane tab. Within-workspace reorder uses `tab.move` instead. | A real Moshi move request returned 500 at `pane.move`. A running terminal belongs to its Neovim process, so cross-workspace move is not equivalent to creating a new pane or reordering a tab. |
| Directional layout and focus | `herdrWorkspaceLayout` and the migration layout reader call `herdrPaneLayoutFor`, which references `pane.neighbor`. The legacy shell focus path also uses `pane.focus_direction`. | `pane.layout` succeeds, but `pane.neighbor` and `pane.focus_direction` both fail even with an explicit pane ID. Exact `pane.focus` is already implemented. This establishes a missing layout query and fallback, not a failure of all focus or minimap behavior. |
| Styled terminal capture | The Herdr terminal adapter exposes `CaptureStyled` and the binary has `ReadPaneANSI`. | An explicit ANSI `pane.read` returns `unsupported_format`. The point at which the app falls back to text was not verified. |
| Migrate, Dump, and Restore | The Herdr migration path collects pane process facts and calls the same layout helper. Its loopback adapter also exposes create-group, create-tab, split, input, and close operations. | The missing neighbor query is confirmed. Whole-workspace migration and restore were not run. Existing creation primitives are not proof that restoring or resuming agents works. |

The pinned Herdr schema already defines these methods. The relevant gap is
dispatch and behavior, not upgrading the schema or adding a `target()` case
alone. In particular, blindly forwarding worktree requests to a named bridge
would still fail because the editor backend does not implement them either.

## Recommended implementation order

1. **Worktree discovery and Open.** Implement typed `worktree.list` and
   `worktree.open` for the Herdr adapter. Resolve the source by its live
   workspace ID and accept only genuine checkouts listed by Git for that repo.
   Reuse an existing Neordr workspace for the same checkout, or create one and
   return the typed worktree/workspace metadata. Opening must not create a Git
   branch or a checkout. Test the actual hook's List, Prepare, and Open actions.
2. **New worktree.** Implement `worktree.create` as a separate Git mutation.
   Distinguish existing branches from new branches and return a clear error if
   the checkout succeeds but opening its workspace fails. Deleting worktrees is
   outside the verified Moshi workflow.
3. **Directional layout.** Implement the read-only `pane.neighbor` using visible
   Neovim windows, then `pane.focus_direction` using the same neighbor rule.
   Test the Moshi layout returned for a real split and exclude hidden buffers
   from directional navigation rather than inventing screen positions for them.
4. **Defer state transfer and styled capture until justified.** Don't simulate a
   live cross-workspace move by silently restarting the job. Test read-only
   migration dump and dry-run restore before claiming migration support. For
   ANSI capture, first identify which workflows degrade without it and whether
   Neovim can supply the required styled terminal history.

Relevant upstream docs are [Moshi's Sidebar](https://getmoshi.app/docs/sidebar)
and [Migrate, Dump and Restore](https://getmoshi.app/docs/multiplexer-migrate).
