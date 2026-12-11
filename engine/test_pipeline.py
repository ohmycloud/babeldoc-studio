"""Opt-in full PDF smoke test with a local deterministic model service.

Run: BABELDOC_RUN_PDF_SMOKE=1 engine/.venv/bin/python -m unittest discover -s engine -p test_pipeline.py -v
This uses real BabelDOC layout, translation callbacks, fonts, typesetting and PDF writing.
"""
import json
import hashlib
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import threading
import unittest
import pymupdf
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parent.parent


class FakeModel(BaseHTTPRequestHandler):
    calls = 0
    requests = []

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        type(self).calls += 1
        type(self).requests.append((self.path, self.headers.get('Authorization'), body))
        prompt = body['messages'][-1]['content']
        translated = '这是一份本地模型生成的测试译文，用来验证文档解析、翻译和排版。'
        if body['model'].startswith('term-smoke-'):
            content = json.dumps([{'src': 'document', 'tgt': '文档术语'}], ensure_ascii=False)
        elif '## Here is the input:' in prompt:
            entries = json.loads(prompt.split('## Here is the input:')[-1])
            content = json.dumps([{'id': entry['id'], 'output': translated} for entry in entries], ensure_ascii=False)
        elif 'translations' in body['messages'][0]['content']:
            content = json.dumps({'translations': [translated for _ in json.loads(prompt)]}, ensure_ascii=False)
        else:
            content = translated
        result = {'id': 'local-smoke', 'object': 'chat.completion', 'created': 0,
                  'model': body['model'], 'choices': [{'index': 0, 'finish_reason': 'stop',
                  'message': {'role': 'assistant', 'content': content}}],
                  'usage': {'prompt_tokens': 1, 'completion_tokens': 1, 'total_tokens': 2}}
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(json.dumps(result, ensure_ascii=False).encode())

    def log_message(self, *_args):
        pass


class EditablePipelineTests(unittest.TestCase):
    def test_docx_translation_calls_the_model_and_writes_a_readable_archive(self):
        from test_documents import WORD
        from lxml import etree

        server = ThreadingHTTPServer(('127.0.0.1', 0), FakeModel)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with tempfile.TemporaryDirectory() as temp:
                source = Path(temp) / 'book.docx'
                with ZipFile(source, 'w') as archive:
                    archive.writestr('word/document.xml', WORD)
                request = {'action': 'translate', 'input': str(source), 'job_output': str(Path(temp) / 'output'),
                           'api_key': 'local-test', 'settings': {
                               'base_url': f'http://127.0.0.1:{server.server_port}/v1', 'model': 'local-docx',
                               'lang_in': 'en', 'lang_out': 'zh', 'qps': 20}}
                process = subprocess.run([sys.executable, '-u', str(ROOT / 'engine/bridge.py')],
                                         input=json.dumps(request) + '\n', capture_output=True, text=True, timeout=30, check=False)
                events = [json.loads(line) for line in process.stdout.splitlines()]
                self.assertEqual(process.returncode, 0, events)
                self.assertEqual(events[-1]['type'], 'result', events)
                with ZipFile(events[-1]['files'][0]) as archive:
                    root = etree.fromstring(archive.read('word/document.xml'))
                    self.assertIn('测试译文', ''.join(root.itertext()))
                    self.assertEqual(len(root.xpath('//*[local-name()="b"]')), 1)
        finally:
            server.shutdown()
            server.server_close()
            thread.join()


