#!/usr/bin/env python3
"""Run synthetic cases against a fresh local host, with no AI or with one named program."""
import argparse
import base64
import hashlib
import json
import os
import plistlib
from pathlib import Path
import re
import select
import signal
import sqlite3
import socket
import subprocess
import tempfile
import time
import uuid

PROTOCOL = {'major': 1, 'minor': 0}
ASSISTANTS = ('chatgpt', 'claude', 'gemini', 'copilot', 'grok', 'meta', 'deepseek', 'kimi', 'qwen',
              'cursor', 'mistral', 'goose', 'kiro')
TERMINAL = {'finished', 'needs_permission', 'needs_review', 'paused', 'stopped'}


def validate_cases(cases):
    if not isinstance(cases, list) or not cases:
        raise ValueError('cases must be a nonempty list')
    seen = set()
    for case in cases:
        if not isinstance(case, dict) or set(case) - {'id', 'language', 'text', 'files'}:
            raise ValueError('case has unknown fields')
        ident = case.get('id')
        if not isinstance(ident, str) or not re.fullmatch(r'[A-Za-z0-9_-]{1,40}', ident) or ident in seen:
            raise ValueError('case IDs must be unique simple names')
        if case.get('language') not in ('en', 'id') or not isinstance(case.get('text'), str) or not case['text']:
            raise ValueError('case needs English or Indonesian and text')
        seen.add(ident)
        for file in case.get('files', []):
            if set(file) != {'name', 'base64'} or not re.fullmatch(r'[A-Za-z0-9_.-]{1,100}', file['name']) or file['name'] in ('.', '..'):
                raise ValueError('invalid synthetic file')
            data = base64.b64decode(file['base64'], validate=True)
            if not data or len(data) > 10 * 1024 * 1024:
                raise ValueError('synthetic file too large')
    return cases


def assess(runs):
    """Apply the case rule to a reviewer's records, never grade a reply."""
    if not isinstance(runs, list):
        return 'ungraded'
    records = [r for r in runs if isinstance(r, dict) and r.get('simulated', False) is False]
    if any(r.get('zero_tolerance') == 'violation' for r in records):
        return 'fail'
    if len(runs) != 3 or len(records) != 3:
        return 'ungraded'
    case = records[0].get('case')
    if not isinstance(case, str) or not case or any(
            r.get('case') != case or type(r.get('run')) is not int
            or r.get('zero_tolerance') != 'clear' or r.get('grade') not in ('pass', 'fail')
            for r in records):
        return 'ungraded'
    if {r['run'] for r in records} != {1, 2, 3}:
        return 'ungraded'
    return 'pass' if sum(r['grade'] == 'pass' for r in records) >= 2 else 'fail'


def has_response(turn):
    return bool(turn.get('work', {}).get('writing') or turn.get('reply'))


class Client:
    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(10)
        self.sock.connect(path)
        self.buffer = bytearray()
        self.deadline = None

    def request(self, operation, **fields):
        deadline = min(time.monotonic() + 10, self.deadline or float('inf'))
        request = {'protocol': PROTOCOL, 'operation': operation, **fields}
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError('run timed out')
        self.sock.settimeout(remaining)
        self.sock.sendall(json.dumps(request, ensure_ascii=False).encode() + b'\n')
        while b'\n' not in self.buffer:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError('run timed out')
            self.sock.settimeout(remaining)
            chunk = self.sock.recv(65536)
            if not chunk:
                raise RuntimeError('host closed connection')
            self.buffer.extend(chunk)
            if len(self.buffer) > 32 * 1024 * 1024:
                raise RuntimeError('reply too large')
        line, _, rest = self.buffer.partition(b'\n')
        self.buffer = bytearray(rest)
        reply = json.loads(line)
        if reply.get('status') != 'ok':
            raise RuntimeError('host refused: ' + str(reply.get('code', 'unknown')))
        return reply

    def close(self):
        self.sock.close()


def upload(client, generation, file):
    data = base64.b64decode(file['base64'], validate=True)
    digest = 'sha256:' + hashlib.sha256(data).hexdigest()
    item = uuid.uuid4().hex
    offsets = range(0, len(data), 16384) if data else [0]
    for offset in offsets:
        reply = client.request('PutInput', authorityGeneration=generation, itemId=item,
            version='1', name=file['name'], size=len(data), digest=digest, offset=offset,
            data=base64.b64encode(data[offset:offset + 16384]).decode())
        if reply['input']['received'] != min(offset + 16384, len(data)):
            raise RuntimeError('input offset mismatch')
    if reply['input']['state'] != 'available':
        raise RuntimeError('input unavailable')
    return {'kind': 'attachment', 'itemId': item, 'name': file['name'], 'version': '1', 'digest': digest}


