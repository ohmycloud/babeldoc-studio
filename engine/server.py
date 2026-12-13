"""Single-user translation gateway for NSH mobile and browser clients."""
import argparse
import hmac
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit, quote

LIMIT = 100 * 1024 * 1024
ENGINE = Path(__file__).parent
SCRIPT = '\n'.join((ENGINE / name).read_text() for name in ('providers.py', 'documents.py', 'bridge.py'))


class Gateway:
    def __init__(self, root, token, origins=()):
        self.root = Path(root).resolve()
        self.root.mkdir(parents=True, exist_ok=True)
        self.token, self.origins = token, set(origins)
        self.uploads, self.jobs, self.tickets = {}, {}, {}
        self.lock = threading.RLock()
        self.slot = threading.Semaphore(1)

    def start(self, upload, settings, api_key='', term_api_key=''):
        with self.lock:
            if upload not in self.uploads:
                raise ValueError('找不到上传文档')
            if not self.slot.acquire(blocking=False):
                raise ValueError('服务正在翻译另一份文档，请稍后重试')
            job_id = secrets.token_hex(16)
            output = self.root / job_id
            job = {'id': job_id, 'status': 'running', 'stage': '正在准备', 'progress': 0, 'files': []}
            self.jobs[job_id] = job
            request = {'action': 'translate', 'input': str(self.uploads[upload]), 'job_output': str(output),
                       'settings': settings, 'api_key': api_key, 'term_api_key': term_api_key}
            threading.Thread(target=self.run, args=(job, request), daemon=True).start()
            return job.copy()

    def run(self, job, request):
        try:
            with subprocess.Popen([sys.executable, '-u', '-c', SCRIPT], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True) as process:
                with self.lock:
                    if job['status'] == 'cancelled':
                        process.terminate()
                        return
                    job['_process'] = process
                process.stdin.write(json.dumps(request) + '\n')
                process.stdin.flush()
                for line in process.stdout:
                    event = json.loads(line)
                    with self.lock:
                        if job['status'] == 'cancelled':
                            continue
                        if event['type'] == 'progress':
                            job.update({k: event[k] for k in ('stage', 'progress', 'current', 'total') if k in event})
                        elif event['type'] == 'result':
                            job.update(status='succeeded', progress=100, files=event['files'], stage='翻译完成')
                        elif event['type'] == 'error':
                            job.update(status='failed', stage=event.get('message', '翻译失败'))
                process.wait()
                with self.lock:
                    if job['status'] == 'running':
                        job.update(status='failed', stage='翻译引擎意外结束')
        except Exception:
            with self.lock:
                job.update(status='failed', stage='无法运行翻译引擎')
        finally:
            with self.lock:
                job.pop('_process', None)
            self.slot.release()

    def snapshot(self, job_id):
        with self.lock:
            job = self.jobs[job_id]
            return {k: ([Path(f).name for f in v] if k == 'files' else v)
                    for k, v in job.items() if not k.startswith('_')}


