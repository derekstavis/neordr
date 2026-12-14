#!/usr/bin/env python3
"""Verify OSC replies take the RPC path through both Neordr attachments."""
import base64
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import socket
import struct
import subprocess
import tempfile
import termios
import threading
import time

from moshi_smoke import BIN, eventually, lua, rpc


@contextmanager
def refuse_new_connections(address):
    # The established remote UI stays connected. Only new opens of this Unix
    # socket path should get ECONNREFUSED until the original path is restored.
    saved = address.with_suffix('.saved')
    address.rename(saved)
    try:
        with socket.socket(socket.AF_UNIX) as refusing:
            refusing.bind(str(address))
            yield
    finally:
        address.unlink(missing_ok=True)
        saved.rename(address)


def main():
    with tempfile.TemporaryDirectory(prefix='nreply-', dir='/tmp') as directory:
        root = Path(directory).resolve()
        env = {k: v for k, v in os.environ.items()
               if k != 'NVIM' and not k.startswith(('HERDR_', 'NEORDR_'))}
        env.update(XDG_STATE_HOME=str(root / 'state'), XDG_CONFIG_HOME=str(root / 'config'),
                   NVIM_LOG_FILE=str(root / 'nvim.log'), TERM='xterm-256color')
        address = root / 'nvim.sock'
        endpoint = root / 'config/herdr/sessions/replies/herdr.sock'
        capture = root / 'input'
        fixture = root / 'capture.py'
        fixture.write_text("""import os, sys, tty
tty.setraw(0)
with open(sys.argv[1], 'ab', buffering=0) as capture:
    while data := os.read(0, 4096):
        capture.write(data)
""")
        processes = []
        with (root / 'log').open('wb') as log:
            def start(args, **kwargs):
                child = subprocess.Popen(args, env=env, stderr=log, **kwargs)
                processes.append(child)
                return child

            def editor(code):
                return lua(env, address, code)

            try:
                start(['nvim', '--headless', '-u', 'NONE', '-i', 'NONE', '--listen', str(address)], stdout=log)
                eventually(address.exists)
                start([str(BIN), '--session', 'replies', 'serve', '--nvim', str(address)], stdout=log)
                eventually(lambda: endpoint.exists() and rpc(endpoint, 'ping'))
                attachment_log = endpoint.parents[2] / 'attachment.log'
                attachment_log.touch(mode=0o600)
                pane = editor(
                    "local b=vim.api.nvim_get_current_buf(); local env=require('neordr.backend').prepare(b); "
                    f"vim.fn.jobstart({{'python3',{json.dumps(str(fixture))},{json.dumps(str(capture))}}},"
                    "{term=true,env=env}); "
                    "vim.o.ttimeout=true; vim.o.ttimeoutlen=50; "
                    "vim.api.nvim_create_autocmd('TermResponse',{callback=function(ev) "
                    "local s=ev.data.sequence; if s:sub(1,4)==string.char(27)..']4;' or "
                    "s:sub(1,5)==string.char(27)..']52;' then "
                    "vim.g.terminal_reply_hash=vim.fn.sha256(s); "
                    "vim.g.terminal_reply_count=(vim.g.terminal_reply_count or 0)+1 "
                    "end end}); return env.HERDR_PANE_ID"
                )
                eventually(capture.exists)
                for mode in ['pty', 'control']:
                    output = bytearray()
                    master = None
                    if mode == 'pty':
                        master, slave = pty.openpty()
                        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 24, 80, 0, 0))
                        try:
                            child = start([str(BIN), '--session', 'replies'], stdin=slave,
                                          stdout=slave, start_new_session=True)
                        finally:
                            os.close(slave)

                        def send(data):
                            while data:
                                data = data[os.write(master, data):]

                        def drain():
                            try:
                                while block := os.read(master, 8192):
                                    output.extend(block)
                            except OSError:
                                pass
                    else:
                        child = start([str(BIN), '--session', 'replies', 'terminal', 'session', 'control', pane],
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE)

                        def send(data):
                            child.stdin.write(json.dumps({'type': 'terminal.input', 'bytes':
                                                          base64.b64encode(data).decode()}).encode() + b'\n')
                            child.stdin.flush()

                        def drain():
                            for line in child.stdout:
                                record = json.loads(line)
                                if record['type'] == 'terminal.frame':
                                    output.extend(base64.b64decode(record['bytes']))

                    reader = threading.Thread(target=drain, daemon=True)
                    reader.start()
                    try:
                        eventually(lambda: editor('return #vim.api.nvim_list_uis()') == '1')
                        rpc(endpoint, 'pane.focus', {'pane_id': pane})
                        eventually(lambda: editor('return vim.api.nvim_get_mode().mode') == 't')
                        replies = [
                            (b'\x1b]4;36;rgb:0000/afaf/8787', b'\x1b\\'),
                            (b'\x1b]52;c;' + base64.b64encode(b'x' * 100_000), b'\x07'),
                        ]
                        palette, palette_end = replies[0]
                        if mode == 'pty':
                            before = capture.read_bytes()
                            count = int(editor('return vim.g.terminal_reply_count or 0'))
                            with refuse_new_connections(address):
                                send(palette + palette_end + b'AFTER-REFUSAL')
                                eventually(lambda: 'stage=terminal_response' in attachment_log.read_text())
                                eventually(lambda: b'AFTER-REFUSAL' in capture.read_bytes()[len(before):])
                                assert capture.read_bytes() == before + b'AFTER-REFUSAL'
                                assert child.poll() is None
                            assert int(editor('return vim.g.terminal_reply_count or 0')) == count
                        for body, terminator in replies:
                            before = capture.read_bytes()
                            count = int(editor('return vim.g.terminal_reply_count or 0'))
                            send(body[:2])
                            time.sleep(.25)
                            for start_at in range(2, len(body), 4096):
                                send(body[start_at:start_at + 4096])
                            time.sleep(.25)
                            for byte in terminator:
                                send(bytes([byte]))
                                time.sleep(.25)
                            send(b'NEXT-KEY')
                            eventually(lambda: b'NEXT-KEY' in capture.read_bytes()[len(before):])
                            eventually(lambda: int(editor('return vim.g.terminal_reply_count or 0')) == count + 1)
                            expected_hash = hashlib.sha256(body).hexdigest()
                            assert editor('return vim.g.terminal_reply_hash') == expected_hash
                            assert editor('return vim.fn.sha256(vim.v.termresponse)') == expected_hash
                            assert capture.read_bytes() == before + b'NEXT-KEY'
                        if mode == 'pty':
                            before = capture.read_bytes()
                            count = int(editor('return vim.g.terminal_reply_count or 0'))
                            with refuse_new_connections(address):
                                send(palette + palette_end + b'AFTER-REUSE')
                                eventually(lambda: b'AFTER-REUSE' in capture.read_bytes()[len(before):])
                            eventually(lambda: int(editor('return vim.g.terminal_reply_count or 0')) == count + 1)
                            assert capture.read_bytes() == before + b'AFTER-REUSE'
                            print('pty: refused response preserves attachment and established reply channel survives refusal',
                                  flush=True)
                        # A synthetic outbound clipboard write should still reach
                        # the outer terminal. The fixture never updates a clipboard.
                        editor("vim.api.nvim_ui_send(string.char(27)..']52;c;dGVzdA=='..string.char(7)); return true")
                        eventually(lambda: b'\x1b]52;c;dGVzdA==\x07' in output)
                    finally:
                        child.terminate()
                        child.wait(timeout=10)
                        if master is not None:
                            os.close(master)
                        reader.join(timeout=2)
                    eventually(lambda: editor('return #vim.api.nvim_list_uis()') == '0')
                    print(f'{mode}: fragmented palette and clipboard replies, following keys, and outbound copy passed', flush=True)
            finally:
                for child in reversed(processes):
                    if child.poll() is None:
                        child.terminate()
                        try:
                            child.wait(timeout=8)
                        except subprocess.TimeoutExpired:
                            child.kill()
                            child.wait()


if __name__ == '__main__':
    main()
