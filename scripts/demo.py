#!/usr/bin/env python3
"""Try Neordr locally or record verified snapshots for Pages."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import pty
import struct
import subprocess
import sys
import tempfile
import termios
import threading
from contextlib import ExitStack, contextmanager

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
from moshi_smoke import ROOT, eventually, lua, rpc

BIN = ROOT / "target/debug/neordr"
CASES = [
    ("checkout", "applies a coupon", "2 passed"),
    ("review", "Check whitespace", "regression check passed"),
    ("migrate", "before migration", "1 row preserved"),
]


@contextmanager
def child(command, env, **options):
    process = subprocess.Popen(command, env=env, **options)
    try:
        yield process
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


def record(case, attach, env, router, evaluate):
    name, start, end = case
    evaluate(f"vim.cmd('edit {name}.py'); vim.cmd('NeordrTerm python3 -u {name}.py')")
    pane = eventually(lambda: next(iter(rpc(router, "pane.list")["panes"]), None))["pane_id"]

    def capture(marker):
        def read():
            result = rpc(router, "pane.read", {"pane_id": pane, "source": "visible", "format": "text"})
            text = result["read"]["text"].strip()
            return text if marker in text else None
        return eventually(read)

    def connected(marker):
        with ExitStack() as stack:
            master, slave = pty.openpty()
            stack.callback(os.close, master)
            stack.callback(os.close, slave)
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
            client = stack.enter_context(child(attach, env, stdin=slave, stdout=slave, stderr=slave))
            output = bytearray()

            def drain():
                try:
                    while data := os.read(master, 65536):
                        output.extend(data)
                except OSError:
                    pass

            reader = threading.Thread(target=drain, daemon=True)
            reader.start()
            eventually(lambda: evaluate("return #vim.api.nvim_list_uis()") == "1" and name.encode() in output)
            text = capture(marker)
            code = json.loads(evaluate((ROOT / "examples/demo/capture.lua").read_text()))
            os.write(master, b"\x02q")
            if client.wait(timeout=10):
                raise RuntimeError("Detach failed")
            eventually(lambda: evaluate("return #vim.api.nvim_list_uis()") == "0")
            return text, code

    before, code = connected(start)
    # Release the fixture's checkpoint while no UI is attached.
    evaluate("vim.fn.chansend(vim.b.terminal_job_id, '\\n')")
    capture(end)
    after, restored = connected(end)
    if code != restored or not any(color for row in code for color, _ in row):
        raise RuntimeError("Editor changed during reconnect")
    return dict(name=name, code=code, before=before, after=after)


def run(case=None):
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="nd-") as tmp, ExitStack() as stack:
        root = Path(tmp).resolve()
        env = dict(PATH=os.environ["PATH"], HOME=str(root), SHELL="/bin/sh",
                   TERM="xterm-256color", LANG="en_US.UTF-8", PYTHONUTF8="1",
                   XDG_CONFIG_HOME=str(root / "config"), NVIM_LOG_FILE=str(root / "log"))
        router = root / "config/herdr/herdr.sock"
        address = root / "n.sock"
        for path in (ROOT / "examples/demo").glob("*.py"):
            (root / path.name).write_bytes(path.read_bytes())
        env["DEMO_ROOT"] = str(ROOT)
        init = ROOT / "examples/demo/init.lua"
        options = dict(cwd=root, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        stack.enter_context(child([BIN, "router"], env, **options))
        eventually(lambda: rpc(router, "ping"))
        editor = stack.enter_context(child(["nvim", "--headless", "-i", "NONE", "-u", init,
                                   "--listen", address], env, **options))
        def evaluate(code):
            return lua(env, address, code)

        def quit_editor():
            if editor.poll() is None and address.exists():
                # Only the temporary editor belongs to this demo.
                subprocess.run(["nvim", "--server", address, "--remote-send", "<C-\\><C-N>:qa!<CR>"],
                               env=env, capture_output=True, timeout=5)
                try:
                    editor.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    pass  # The child context handles unresponsive processes.

        stack.callback(quit_editor)
        eventually(lambda: rpc(router, "workspace.list")["workspaces"])
        attach = [BIN, "session", "attach", "default"]
        if case:
            return record(case, attach, env, router, evaluate)
        evaluate("vim.cmd('edit checkout.py'); vim.cmd('NeordrTerm')")
        while True:
            subprocess.run(attach, env=env, cwd=root, check=True)
            if not address.exists() or input("Enter to reconnect, q to discard this demo: ").lower() == "q":
                break


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", action="store_true", help="write the Pages demo data")
    args = parser.parse_args()
    subprocess.run(["cargo", "build", "--locked", "--bin", "neordr"], cwd=ROOT, check=True)
    if args.record:
        data = [run(case) for case in CASES]
        (ROOT / "site/demos.js").write_text("window.demos = " + json.dumps(data, indent=2) + ";\n")
    else:
        run()
