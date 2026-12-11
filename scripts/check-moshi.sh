#!/usr/bin/env bash
# Opt-in tests for an installed moshi-hook. Uses isolated synthetic agents only.
set -euo pipefail
export XDG_STATE_HOME
XDG_STATE_HOME=$(mktemp -d /tmp/neordr-moshi-state-XXXXXX)
trap 'rm -rf "$XDG_STATE_HOME"' EXIT
cd "$(dirname "$0")/.."
export TERM=xterm-256color
unset NVIM HERDR_SESSION HERDR_ENV HERDR_PANE_ID
"${MOSHI_HOOK_BIN:-moshi-hook}" version
cargo build --locked --bin neordr
export NEORDR_BIN="$PWD/target/debug/neordr"
for test in moshi approval moshi_approval_lifecycle moshi_interactions moshi_create moshi_worktree moshi_legacy_sessions; do
    python3 "tests/${test}_smoke.py"
done
if [[ ${NEORDR_TEST_WEB:-0} == 1 ]]; then
    python3 tests/moshi_web_smoke.py
fi
