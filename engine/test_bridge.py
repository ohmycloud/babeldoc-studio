"""Protocol smoke tests, using the real engine and a local model-list endpoint."""
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import sys
import threading
import unittest
import tempfile
from unittest.mock import patch
import bridge

BRIDGE = Path(__file__).with_name("bridge.py")


def request(action, base_url="http://127.0.0.1:1/v1", key="", model="local-test"):
    result = subprocess.run(
        [sys.executable, "-u", str(BRIDGE)],
        input=json.dumps({"action": action, "api_key": key,
                          "settings": {"base_url": base_url, "model": model}}) + "\n",
        capture_output=True, text=True, timeout=90, check=False,
    )
    events = [json.loads(line) for line in result.stdout.splitlines()]
    return result.returncode, events


class ProgressLabelTests(unittest.TestCase):
    def test_term_counts_are_part_local(self):
        self.assertEqual(bridge.pdf_progress_stage({"stage": "Automatic Term Extraction",
            "stage_current": 352, "stage_total": 473, "part_index": 1, "total_parts": 13}),
            "第 1/13 段 · 自动提取术语（本阶段 74%）")
        self.assertEqual(bridge.pdf_progress_stage({"stage": "Typesetting"}), "排版")
        self.assertEqual(bridge.pdf_progress_stage({"stage": "Future stage"}), "Future stage")
        self.assertEqual(bridge.pdf_progress_stage({"stage": "Translate Paragraphs",
            "stage_current": 9, "stage_total": 8}), "翻译正文（本阶段 100%）")


class ModelEndpoint(BaseHTTPRequestHandler):
    received = []

    def do_GET(self):
        if self.headers.get("Authorization") != "Bearer test-secret":
            self.send_response(401)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(b'{"data":[{"id":"local-test"}]}')

    def do_POST(self):
        if self.headers.get("Authorization") != "Bearer test-secret":
            self.send_response(401)
            self.end_headers()
            return
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        type(self).received.append((self.path, body))
        try:
            segments = json.loads(body['messages'][-1]['content'])
        except ValueError:
            segments = [None]
        content = json.dumps({'translations': ['你好，世界。' for _ in segments]}, ensure_ascii=False)
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(json.dumps({'id': 'test', 'object': 'chat.completion', 'created': 0,
            'model': body['model'], 'choices': [{'index': 0, 'finish_reason': 'stop',
            'message': {'role': 'assistant', 'content': content}}]}).encode())

    def log_message(self, *_args):
        pass


