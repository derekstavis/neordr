#!/usr/bin/env python3
"""Map Neovim tabpages to Herdr tabs and running terminal buffers to panes."""
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile

from moshi_smoke import BIN, ROOT, eventually, lua, rpc


def main():
    with tempfile.TemporaryDirectory(prefix='nt-', dir='/tmp') as directory:
        root = Path(directory).resolve()
        config = root / 'config'
        config.mkdir()
        first_cwd, second_cwd = root / 'first project', root / 'second project'
        first_cwd.mkdir(); second_cwd.mkdir()
        env = {**os.environ, 'XDG_CONFIG_HOME': str(config), 'XDG_STATE_HOME': str(root / 'state'),
               'NVIM_LOG_FILE': str(root / 'nvim.log')}
        for key in ('NVIM', 'HERDR_SESSION', 'HERDR_ENV', 'HERDR_PANE_ID', 'NEORDR_SERVICE_LABEL'):
            env.pop(key, None)
        router = config / 'herdr' / 'herdr.sock'
        address = root / 'nvim.sock'
        log = open(root / 'log', 'w')
        children = []

        def start(args):
            child = subprocess.Popen(args, cwd=root, env=env, stdin=subprocess.DEVNULL,
                                     stdout=log, stderr=log)
            children.append(child)
            return child

        def evaluate(code):
            return lua(env, address, code)

        try:
            start([str(BIN), 'router'])
            eventually(lambda: rpc(router, 'ping'))
            start(['nvim', '--headless', '-u', 'NONE', '-i', 'NONE', '-n', '--listen', str(address)])
            eventually(address.exists)
            evaluate(f"vim.opt.runtimepath:prepend({json.dumps(str(ROOT))}); assert(require('neordr').setup({{bin={json.dumps(str(BIN))}}})); return true")
            session = evaluate("return require('neordr').session")
            endpoint = config / 'herdr' / 'sessions' / session / 'herdr.sock'
            eventually(lambda: rpc(endpoint, 'ping'))
            workspace = rpc(endpoint, 'workspace.list')['workspaces'][0]['workspace_id']

            first = rpc(endpoint, 'tab.create', {'workspace_id': workspace, 'cwd': str(first_cwd),
                         'label': 'First project', 'focus': True})
            first_pane = first['root_pane']
            split = rpc(endpoint, 'pane.split', {'target_pane_id': first_pane['pane_id'],
                         'direction': 'right', 'cwd': str(second_cwd), 'focus': False, 'label': 'Other cwd'})['pane']
            second = rpc(endpoint, 'tab.create', {'workspace_id': workspace, 'cwd': str(second_cwd),
                          'focus': True})
            second_pane = second['root_pane']
            native_title = evaluate(
                f"local id={json.dumps(second['tab']['tab_id'])}; "
                "for _,t in ipairs(vim.api.nvim_list_tabpages()) do "
                "if vim.api.nvim_tabpage_get_var(t,'neordr_tab_id')==id then "
                "local b=vim.api.nvim_win_get_buf(vim.api.nvim_tabpage_get_win(t)); "
                "vim.b[b].term_title='Agent session title'; "
                "return vim.api.nvim_buf_get_name(b) end end")

            snapshot = json.loads(evaluate("return vim.json.encode(require('neordr.backend').snapshot())"))
            tabs = snapshot['tabs']
            assert len(tabs) == 3, tabs
            assert tabs[0]['pane_count'] == 0, tabs
            first_tab = next(tab for tab in tabs if tab['tab_id'] == first['tab']['tab_id'])
            second_tab = next(tab for tab in tabs if tab['tab_id'] == second['tab']['tab_id'])
            assert first_tab['label'] == str(first_cwd), first_tab
            assert second_tab['label'] == str(second_cwd), second_tab
            assert evaluate(
                f"assert(require('neordr').setup({{bin={json.dumps(str(BIN))}, "
                "tab_label_mode='title'})); return true") == 'true'
            title_snapshot = json.loads(evaluate("return vim.json.encode(require('neordr.backend').snapshot())"))
            title_tab = next(tab for tab in title_snapshot['tabs'] if tab['tab_id'] == second['tab']['tab_id'])
            assert title_tab['label'] == native_title != 'Agent session title', title_tab
            assert evaluate(
                f"assert(require('neordr').setup({{bin={json.dumps(str(BIN))}, "
                "tab_label=function(_, number) return 'Custom tab ' .. number end})); return true") == 'true'
            custom_snapshot = json.loads(evaluate("return vim.json.encode(require('neordr.backend').snapshot())"))
            custom_tab = next(tab for tab in custom_snapshot['tabs'] if tab['tab_id'] == second['tab']['tab_id'])
            assert custom_tab['label'] == 'Custom tab 3', custom_tab
            assert evaluate(
                f"assert(require('neordr').setup({{bin={json.dumps(str(BIN))}}})); return true") == 'true'
            assert first_tab['pane_count'] == 2 and second_tab['pane_count'] == 1, tabs
            assert split['tab_id'] == first_pane['tab_id'] == first['tab']['tab_id']
            assert second_pane['tab_id'] == second['tab']['tab_id']
            layout = next((row for row in snapshot['layouts'] if row['tab_id'] == first_tab['tab_id']), None)
            assert layout is not None, snapshot
            assert {pane['pane_id'] for pane in layout['panes']} == {first_pane['pane_id'], split['pane_id']}, layout

            assert evaluate(f"local p={json.dumps(first_tab['tab_id'])}; for _,t in ipairs(vim.api.nvim_list_tabpages()) do if vim.api.nvim_tabpage_get_var(t,'neordr_tab_id')==p then return vim.fn.getcwd(-1,vim.api.nvim_tabpage_get_number(t)) end end") == str(first_cwd)
            assert evaluate(f"local p={json.dumps(second_tab['tab_id'])}; for _,t in ipairs(vim.api.nvim_list_tabpages()) do if vim.api.nvim_tabpage_get_var(t,'neordr_tab_id')==p then return vim.fn.getcwd(-1,vim.api.nvim_tabpage_get_number(t)) end end") == str(second_cwd)
            pane_rows = {pane['pane_id']: pane for pane in snapshot['panes']}
            assert pane_rows[first_pane['pane_id']]['cwd'] == str(first_cwd)
            assert pane_rows[split['pane_id']]['cwd'] == str(second_cwd)

            rpc(endpoint, 'pane.focus', {'pane_id': first_pane['pane_id']})
            assert evaluate('return vim.api.nvim_tabpage_get_number(0)') == '2'
            assert evaluate('return vim.api.nvim_get_current_buf()') == str(pane_rows[first_pane['pane_id']]['neordr']['buf'])
            rpc(endpoint, 'tab.focus', {'tab_id': second_tab['tab_id']})
            assert evaluate('return vim.api.nvim_tabpage_get_number(0)') == '3'
            assert evaluate('return vim.api.nvim_get_current_buf()') == str(pane_rows[second_pane['pane_id']]['neordr']['buf'])
            rpc(endpoint, 'tab.focus', {'pane_id': split['pane_id']})
            assert evaluate('return vim.api.nvim_get_current_buf()') == str(pane_rows[split['pane_id']]['neordr']['buf']), (split, pane_rows[split['pane_id']], evaluate("return vim.json.encode(require('neordr.backend').snapshot())"))

            left, right = first_pane['pane_id'], split['pane_id']
            neighbor = rpc(router, 'pane.neighbor', {'pane_id': left, 'direction': 'right'})['neighbor']
            assert neighbor['neighbor_pane_id'] == right, neighbor
            assert {p['pane_id'] for p in neighbor['layout']['panes']} == {left, right}, neighbor
            focused = rpc(router, 'pane.focus_direction', {'pane_id': right, 'direction': 'left'})['focus']
            assert focused['changed'] and focused['focused_pane_id'] == left, focused
            assert not rpc(router, 'pane.focus_direction', {'pane_id': left, 'direction': 'left'})['focus']['changed']
            moved = rpc(router, 'pane.move', {'pane_id': right, 'destination': {
                'type': 'tab', 'tab_id': second_tab['tab_id'], 'split': 'right'}})['move_result']
            assert moved['changed'] and moved['pane']['pane_id'] == right, moved
            assert moved['pane']['tab_id'] == second_tab['tab_id'], moved
            new_tab = rpc(router, 'pane.move', {'pane_id': right, 'destination': {
                'type': 'new_tab', 'workspace_id': workspace, 'label': 'Moved terminal'}})['move_result']
            assert new_tab['created_tab']['label'] == 'Moved terminal', new_tab
            returned = rpc(router, 'pane.move', {'pane_id': right, 'destination': {
                'type': 'tab', 'tab_id': first_tab['tab_id'], 'split': 'right'}, 'focus': True})['move_result']
            assert returned['pane']['tab_id'] == first_tab['tab_id'], returned
            assert returned['closed_tab_id'] == new_tab['pane']['tab_id'], returned
            current = json.loads(evaluate("return vim.json.encode(require('neordr.backend').snapshot())"))
            survivor = next(p for p in current['panes'] if p['pane_id'] == right)
            assert survivor['neordr']['shell_pid'] == pane_rows[right]['neordr']['shell_pid'], survivor

            rpc(endpoint, 'tab.rename', {'tab_id': first_tab['tab_id'], 'label': 'Renamed tab'})
            assert next(tab for tab in rpc(endpoint, 'tab.list')['tabs']
                        if tab['tab_id'] == first_tab['tab_id'])['label'] == 'Renamed tab'
            rpc(endpoint, 'tab.move', {'tab_id': second_tab['tab_id'], 'insert_index': 0})
            assert rpc(endpoint, 'tab.list')['tabs'][0]['tab_id'] == second_tab['tab_id']
            rpc(endpoint, 'tab.move', {'tab_id': second_tab['tab_id'], 'insert_index': len(tabs)})
            assert rpc(endpoint, 'tab.list')['tabs'][-1]['tab_id'] == second_tab['tab_id']

            old_router = rpc(router, 'ping')['pid']
            old_bridge = rpc(endpoint, 'ping')['pid']
            editor_pid = rpc(endpoint, 'ping')['neordr']['pid']
            job_pids = [pane['neordr']['shell_pid'] for pane in snapshot['panes'] if pane['neordr'].get('shell_pid')]
            evaluate("require('neordr.backend').activity_version=1; return true")
            restarted = subprocess.run([str(BIN), 'restart'], env=env, capture_output=True,
                                       text=True, timeout=60)
            assert restarted.returncode == 0, (restarted.stdout, restarted.stderr)
            eventually(lambda: rpc(router, 'ping')['pid'] != old_router)
            eventually(lambda: rpc(endpoint, 'ping')['pid'] != old_bridge)
            assert rpc(endpoint, 'ping')['neordr']['pid'] == editor_pid
            assert evaluate("return require('neordr.backend').activity_version") == '6'
            after = json.loads(evaluate("return vim.json.encode(require('neordr.backend').snapshot())"))
            assert {tab['tab_id'] for tab in after['tabs']} == {tab['tab_id'] for tab in tabs}
            assert {pane['pane_id'] for pane in after['panes']} == {pane['pane_id'] for pane in snapshot['panes']}
            for pid in job_pids:
                os.kill(pid, 0)

            rpc(endpoint, 'tab.close', {'tab_id': first_tab['tab_id']})
            remaining = rpc(endpoint, 'tab.list')['tabs']
            assert all(tab['tab_id'] != first_tab['tab_id'] for tab in remaining)
            assert len(remaining) == 2
            print('Native tabs: tabpages, grouped terminal panes, per-tab cwd, focus, rename, move and close: PASS')
        except Exception:
            log.flush(); print((root / 'log').read_text()[-5000:]); raise
        finally:
            for child in reversed(children):
                if child.poll() is None:
                    child.terminate()
                    try: child.wait(timeout=5)
                    except subprocess.TimeoutExpired: child.kill(); child.wait()
            log.close()


if __name__ == '__main__':
    main()
