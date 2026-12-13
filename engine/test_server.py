"""Gateway authentication, upload isolation, engine events and downloads."""
import json
from pathlib import Path
import tempfile
import threading
import time
import unittest
from unittest.mock import patch
from http.server import ThreadingHTTPServer
from urllib.request import Request, urlopen
from urllib.error import HTTPError
import server


class GatewayTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.gateway = server.Gateway(self.temp.name, 'test-token-with-at-least-24-characters', ['https://client.example'])
        self.http = ThreadingHTTPServer(('127.0.0.1', 0), server.handler(self.gateway))
        self.thread = threading.Thread(target=self.http.serve_forever, daemon=True)
        self.thread.start()
        self.url = 'http://127.0.0.1:' + str(self.http.server_port)

    def tearDown(self):
        self.http.shutdown()
        self.http.server_close()
        self.temp.cleanup()

    def request(self, path, body=None, auth=True, headers=None):
        h = {'Authorization': 'Bearer ' + self.gateway.token} if auth else {}
        h.update(headers or {})
        with urlopen(Request(self.url + path, data=body, headers=h), timeout=5) as r:
            return r.status, r.read()

    def test_auth_origin_and_upload_limits(self):
        for headers, auth in (({}, False), ({'Origin': 'https://evil.example'}, True)):
            with self.assertRaises(HTTPError) as error:
                self.request('/health', auth=auth, headers=headers)
            self.assertEqual(error.exception.code, 403)
        self.assertEqual(self.request('/health')[0], 200)
        with self.assertRaises(HTTPError):
            self.request('/uploads?name=a.exe', b'content')
        _, body = self.request('/uploads?name=../../book.pdf', b'%PDF-test')
        upload = json.loads(body)['upload']
        self.assertEqual(self.gateway.uploads[upload].parent.parent, Path(self.temp.name).resolve())

    def test_job_poll_and_single_use_download(self):
        script = '''import sys,json,pathlib
r=json.loads(sys.stdin.readline())
p=pathlib.Path(r['job_output']);p.mkdir();f=p/'translated.pdf';f.write_bytes(b'%PDF-result')
print(json.dumps({'type':'result','files':[str(f)]}))
'''
        _, body = self.request('/uploads?name=book.pdf', b'%PDF-test')
        with patch.object(server, 'SCRIPT', script):
            _, body = self.request('/jobs', json.dumps({'upload': json.loads(body)['upload'], 'settings': {}}).encode())
            job = json.loads(body)['id']
            for _ in range(100):
                _, body = self.request('/jobs/' + job)
                state = json.loads(body)
                if state['status'] != 'running':
                    break
                time.sleep(.01)
        self.assertEqual(state['status'], 'succeeded')
        self.assertEqual(state['files'], ['translated.pdf'])
        self.assertNotIn('_process', state)
        _, body = self.request('/downloads', json.dumps({'id': job, 'index': 0}).encode())
        path = json.loads(body)['path']
        self.assertEqual(self.request(path, auth=False)[1], b'%PDF-result')
        with self.assertRaises(HTTPError):
            self.request(path, auth=False)

    def test_cancellation_releases_single_job_slot(self):
        with patch.object(server, 'SCRIPT', "import sys,time;sys.stdin.readline();time.sleep(60)"):
            _, body = self.request('/uploads?name=book.pdf', b'%PDF-test')
            upload = json.loads(body)['upload']
            _, body = self.request('/jobs', json.dumps({'upload': upload, 'settings': {}}).encode())
            job = json.loads(body)['id']
            self.request('/cancel', json.dumps({'id': job}).encode())
            for _ in range(100):
                if self.gateway.slot.acquire(blocking=False):
                    self.gateway.slot.release()
                    break
                time.sleep(.01)
            else:
                self.fail('cancelled worker did not release gateway')
            self.assertEqual(self.gateway.snapshot(job)['status'], 'cancelled')

    def test_expired_download_is_refused(self):
        path = Path(self.temp.name) / 'test.pdf'
        path.write_bytes(b'%PDF-test')
        self.gateway.tickets['expired'] = (path, 0)
        with self.assertRaises(HTTPError) as error:
            self.request('/download?ticket=expired', auth=False)
        self.assertEqual(error.exception.code, 403)