@unittest.skipUnless(os.environ.get('BABELDOC_RUN_PDF_SMOKE') == '1', 'set BABELDOC_RUN_PDF_SMOKE=1 for the full engine test')
class PipelineTests(unittest.TestCase):
    def test_pdf_output_options_preserve_page_selection_layout_and_order(self):
        server = ThreadingHTTPServer(('127.0.0.1', 0), FakeModel)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        (ROOT / 'tmp').mkdir(exist_ok=True)
        directory = Path(tempfile.mkdtemp(prefix='pdf-output-options-', dir=ROOT / 'tmp'))
        try:
            source = directory / 'chapters.pdf'
            with pymupdf.open() as document:
                for marker in ('ONE', 'TWO', 'THREE'):
                    page = document.new_page(width=400, height=500)
                    page.insert_text((45, 70), f'ORIGINAL_PAGE_{marker}', fontsize=16)
                    page.insert_textbox(pymupdf.Rect(45, 100, 355, 300),
                        'A reliable document translation preserves meaning and structure. '
                        'This chapter describes how readers can compare the original text and its translation.', fontsize=12)
                    page.insert_text((45, 330), 'FORMULA_TOKEN_42', fontname='cour', fontsize=12)
                document.save(source)
            original_hash = hashlib.sha256(source.read_bytes()).hexdigest()
            cases = (
                ('retain-unselected', '2', {'max_pages_per_part': 1, 'only_translated_pages': False}, 2),
                ('alternating-split', '-2', {'dual_layout': 'alternating', 'translate_first': True,
                    'watermark': 'both', 'font': 'sans-serif', 'only_translated_pages': True, 'max_pages_per_part': 1,
                    'formula_font_pattern': r'.*Courier.*', 'formula_char_pattern': r'[@]',
                    'split_short_lines': True, 'short_line_split_factor': 0.6, 'disable_rich_text': True,
                    'skip_clean': True, 'merge_alternating_line_numbers': False, 'remove_non_formula_lines': True,
                    'non_formula_line_iou_threshold': 0.95, 'figure_table_protection_threshold': 0.75,
                    'min_text_length': 10, 'enable_graphic_element_process': False,
                    'skip_formula_offset_calculation': True}, 4),
                ('side-by-side', '2-', {'dual_layout': 'side_by_side', 'translate_first': False,
                    'watermark': 'no_watermark', 'font': 'serif', 'only_translated_pages': True, 'max_pages_per_part': 0}, 2),
                ('short-text-skipped', '1', {'min_text_length': 1000, 'only_translated_pages': True, 'max_pages_per_part': 0}, 2),
            )
            report = []
            for name, pages, pdf_options, count in cases:
                with self.subTest(name=name):
                    calls_before = FakeModel.calls
                    skipped = name == 'short-text-skipped'
                    request = {'action': 'translate', 'input': str(source), 'job_output': str(directory / name),
                        'api_key': 'local-test', 'settings': {
                            'base_url': f'http://127.0.0.1:{server.server_port}/v1', 'model': 'pdf-options-' + name,
                            'lang_in': 'en', 'lang_out': 'zh', 'pages': pages, 'output': 'both', 'auto_glossary': False,
                            'ignore_cache': True, 'ocr_mode': 'off', 'workers': 2, 'qps': 20, 'pdf': pdf_options}}
                    # Use the same concatenated script that Rust embeds in the application.
                    script = '\n'.join((ROOT / 'engine' / f'{module}.py').read_text() for module in ('providers', 'documents', 'bridge'))
                    process = subprocess.run([sys.executable, '-B', '-u', '-c', script], input=json.dumps(request) + '\n',
                        capture_output=True, text=True, timeout=240, check=False)
                    events = [json.loads(line) for line in process.stdout.splitlines()]
                    self.assertEqual(process.returncode, 0, (events[-3:], process.stderr[-2000:]))
                    self.assertEqual(events[-1]['type'], 'result', events[-3:])
                    if skipped:
                        self.assertEqual(FakeModel.calls, calls_before, 'short text must not be sent to the model')
                    else:
                        self.assertGreater(FakeModel.calls, calls_before, 'eligible text must reach the model')
                    files = events[-1]['files']
                    self.assertEqual(len(files), count, files)
                    self.assertEqual(len(files), len(set(files)), 'aliases must not appear twice')
                    for filename in files:
                        with pymupdf.open(filename) as document:
                            dual = Path(filename).name.endswith('dual.pdf')
                            alternating = pdf_options.get('dual_layout', 'side_by_side') == 'alternating'
                            self.assertEqual(document.page_count, 3 if name == 'retain-unselected' else (1 if skipped else (4 if dual and alternating else 2)), filename)
                            text = ''.join(page.get_text() for page in document)
                            if skipped:
                                self.assertNotIn('测试译文', re.sub(r'\s', '', text), filename)
                                self.assertIn('ORIGINAL_PAGE_ONE', text, filename)
                                self.assertIn('A reliable document translation', text, filename)
                            else:
                                self.assertIn('测试译文', re.sub(r'\s', '', text), filename)
                            if alternating:
                                self.assertIn('FORMULA_TOKEN_42', re.sub(r'\s', '', text),
                                              'custom formula fonts must preserve formula text')
                            if name == 'retain-unselected':
                                self.assertIn('测试译文', re.sub(r'\s', '', document[1].get_text()))
                                for index in (0, 2):
                                    with pymupdf.open(source) as original:
                                        self.assertEqual(document[index].get_text(), original[index].get_text() * (2 if dual else 1))
                                continue
                            if dual and not skipped:
                                if alternating:
                                    self.assertIn('测试译文', re.sub(r'\s', '', document[0].get_text()))
                                    self.assertIn('ORIGINAL_PAGE_ONE', document[1].get_text())
                                    self.assertIn('ORIGINAL_PAGE_TWO', document[3].get_text())
                                    self.assertNotIn('ORIGINAL_PAGE_THREE', text)
                                else:
                                    self.assertIn('ORIGINAL_PAGE_TWO', document[0].get_text())
                                    self.assertIn('ORIGINAL_PAGE_THREE', document[1].get_text())
                                    self.assertNotIn('ORIGINAL_PAGE_ONE', text)
                                    self.assertGreater(document[0].rect.width, 750)
                                    original = document[0].search_for('ORIGINAL_PAGE_TWO')[0]
                                    chinese = document[0].search_for('测试译文')[0]
                                    self.assertLess(original.x0, chinese.x0, 'original must occupy the left side')
                            document[0].get_pixmap().save(directory / f'{name}-{Path(filename).name}.png')
                    report.append({'case': name, 'options': pdf_options, 'pages': pages, 'files': files,
                                   'model_requests': FakeModel.calls - calls_before})
            self.assertEqual(hashlib.sha256(source.read_bytes()).hexdigest(), original_hash)
            (directory / 'verification.json').write_text(json.dumps(report, ensure_ascii=False, indent=2))
            print(f'\nPDF output artifacts: {directory}', flush=True)
        finally:
            server.shutdown()
            server.server_close()
            thread.join()

    def test_real_pdf_translation_outputs_both_documents(self):
        FakeModel.requests = []
        FakeModel.calls = 0
        server = ThreadingHTTPServer(('127.0.0.1', 0), FakeModel)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with tempfile.TemporaryDirectory() as temp:
                glossary = Path(temp) / 'terms.csv'
                glossary.write_text('source,target,tgt_lng\ntranslation,翻译术语参考,zh\n', encoding='utf-8')
                request = {'action': 'translate', 'input': str(ROOT / 'examples/welcome.pdf'),
                           'job_output': temp, 'api_key': 'main-test-key', 'term_api_key': 'term-test-key', 'settings': {
                               'base_url': f'http://127.0.0.1:{server.server_port}/v1',
                               'model': 'babeldoc-studio-smoke-' + str(server.server_port), 'lang_in': 'en', 'lang_out': 'zh',
                               'pages': '1', 'output': 'both', 'auto_glossary': True,
                               'custom_prompt': 'Use a precise technical tone. CONFIG_PROMPT_MARKER',
                               'temperature': 0.7, 'request_timeout_seconds': 120, 'extra_body': '{"seed":42}',
                               'glossary_files': [str(glossary)], 'ignore_cache': True,
                               'term': {'base_url': f'http://127.0.0.1:{server.server_port}/term/v1',
                                        'model': 'term-smoke-' + str(server.server_port), 'workers': 1,
                                        'temperature': 0.2, 'request_timeout_seconds': 300, 'extra_body': '{"seed":7}'},
                               'ocr_mode': 'off', 'workers': 2, 'qps': 20}}
                process = subprocess.run([sys.executable, '-u', str(ROOT / 'engine/bridge.py')],
                                         input=json.dumps(request) + '\n', capture_output=True, text=True, timeout=240, check=False)
                events = [json.loads(line) for line in process.stdout.splitlines()]
                self.assertEqual(process.returncode, 0, (events[-3:], process.stderr[-2000:]))
                self.assertEqual(events[-1]['type'], 'result', events[-3:])
                self.assertGreater(FakeModel.calls, 0, 'translation must actually call the local model')
                term_calls = [call for call in FakeModel.requests if call[2]['model'].startswith('term-smoke-')]
                main_calls = [call for call in FakeModel.requests if not call[2]['model'].startswith('term-smoke-')]
                self.assertTrue(term_calls, 'independent term model must actually be called')
                self.assertTrue(main_calls, 'main translation model must actually be called')
                for path, key, body in term_calls:
                    self.assertEqual(path, '/term/v1/chat/completions')
                    self.assertEqual(key, 'Bearer term-test-key')
                    self.assertEqual(body['temperature'], 0.2)
                    self.assertEqual(body['seed'], 7)
                for path, key, body in main_calls:
                    self.assertEqual(path, '/v1/chat/completions')
                    self.assertEqual(key, 'Bearer main-test-key')
                    self.assertEqual(body['temperature'], 0.7)
                    self.assertEqual(body['seed'], 42)
                self.assertTrue(any('CONFIG_PROMPT_MARKER' in json.dumps(body) for _, _, body in main_calls))
                self.assertTrue(any('翻译术语参考' in json.dumps(body, ensure_ascii=False) for _, _, body in main_calls))
                files = events[-1]['files']
                self.assertTrue(any(name.endswith('.csv') for name in files), 'auto glossary should be exported')
                self.assertEqual(len([name for name in files if name.endswith('.pdf')]), 2)
                for name in files:
                    if name.endswith('.pdf'):
                        with pymupdf.open(name) as pdf:
                            self.assertGreater(pdf.page_count, 0)
                            self.assertIn('测试译文', ''.join(page.get_text() for page in pdf).replace(' ', '').replace('\n', ''))
                            (ROOT / 'tmp').mkdir(exist_ok=True)
                            pdf[0].get_pixmap().save(str(ROOT / 'tmp' / ('smoke-' + Path(name).name + '.png')))
        finally:
            server.shutdown()
            server.server_close()
            thread.join()


if __name__ == '__main__':
    unittest.main()