def handler(gateway):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass  # Paths may contain single-use download tickets.

        def reply(self, status, payload):
            body = json.dumps(payload, ensure_ascii=False).encode()
            self.send_response(status)
            self.cors()
            self.send_header('Content-Type', 'application/json; charset=utf-8')
            self.send_header('Cache-Control', 'no-store')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def cors(self):
            origin = self.headers.get('Origin')
            if origin in gateway.origins:
                self.send_header('Access-Control-Allow-Origin', origin)
                self.send_header('Vary', 'Origin')
            self.send_header('Access-Control-Allow-Headers', 'Authorization, Content-Type')
            self.send_header('Access-Control-Allow-Methods', 'GET, POST, OPTIONS')

        def allowed(self):
            origin = self.headers.get('Origin')
            return (not origin or origin in gateway.origins) and hmac.compare_digest(
                self.headers.get('Authorization', ''), 'Bearer ' + gateway.token)

        def do_OPTIONS(self):
            self.reply(204, {})

        def do_GET(self):
            parsed = urlsplit(self.path)
            if parsed.path == '/download':
                ticket = parse_qs(parsed.query).get('ticket', [''])[0]
                with gateway.lock:
                    entry = gateway.tickets.pop(ticket, None)
                if not entry or entry[1] < time.monotonic():
                    return self.reply(403, {'error': '下载链接已失效'})
                path = entry[0]
                self.send_response(200)
                self.send_header('Content-Type', 'application/octet-stream')
                self.send_header('Content-Disposition', "attachment; filename*=UTF-8''" + quote(path.name, safe=''))
                self.send_header('Content-Length', str(path.stat().st_size))
                self.send_header('Cache-Control', 'no-store')
                self.end_headers()
                with path.open('rb') as source:
                    import shutil
                    shutil.copyfileobj(source, self.wfile)
                return
            if not self.allowed():
                return self.reply(403, {'error': '服务令牌或网页来源无效'})
            try:
                if parsed.path == '/health':
                    return self.reply(200, {'engine': 'BabelDOC', 'api': 1})
                if parsed.path.startswith('/jobs/'):
                    return self.reply(200, gateway.snapshot(parsed.path.split('/')[-1]))
                self.reply(404, {'error': '接口不存在'})
            except KeyError:
                self.reply(404, {'error': '任务不存在'})

        def do_POST(self):
            if not self.allowed():
                return self.reply(403, {'error': '服务令牌或网页来源无效'})
            try:
                size = int(self.headers.get('Content-Length', '-1'))
                parsed = urlsplit(self.path)
                if size < 0 or size > (LIMIT if parsed.path == '/uploads' else 65536):
                    return self.reply(413, {'error': '请求过大，文档上限 100 MB'})
                if parsed.path == '/uploads':
                    name = Path(parse_qs(parsed.query).get('name', ['document.pdf'])[0]).name
                    if Path(name).suffix.lower() not in ('.pdf', '.docx', '.epub'):
                        raise ValueError('仅支持 PDF、DOCX、EPUB')
                    upload = secrets.token_hex(16)
                    path = gateway.root / upload / name
                    path.parent.mkdir()
                    remaining = size
                    with path.open('wb') as dest:
                        while remaining:
                            chunk = self.rfile.read(min(65536, remaining))
                            if not chunk:
                                raise ValueError('上传未完成')
                            dest.write(chunk)
                            remaining -= len(chunk)
                    with gateway.lock:
                        gateway.uploads[upload] = path
                    return self.reply(201, {'upload': upload})
                data = json.loads(self.rfile.read(size))
                if parsed.path == '/jobs':
                    result = gateway.start(data['upload'], data['settings'], data.get('api_key', ''), data.get('term_api_key', ''))
                    return self.reply(201, {k: v for k, v in result.items() if not k.startswith('_')})
                if parsed.path == '/cancel':
                    with gateway.lock:
                        job = gateway.jobs[data['id']]
                        process = job.get('_process')
                        if process:
                            process.terminate()
                        job.update(status='cancelled', stage='任务已取消')
                    return self.reply(200, {'status': 'cancelled'})
                if parsed.path == '/downloads':
                    with gateway.lock:
                        job = gateway.jobs[data['id']]
                        index = int(data['index'])
                        if index < 0:
                            raise ValueError('无效文件')
                        path = Path(job['files'][index]).resolve()
                        if not path.is_relative_to(gateway.root) or not path.is_file():
                            raise ValueError('结果文件无效')
                        ticket = secrets.token_urlsafe(32)
                        gateway.tickets[ticket] = (path, time.monotonic() + 120)
                    return self.reply(200, {'path': '/download?ticket=' + ticket})
                self.reply(404, {'error': '接口不存在'})
            except (ValueError, KeyError, TypeError, IndexError):
                self.reply(400, {'error': '请求无效，或翻译服务正忙'})
    return Handler


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--host', default='127.0.0.1')
    parser.add_argument('--port', type=int, default=8787)
    parser.add_argument('--data', default='output/gateway')
    parser.add_argument('--origin', action='append', default=[])
    args = parser.parse_args()
    token = os.environ.get('BABELDOC_SERVER_TOKEN', '')
    if len(token) < 24:
        parser.error('请通过 BABELDOC_SERVER_TOKEN 设置至少 24 字符的服务令牌')
    gateway = Gateway(args.data, token, args.origin)
    print(f'BabelDOC gateway: {args.host}:{args.port}', flush=True)
    ThreadingHTTPServer((args.host, args.port), handler(gateway)).serve_forever()