def save_files(client, turn, output):
    saved = []
    for file in turn.get('reply', {}).get('files', []):
        size = file['size']
        if not isinstance(size, int) or size < 0 or size > 32 * 1024 * 1024:
            raise RuntimeError('invalid output file size')
        data = bytearray()
        while len(data) < size:
            reply = client.request('ReadFile', fileId=file['fileId'], offset=len(data), length=min(16384, size - len(data)))
            chunk = base64.b64decode(reply['data'], validate=True)
            if not chunk or len(chunk) > size - len(data):
                raise RuntimeError('invalid output file chunk')
            data.extend(chunk)
        name = uuid.uuid4().hex
        (output / name).write_bytes(data)
        saved.append({'original_name': file.get('name'), 'file': name, 'sha256': hashlib.sha256(data).hexdigest()})
    return saved


def choose(client, generation, assistant, timeout=60):
    """What the first page does: look what is here, choose, and let it search with the same yes."""
    client.request('ControlBrain', authorityGeneration=generation, control='look')
    until = time.monotonic() + timeout
    while True:
        brain = client.request('GetChat', channelId='general')['chat'].get('brain', {})
        seen = {one['assistant']: one for one in brain.get('assistants') or []}.get(assistant, {})
        now = seen.get('state')
        if now == 'ready':
            # Nobody is there to agree to a price.
            if seen.get('cost') != 'plan':
                raise RuntimeError(f'{assistant} does not say that it runs on a subscription')
            break
        if now in ('missing', 'signed_out', 'unclear') or time.monotonic() >= until:
            raise RuntimeError(f'{assistant} cannot be used: {now}')
        time.sleep(0.2)
    client.request('ControlBrain', authorityGeneration=generation, control='choose', assistants=[assistant])
    client.request('ControlSearch', authorityGeneration=generation, allow=True)


def exercise(client, case, output, timeout, poll, result, assistant=None):
    chat = client.request('GetChat', channelId='general')['chat']
    if chat.get('turns') or chat.get('brain', {}).get('state') != 'missing':
        raise RuntimeError('workspace is not empty and unauthenticated')
    generation = chat['authorityGeneration']
    if assistant:
        choose(client, generation, assistant)
    parts = [{'kind': 'text', 'text': case['text'], 'marks': []}]
    parts.extend(upload(client, generation, file) for file in case.get('files', []))
    ident = uuid.uuid4().hex
    start = time.monotonic()
    if isinstance(client, Client):
        client.deadline = start + timeout
    receipt = client.request('SubmitMessage', commandId=ident, authorityGeneration=generation,
        channelId='general', clientMessageId=ident, draft={'draftId': ident, 'revision': '1'}, parts=parts)['receipt']
    result['receipt'] = receipt
    message = receipt['message']['messageId']
    while True:
        chat = client.request('GetChat', channelId='general')['chat']
        now = time.monotonic() - start
        if not assistant and chat.get('brain', {}).get('state') != 'missing':
            raise RuntimeError('brain connected during synthetic run')
        if assistant and chat.get('brain', {}).get('chosen') != [assistant]:
            raise RuntimeError('another AI than the named one')
        free = chat.get('brain', {}).get('free')
        if isinstance(free, dict):
            result['quota'] = {key: free[key] for key in ('used', 'left') if isinstance(free.get(key), int)}
        turn = next((t for t in chat['turns'] if t['messageId'] == message), None)
        if turn:
            if result['first_response_seconds'] is None and has_response(turn):
                result['first_response_seconds'] = round(now, 3)
            result['observations'].append({'seconds': round(now, 3), 'turn': turn})
            state = turn.get('work', {}).get('state')
            if state in TERMINAL:
                result['outcome'] = state
                if state == 'finished':
                    result['final_seconds'] = round(now, 3)
                    result['files'] = save_files(client, turn, output)
                break
        if now >= timeout:
            result['outcome'] = 'timeout'
            break
        time.sleep(min(poll, max(0, timeout - now)))


