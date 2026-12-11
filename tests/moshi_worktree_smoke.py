#!/usr/bin/env python3
"""Real Moshi worktree actions over disposable Git repos and Neovim editors."""
from pathlib import Path
import subprocess
import tempfile

from approval_smoke import Rig
from moshi_smoke import http, rpc


def main():
    with tempfile.TemporaryDirectory(prefix='nworktree-', dir='/tmp') as directory:
        root = Path(directory).resolve()
        rig = Rig(root)
        rig.env['SHELL'] = '/bin/sh'
        router = root / 'config/herdr/herdr.sock'

        def git(*args, cwd):
            return subprocess.check_output(['git', *args], cwd=cwd, env=rig.env, text=True).strip()

        def action(verb, **body):
            status, result = http(rig.port, f'/v1/workspaces/worktree/{verb}?mux=herdr:default', body)
            assert status == 200, (verb, status, result)
            return result

        try:
            repo, foreign = root / 'source repo', root / 'foreign repo'
            for checkout in [repo, foreign]:
                checkout.mkdir()
                git('init', '-q', '-b', 'main', cwd=checkout)
                git('-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.test',
                    'commit', '-qm', 'Initial', '--allow-empty', cwd=checkout)
            existing = root / 'existing checkout'
            git('worktree', 'add', '-qb', 'existing', str(existing), cwd=repo)
            git('branch', 'local-branch', cwd=repo)

            rig.setup()
            source = rpc(router, 'workspace.create', {'cwd': str(repo), 'focus': True})['workspace']['workspace_id']
            listing = action('list', workspaceId=source)
            assert any(w.get('path') == str(existing) for w in listing['worktrees']), listing
            assert action('prepare', workspaceId=source), 'prepare returned nothing'

            status, result = http(rig.port, '/v1/workspaces/worktree/open?mux=herdr:default',
                                  {'workspaceId': source, 'path': str(foreign)})
            assert status >= 400 and 'worktree' in result['error'], result
            action('open', workspaceId=source, path=str(existing))
            snapshot = rpc(router, 'session.snapshot')['snapshot']
            opened = next(w for w in snapshot['workspaces']
                          if w.get('worktree', {}).get('checkout_path') == str(existing))
            reused = rpc(router, 'worktree.open', {'workspace_id': source, 'branch': 'existing'})
            assert reused['already_open'] and reused['workspace']['workspace_id'] == opened['workspace_id'], reused
            entries = rpc(router, 'worktree.list', {'workspace_id': source})['worktrees']
            assert next(w for w in entries if w['path'] == str(existing))['open_workspace_id'] == opened['workspace_id']

            path = root / 'new checkout'
            action('create', workspaceId=source, branch='feature/new', path=str(path))
            assert git('branch', '--show-current', cwd=path) == 'feature/new'
            created = rpc(router, 'worktree.create', {
                'workspace_id': source, 'branch': 'local-branch', 'path': str(root / 'local checkout'),
                'focus': False,
            })
            assert created['worktree']['branch'] == 'local-branch', created
            assert created['worktree']['is_linked_worktree']
            assert rpc(router, 'session.snapshot')['snapshot']['focused_workspace_id'] != created['workspace']['workspace_id']
            stale = source.replace(':g', ':gstale-', 1)
            status, reply = http(rig.port, '/v1/workspaces/worktree/list?mux=herdr:default',
                                 {'workspaceId': stale})
            assert status >= 400 and 'stale source workspace' in reply['error'], reply
            print('Moshi worktree list, prepare, open, reuse, and create: PASS', flush=True)
        finally:
            if router.exists():
                for workspace in rpc(router, 'workspace.list')['workspaces']:
                    if not workspace['workspace_id'].startswith('approval:'):
                        rpc(router, 'workspace.close', {'workspace_id': workspace['workspace_id']})
            rig.close()


if __name__ == '__main__':
    main()