class BridgeTests(unittest.TestCase):
    def test_pdf_preview_renders_requested_page_and_clamps_page_number(self):
        import pymupdf
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / 'two-pages.pdf'
            with pymupdf.open() as pdf:
                pdf.new_page().insert_text((40, 40), 'First page')
                pdf.new_page().insert_text((40, 40), 'Second page')
                pdf.save(source)
            with patch.object(bridge, 'emit') as emit:
                bridge.preview_pdf({'input': str(source), 'job_output': temp, 'page': 10})
                kind = emit.call_args.args[0]
                payload = emit.call_args.kwargs
                self.assertEqual(kind, 'preview')
                self.assertEqual(payload['page'], 2)
                self.assertEqual(payload['pages'], 2)
                self.assertTrue(Path(payload['image']).read_bytes().startswith(b'\x89PNG'))

    def test_updates_reject_invalid_links_and_compare_semantic_versions(self):
        from io import BytesIO
        settings = {'update_url': 'https://updates.example.test/manifest.json'}
        with patch('urllib.request.urlopen', return_value=BytesIO(b'{"version":"0.10.0","url":"https://updates.example.test/release"}')):
            with patch.object(bridge, 'emit') as emit:
                bridge.check_update({'settings': settings})
                self.assertEqual(emit.call_args.args[0], 'update')
                self.assertEqual(emit.call_args.kwargs['version'], '0.10.0')
        with patch('urllib.request.urlopen', return_value=BytesIO(b'{"version":"0.1.0","url":"https://updates.example.test/release"}')):
            with patch.object(bridge, 'emit') as emit:
                bridge.check_update({'settings': settings})
                self.assertEqual(emit.call_args.args[0], 'checked')
        with patch('urllib.request.urlopen', return_value=BytesIO(b'{"version":"1.0.0","url":"file:///tmp/app"}')):
            with self.assertRaisesRegex(ValueError, 'HTTPS'):
                bridge.check_update({'settings': settings})

    def test_real_engine_loads(self):
        code, events = request("check")
        self.assertEqual(code, 0, events)
        self.assertEqual(events[-1]["type"], "checked")
        self.assertIn("BabelDOC 0.8.1", events[-1]["message"])

    def test_models_connection_and_authentication_failure(self):
        server = ThreadingHTTPServer(("127.0.0.1", 0), ModelEndpoint)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            base = f"http://127.0.0.1:{server.server_port}/v1"
            code, events = request("connection", base, "test-secret")
            self.assertEqual(code, 0, events)
            self.assertEqual(events[-1]["type"], "checked")
            self.assertIn('有效译文', events[-1]['message'])
            self.assertEqual(ModelEndpoint.received[-1][0], '/v1/chat/completions')
            code, events = request("models", base, "test-secret", model="")
            self.assertEqual(code, 0, events)
            self.assertEqual(events[-1], {"type": "models", "base_url": base, "models": ["local-test"]})
            code, events = request("connection", base, "wrong-secret")
            self.assertEqual(code, 1)
            self.assertEqual(events[-1]["type"], "error")
            self.assertIn("401", events[-1]["message"])
            self.assertNotIn("wrong-secret", json.dumps(events))
        finally:
            server.shutdown()
            server.server_close()
            thread.join()

    def test_cloud_api_options_reach_pdf_word_and_epub_requests(self):
        from providers import pdf_translator
        from test_ollama import fixtures
        from zipfile import ZipFile

        server = ThreadingHTTPServer(('127.0.0.1', 0), ModelEndpoint)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        settings = {'base_url': f'http://127.0.0.1:{server.server_port}/v1beta/openai',
            'model': 'api-key-model', 'lang_in': 'en', 'lang_out': 'zh', 'qps': 20,
            'json_mode': False, 'send_temperature': False, 'reasoning': 'high', 'thinking': 'enabled'}
        query = {'settings': settings, 'api_key': 'test-secret'}
        ModelEndpoint.received = []
        # The Rust binary embeds these modules into one worker script.
        script = '\n'.join((BRIDGE.parent / name).read_text()
                           for name in ('providers.py', 'documents.py', 'bridge.py'))
        try:
            with tempfile.TemporaryDirectory() as temp:
                glossary = Path(temp) / 'terms.csv'
                glossary.write_text('source,target,tgt_lng\nReading,阅读专用,zh\nReading,FRENCH_ONLY,fr\n', encoding='utf-8')
                settings.update(custom_prompt='STYLE_MARKER: keep technical names.', glossary_files=[str(glossary)])
                translator = pdf_translator(query)
                try:
                    self.assertIn('你好', translator.do_llm_translate('Translate Hello', {'request_json_mode': True}))
                finally:
                    translator.client.close()
                for source in fixtures(Path(temp)):
                    query.update(input=str(source), job_output=str(Path(temp) / source.suffix[1:]))
                    query['action'] = 'translate'
                    process = subprocess.run([sys.executable, '-B', '-u', '-c', script],
                        input=json.dumps(query) + '\n', capture_output=True, text=True, timeout=30, check=False)
                    events = [json.loads(line) for line in process.stdout.splitlines()]
                    self.assertEqual(process.returncode, 0, events)
                    self.assertEqual(events[-1]['type'], 'result')
                    with ZipFile(events[-1]['files'][0]) as archive:
                        xml = 'word/document.xml' if source.suffix == '.docx' else 'OPS/chapter.xhtml'
                        self.assertIn('你好', archive.read(xml).decode())
            self.assertGreaterEqual(len(ModelEndpoint.received), 3)
            for path, body in ModelEndpoint.received:
                self.assertEqual(path, '/v1beta/openai/chat/completions')
                self.assertEqual(body['model'], 'api-key-model')
                self.assertNotIn('temperature', body)
                self.assertNotIn('response_format', body)
                self.assertEqual(body['reasoning'], {'effort': 'high'})
                self.assertEqual(body['thinking'], {'type': 'enabled'})
                if body['messages'][0]['role'] == 'system':
                    prompt = body['messages'][0]['content']
                    self.assertIn('STYLE_MARKER', prompt)
                    self.assertIn('阅读专用', prompt)
                    self.assertNotIn('FRENCH_ONLY', prompt)
        finally:
            server.shutdown()
            server.server_close()
            thread.join()

    def test_model_discovery_validates_and_deduplicates_provider_data(self):
        from io import BytesIO
        payload = b'{"data":[{"id":"b"},{"id":"a"},{"id":"b"},{"id":null},{"id":""}]}'
        query = {"settings": {"base_url": "http://127.0.0.1:11434/v1/", "model": ""}}
        with patch('urllib.request.urlopen', return_value=BytesIO(payload)):
            with patch.object(bridge, 'emit') as emit:
                bridge.list_models(query)
                self.assertEqual(emit.call_args.args[0], 'models')
                self.assertEqual(emit.call_args.kwargs['models'], ['a', 'b'])
                self.assertEqual(emit.call_args.kwargs['base_url'], query['settings']['base_url'].rstrip('/'))
        for payload in (b'[]', b'{"data":null}', b'{"models":[]}'):
            with self.subTest(payload=payload), patch('urllib.request.urlopen', return_value=BytesIO(payload)):
                with self.assertRaisesRegex(ValueError, '格式'):
                    bridge.list_models(query)
        with patch('urllib.request.urlopen', return_value=BytesIO(b'{"data":[]}')):
            self.assertEqual(bridge.service_models(query), [])

    def test_custom_temperature_reaches_pdf_test_translation_word_and_epub(self):
        from providers import pdf_translator
        from test_ollama import fixtures

        server = ThreadingHTTPServer(('127.0.0.1', 0), ModelEndpoint)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        settings = {'base_url': f'http://127.0.0.1:{server.server_port}/v1', 'model': 'custom-temperature',
                    'lang_in': 'en', 'lang_out': 'zh', 'temperature': 0.7,
                    'request_timeout_seconds': 120, 'ignore_cache': True, 'qps': 20,
                    'extra_body': '{"seed":42,"top_p":0.9,"max_tokens":4096}'}
        query = {'settings': settings, 'api_key': 'test-secret'}
        ModelEndpoint.received = []
        script = '\n'.join((BRIDGE.parent / name).read_text() for name in ('providers.py', 'documents.py', 'bridge.py'))
        try:
            translator = pdf_translator(query)
            try:
                self.assertEqual(translator.client.timeout, 120)
                self.assertIn('你好', translator.do_llm_translate('Hello', {'request_json_mode': True}))
            finally:
                translator.client.close()
            with patch.object(bridge, 'emit'):
                bridge.check_connection(query)
            with tempfile.TemporaryDirectory() as directory:
                for source in fixtures(Path(directory)):
                    query.update(action='translate', input=str(source), job_output=str(Path(directory) / source.suffix[1:]))
                    process = subprocess.run([sys.executable, '-B', '-u', '-c', script],
                        input=json.dumps(query) + '\n', capture_output=True, text=True, timeout=30, check=False)
                    events = [json.loads(line) for line in process.stdout.splitlines()]
                    self.assertEqual(process.returncode, 0, events)
                    self.assertEqual(events[-1]['type'], 'result')
            self.assertGreaterEqual(len(ModelEndpoint.received), 4)
            for path, body in ModelEndpoint.received:
                self.assertEqual(path, '/v1/chat/completions')
                self.assertEqual(body['temperature'], 0.7)
                self.assertEqual(body['seed'], 42)
                self.assertEqual(body['top_p'], 0.9)
                self.assertEqual(body['max_tokens'], 4096)
        finally:
            server.shutdown()
            server.server_close()
            thread.join()


if __name__ == "__main__":
    unittest.main()