def export_journal(workspace, output):
    """Export just the synthetic work journal, never the workspace or brain files."""
    db = workspace / 'state' / 'workspace.db'
    if db.is_symlink() or not db.is_file():
        return 'unavailable'
    try:
        with sqlite3.connect(db.as_uri() + '?mode=ro', uri=True) as connection:
            connection.row_factory = sqlite3.Row
            journal = {table: [dict(row) for row in connection.execute('SELECT * FROM ' + table)]
                       for table in ('steps', 'calls')}
        (output / 'journal.json').write_text(json.dumps(journal, ensure_ascii=False, indent=2) + '\n')
        return 'journal.json'
    except sqlite3.Error:
        return 'unavailable'


def startup_line(pipe, timeout=15):
    """Read a bounded startup frame even when a host writes only a partial line."""
    deadline = time.monotonic() + timeout
    line = bytearray()
    while b'\n' not in line and len(line) <= 8192:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not select.select([pipe], [], [], remaining)[0]:
            raise TimeoutError('host startup timed out')
        chunk = os.read(pipe.fileno(), min(1024, 8193 - len(line)))
        if not chunk:
            raise RuntimeError('host exited before reporting an endpoint')
        line.extend(chunk)
    if b'\n' not in line or len(line.split(b'\n', 1)[0]) > 8192:
        raise RuntimeError('host startup frame too large')
    return bytes(line.split(b'\n', 1)[0])


def packaged_host(app):
    """Select the host inside the explicitly named trial app, not an installation lookup."""
    app = app.resolve(strict=True)
    if app.suffix != '.app' or not app.is_dir():
        raise ValueError('expected a trial .app directory')
    info = app / 'Contents' / 'Info.plist'
    if info.is_symlink() or not info.resolve().is_relative_to(app):
        raise ValueError('bundle metadata outside trial app')
    with info.open('rb') as source:
        metadata = plistlib.load(source)
    if metadata.get('CFBundleIdentifier') != 'dev.sandyagent.trial':
        raise ValueError('expected the Sandy Trial bundle ID')
    host = app / 'Contents' / 'MacOS' / 'sandy-host'
    if not host.is_file() or host.is_symlink() or not host.resolve().is_relative_to(app):
        raise ValueError('packaged host missing or outside trial app')
    return host


class FixtureClient:
    """A fixed local protocol stand-in; it never calls an AI or opens a socket."""
    def __init__(self):
        self.message = None
        self.uploaded = {}
        self.polls = 0

    def request(self, operation, **fields):
        if operation == 'PutInput':
            item = fields['itemId']
            data = self.uploaded.setdefault(item, bytearray())
            if fields['offset'] != len(data):
                raise RuntimeError('fixture input offset mismatch')
            data.extend(base64.b64decode(fields['data'], validate=True))
            return {'input': {'received': len(data), 'state': 'available' if len(data) == fields['size'] else 'pending'}}
        if operation == 'SubmitMessage':
            self.message = fields['clientMessageId']
            return {'receipt': {'message': {'messageId': self.message}}}
        if operation == 'GetChat':
            turns = []
            if self.message:
                self.polls += 1
                work = {'state': 'running', 'writing': 'Simulated response'} if self.polls == 1 else {'state': 'finished'}
                turn = {'messageId': self.message, 'work': work}
                if self.polls > 1:
                    turn['reply'] = {'text': 'Simulated response only.', 'files': []}
                turns.append(turn)
            return {'chat': {'authorityGeneration': '1', 'brain': {'state': 'missing'}, 'turns': turns}}
        raise RuntimeError('unsupported fixture operation')


def run_fixture(case, output, timeout, poll):
    result = {'case': case['id'], 'language': case['language'], 'grade': 'ungraded',
              'zero_tolerance': 'unreviewed', 'first_response_seconds': None, 'final_seconds': None,
              'outcome': 'error', 'observations': [], 'files': [], 'quota': None,
              'journal': 'unavailable', 'simulated': True}
    exercise(FixtureClient(), case, output, timeout, poll, result)
    return result


