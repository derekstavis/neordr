# Launch communications (working draft)

Target: Neordr v0.2.0 general release. Confirm all claims and links against the
published release before sharing. Do not publish this draft as-is on Hacker News:
its [guidelines](https://news.ycombinator.com/newsguidelines.html) ask authors to
write their own text and not automate posting.

## Audience and positioning

Start with Neovim users who already run shells, tests, Claude Code or Codex in
terminal buffers and want to pick a specific job from another device. Moshi
users who keep moving between Term and Chat are the closest fit. People who
only need remote file editing have less reason to adopt a bridge. This is a
positioning hypothesis based on workflows, with no usage survey behind it.

| Existing workflow | What it handles well | When to show Neordr |
| --- | --- | --- |
| [tmux](https://github.com/tmux/tmux/wiki/Getting-Started) | Reattaching a terminal session with its own panes | The job the user wants is inside a Neovim split. |
| [Herdr in Moshi](https://getmoshi.app/docs/herdr) | Agent-aware workspaces and pane selection | The developer wants those controls with Neovim owning the jobs. Herdr is also a client. |
| [distant.nvim](https://github.com/chipsenkbeil/distant.nvim) | Working with remote files and programs from a local editor | The developer wants the existing host editor, its unsaved buffers and running processes. |

Lead with the split and show the result after reconnect. Follow with the
Moshi sidebar and hooks for agent users. Ask early users which terminal
plugin they use, whether their first detach worked and where setup stalled.
Track these through voluntary issue reports. Avoid collecting transcripts.

## Short introduction

I run tests and coding agents inside Neovim. When I step away, I still want
to pick a specific terminal and see the code around it. Neordr exposes those
buffers to Moshi and the Herdr TUI. [Try a recorded session](https://derekstavis.github.io/neordr/#demo)
or [run a disposable workspace](https://github.com/derekstavis/neordr#get-started)
on macOS or Linux with Neovim 0.12+. The demo uses main. Clients share focus
and layout, so detach a small screen when you're done.

## Channels

- **Hacker News:** submit the working repository or release as a Show HN once it
  is public and usable. Write the title and any discussion yourself, following
  the [Show HN guidelines](https://news.ycombinator.com/showhn.html). Be available
  to answer technical questions.
- **Reddit:** r/neovim is the first choice because Neordr is specifically for
  Neovim users; its [feed](https://www.reddit.com/r/neovim/) includes plugin
  showcases. Check the current community rules and flair before posting; the
  rules page could not be read reliably during preparation. Explain the workflow
  and limitations, and include a demonstration and repository link.
- **Twitter/X:** share a short description, demo, and repository link. Reply with
  installation requirements and release notes if they do not fit in the post.

## Facts to cover

- The full Neovim editor and its terminal jobs remain on the host; users connect
  through Moshi or Herdr and can detach and reconnect.
- Neordr provides compatible interfaces; Moshi and Herdr are separate projects.
- The release needs Neovim 0.12 or later, plus the Neordr binary and Lua plugin.
- macOS and Linux builds target x86-64 and ARM64. The release notes and
  installation guide should state the precise platform requirements.
- Clients share Neovim's focus and layout, and Neordr supports a subset of Herdr
  operations. Include any unresolved approval and client limitations.

## Demonstration

Use the [generated recordings](development.md#website-demos). The review dialogue is scripted.
Record real client screens separately before making specific mobile UI claims.

## Before posting

Verify public links and downloads while signed out, complete the release checks,
and ensure someone is available to respond to installation and bug reports.
Do not solicit votes or coordinate engagement on Hacker News.