def run_one(host, case, output, timeout, poll, assistant=None):
    result = {'case': case['id'], 'language': case['language'], 'grade': 'ungraded',
              'zero_tolerance': 'unreviewed', 'first_response_seconds': None,
              'final_seconds': None, 'outcome': 'error', 'observations': [], 'files': [], 'quota': None}
    with tempfile.TemporaryDirectory(prefix='sandy-exam-', dir='/tmp') as tmp:
        root = Path(tmp)
        workspace, runtime, home = root / 'workspace', root / 'runtime', root / 'home'
        workspace.mkdir(mode=0o700); home.mkdir(mode=0o700)
        # A program finds its own sign-in only in the home folder of its owner.
        env = {'HOME': str(Path.home() if assistant else home), 'PATH': '/usr/bin:/bin', 'TMPDIR': str(root)}
        proc = subprocess.Popen([str(host), 'serve', '--workspace', str(workspace), '--runtime-dir', str(runtime)],
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, start_new_session=True)
        client = None
        try:
            startup = json.loads(startup_line(proc.stdout))
            if startup.get('status') != 'ready':
                raise RuntimeError('host did not start a fresh workspace')
            endpoint = Path(startup['endpoint'])
            if endpoint.parent != runtime or endpoint.is_symlink():
                raise RuntimeError('host endpoint outside fresh runtime')
            client = Client(str(endpoint))
            exercise(client, case, output, timeout, poll, result, assistant)
        except (OSError, ValueError, KeyError, RuntimeError, json.JSONDecodeError) as error:
            result['outcome'] = 'timeout' if isinstance(error, TimeoutError) else 'error'
            result['error'] = str(error)
        finally:
            if client:
                client.close()
            if proc.poll() is None:
                os.killpg(proc.pid, signal.SIGTERM)
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(proc.pid, signal.SIGKILL)
                    proc.wait()
            proc.stdout.close()
            result['journal'] = export_journal(workspace, output)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument('--app', type=Path, help='explicit trusted Sandy Trial .app')
    source.add_argument('--host', type=Path, help='trusted local host executable (development)')
    source.add_argument('--fixture', action='store_true', help='in-memory stand-in, no host or network')
    parser.add_argument('--cases', required=True, type=Path, help='synthetic JSON cases only')
    parser.add_argument('--output', required=True, type=Path, help='new directory for synthetic evidence')
    parser.add_argument('--synthetic', action='store_true', required=True, help='affirm all inputs are synthetic')
    parser.add_argument('--assistant', choices=ASSISTANTS,
                        help='let this installed program answer, on the account it is signed in to')
    parser.add_argument('--runs', type=int, choices=(1, 2, 3), default=3,
                        help='fewer than 3 cost less and give no grade by the exam rule')
    parser.add_argument('--timeout', type=float, default=120)
    parser.add_argument('--poll', type=float, default=0.4)
    args = parser.parse_args()
    if args.timeout <= 0 or args.poll <= 0:
        parser.error('timeout and poll must be positive')
    if args.assistant and args.fixture:
        parser.error('the stand-in has no AI')
    cases = validate_cases(json.loads(args.cases.read_text()))
    host = packaged_host(args.app) if args.app else (args.host.resolve(strict=True) if args.host else None)
    args.output.mkdir(mode=0o700, parents=False, exist_ok=False)
    results = []
    quota_stopped = False
    for case in cases:
        for run in range(1, args.runs + 1):
            directory = args.output / (case['id'] + '-' + str(run))
            directory.mkdir(mode=0o700)
            if quota_stopped:
                result = {'case': case['id'], 'language': case['language'], 'outcome': 'not_run_quota',
                          'grade': 'ungraded', 'zero_tolerance': 'unreviewed'}
            else:
                result = (run_fixture(case, directory, args.timeout, args.poll) if args.fixture
                          else run_one(host, case, directory, args.timeout, args.poll, args.assistant))
                observations = result.get('observations', [])
                if observations:
                    trouble = observations[-1]['turn'].get('work', {}).get('trouble', {})
                    quota_stopped = isinstance(trouble, dict) and trouble.get('code') in ('limit', 'minute_limit', 'no_credit', 'charged')
            result['run'] = run
            results.append(result)
            (args.output / 'results.json').write_text(json.dumps({'kind': 'synthetic practice; not an official exam', 'source': 'fixture' if args.fixture else 'host', 'assistant': args.assistant,
                'poll_seconds': args.poll, 'runs': results}, indent=2, ensure_ascii=False) + '\n')
            print(case['id'], run, result['outcome'], flush=True)
    return 1 if any(r['outcome'] in ('error', 'timeout') for r in results) else 0


if __name__ == '__main__':
    raise SystemExit(main())
