"""Opt-in integration checks against an installed local Ollama model.

Run: BABELDOC_RUN_OLLAMA=1 engine/.venv/bin/python -m unittest discover -s engine -p test_ollama.py -v
The generated fixtures and translated files are retained under tmp/ollama-live-*.
"""
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from zipfile import ZipFile, ZIP_DEFLATED, ZIP_STORED

from lxml import etree

ROOT = Path(__file__).resolve().parent.parent
BASE_URL = os.environ.get("BABELDOC_LOCAL_BASE_URL", "http://127.0.0.1:11434/v1")
MODEL = os.environ.get("BABELDOC_LOCAL_MODEL", os.environ.get("BABELDOC_OLLAMA_MODEL", "gemma3:12b"))
EXTRA_BODY = json.loads(os.environ.get("BABELDOC_LOCAL_EXTRA_BODY", '{"seed":42,"top_p":0.9}'))


def fixtures(directory):
    """Create minimal real Office Open XML and EPUB 2 archives."""
    image = (ROOT / 'assets/icon/AppIcon.iconset/icon_32x32.png').read_bytes()
    word = directory / 'reading.docx'
    with ZipFile(word, 'w', compression=ZIP_DEFLATED) as archive:
        archive.writestr('[Content_Types].xml', '''<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>''')
        archive.writestr('_rels/.rels', '''<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>''')
        archive.writestr('word/document.xml', '''<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Reading opens new worlds.</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">A good translation preserves </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>meaning and structure.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>''')
        archive.writestr('word/media/sample.png', image)
    book = directory / 'reading.epub'
    with ZipFile(book, 'w', compression=ZIP_DEFLATED) as archive:
        archive.writestr('mimetype', 'application/epub+zip', compress_type=ZIP_STORED)
        archive.writestr('META-INF/container.xml', '''<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>''')
        archive.writestr('OPS/book.opf', '''<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="book-id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book-id">urn:uuid:babeldoc-ollama-test</dc:identifier><dc:title>Local Translation Test</dc:title><dc:language>en</dc:language></metadata><manifest><item id="chapter" href="chapter.xhtml" media-type="application/xhtml+xml"/><item id="image" href="sample.png" media-type="image/png"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="ncx"><itemref idref="chapter"/></spine></package>''')
        archive.writestr('OPS/toc.ncx', '''<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="urn:uuid:babeldoc-ollama-test"/></head><docTitle><text>Local Translation Test</text></docTitle><navMap><navPoint id="ch1" playOrder="1"><navLabel><text>Reading</text></navLabel><content src="chapter.xhtml"/></navPoint></navMap></ncx>''')
        archive.writestr('OPS/chapter.xhtml', '''<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Reading</title></head><body><h1>Reading opens new worlds.</h1><p>A good translation preserves <b>meaning and structure.</b></p><pre>print("keep this code")</pre><img src="sample.png" alt="Sample"/></body></html>''')
        archive.writestr('OPS/sample.png', image)
    return word, book


QUALITY_TEXT = ('The research library stores 12 books. Do not delete the original files. '
                'On 2026-12-03, the reading group will discuss chapter 3.')


def quality_fixtures(directory):
    sources = fixtures(directory)
    for source in sources:
        with ZipFile(source) as archive:
            items = [(item, archive.read(item)) for item in archive.infolist()]
        part = 'word/document.xml' if source.suffix == '.docx' else 'OPS/chapter.xhtml'
        with ZipFile(source, 'w') as archive:
            for item, content in items:
                if item.filename == part:
                    xml = content.decode()
                    if source.suffix == '.docx':
                        xml = xml.replace('<w:sectPr>', f'<w:p><w:r><w:t>{QUALITY_TEXT}</w:t></w:r></w:p><w:sectPr>')
                    else:
                        xml = xml.replace('</body>', f'<p>{QUALITY_TEXT}</p></body>')
                    content = xml.encode()
                archive.writestr(item, content)
    return sources


@unittest.skipUnless(os.environ.get('BABELDOC_RUN_OLLAMA') == '1' or os.environ.get('BABELDOC_RUN_LOCAL') == '1', 'set BABELDOC_RUN_OLLAMA=1 to use local Ollama')
class OllamaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from urllib.parse import urlparse
        assert urlparse(BASE_URL).hostname in ('127.0.0.1', 'localhost', '::1'), 'live tests require a loopback endpoint'
        (ROOT / 'tmp').mkdir(exist_ok=True)
        cls.directory = Path(tempfile.mkdtemp(prefix='local-live-' if os.environ.get('BABELDOC_RUN_LOCAL') == '1' else 'ollama-live-', dir=ROOT / 'tmp'))
        cls.sources = quality_fixtures(cls.directory)
        cls.glossary = cls.directory / "terms.csv"
        cls.glossary.write_text("source,target,tgt_lng\nresearch library,研究资料馆,zh\n", encoding="utf-8")
        cls.results = []
        print(f'\nOllama artifacts: {cls.directory}', flush=True)

    def bridge(self, action, source=None):
        request = {'action': action, 'api_key': '', 'settings': {
            'base_url': BASE_URL, 'model': MODEL, 'lang_in': 'en', 'lang_out': 'zh', 'qps': 1,
            'workers': 1, 'temperature': 0, 'request_timeout_seconds': 300, 'auto_glossary': False,
            'extra_body': json.dumps(EXTRA_BODY), 'glossary_files': [str(self.glossary)],
            'custom_prompt': 'Use Simplified Chinese. Preserve all numbers and dates in YYYY-MM-DD format. Follow the supplied glossary.'}}
        if source:
            request.update(input=str(source), job_output=str(self.directory / source.suffix[1:]))
        if source and source.suffix == '.pdf':
            request['settings'].update(output='both', pages='', ignore_cache=True, ocr_mode='off',
                pdf={'min_text_length': 1, 'skip_formula_offset_calculation': True,
                     'enable_graphic_element_process': False, 'formula_font_pattern': '.*Courier.*'})
        started = time.monotonic()
        capture = self.directory / f'{action}-{source.name if source else "models"}-model.jsonl'
        # Observe real SDK responses without changing request or response content.
        recorder = """
import json
from pathlib import Path
from openai.resources.chat.completions import Completions
_original_create = Completions.create
def _record_create(self, *args, **kwargs):
    result = _original_create(self, *args, **kwargs)
    with Path(CAPTURE_PATH).open('a') as output:
        output.write(json.dumps({'model': kwargs.get('model'), 'messages': kwargs.get('messages'),
            'extra_body': kwargs.get('extra_body'), 'content': result.choices[0].message.content}, ensure_ascii=False) + '\\n')
    return result
Completions.create = _record_create
""".replace('CAPTURE_PATH', repr(str(capture)))
        script = recorder + '\n'.join((ROOT / 'engine' / f'{name}.py').read_text() for name in ('providers', 'documents', 'bridge'))
        log = self.directory / f'{action}-{source.name if source else "models"}.log'
        with log.open('w') as stderr:
            result = subprocess.run([sys.executable, '-B', '-u', '-c', script],
                                    input=json.dumps(request) + '\n', stdout=subprocess.PIPE,
                                    stderr=stderr, text=True, timeout=600, check=False)
        events = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual(result.returncode, 0, (events[-3:], log.read_text()[-2000:]))
        self.assertTrue(events, 'worker must emit a result')
        return events[-1], round(time.monotonic() - started, 2)

    def assert_translation_content(self, text):
        compact = re.sub(r"\s", "", text)
        self.assertIn('研究资料馆', compact, text)
        self.assertIn('12', compact, text)
        self.assertIn('2026-12-03', compact, text)
        self.assertRegex(compact, r'(?:不|勿).{0,12}删除', text)
        self.assertGreater(sum('\u4e00' <= c <= '\u9fff' for c in text), 30, text)

    def save_record(self, record):
        record.update(model=MODEL, base_url=BASE_URL, runtime=sys.executable,
                      extra_body=EXTRA_BODY, source_unchanged=True)
        self.results.append(record)
        (self.directory / 'results.json').write_text(json.dumps(self.results, ensure_ascii=False, indent=2))

    def test_pdf_uses_real_model_and_preserves_formula_numbers_and_source(self):
        import pymupdf

        source = self.directory / 'research.pdf'
        with pymupdf.open() as pdf:
            page = pdf.new_page(width=500, height=620)
            page.insert_text((45, 60), 'Document Translation Check', fontsize=18)
            page.insert_textbox(pymupdf.Rect(45, 100, 450, 240), QUALITY_TEXT, fontsize=12)
            page.insert_text((45, 300), 'E = mc2', fontsize=14, fontname='cour')
            pdf.save(source)
        before = hashlib.sha256(source.read_bytes()).hexdigest()
        event, seconds = self.bridge('translate', source)
        self.assertEqual(event['type'], 'result', event)
        self.assertEqual(len(event['files']), 2, event)
        self.assertEqual(hashlib.sha256(source.read_bytes()).hexdigest(), before)
        for filename in event['files']:
            with pymupdf.open(filename) as document:
                self.assertEqual(document.page_count, 1)
                text = ''.join(page.get_text() for page in document)
                self.assert_translation_content(text)
                self.assertIn('E=mc2', re.sub(r'\s', '', text))
                dual = Path(filename).name.endswith('dual.pdf')
                self.assertEqual(text.count('Document Translation Check'), 1 if dual else 0,
                                 'context-only titles must not leak into translated body text')
                self.assertGreater(document[0].rect.width, 900 if dual else 400)
                if dual:
                    self.assertIn('The research library stores 12 books.', text)
            self.save_record({'format': 'pdf-dual' if dual else 'pdf-mono', 'seconds': seconds,
                              'source': str(source), 'output': filename, 'text': text,
                              'formula_preserved': True, 'numbers_and_negation_checked': True})
        self.assertEqual(hashlib.sha256(source.read_bytes()).hexdigest(), before)
        print(f'\nPDF mono + dual: {seconds}s', flush=True)

    def test_installed_model_is_discoverable(self):
        event, _ = self.bridge('models')
        self.assertEqual(event['type'], 'models')
        self.assertIn(MODEL, event['models'], f'Install {MODEL} in Ollama first')

    def test_docx_and_epub_use_real_model_and_preserve_resources(self):
        for source in self.sources:
            with self.subTest(format=source.suffix):
                before = hashlib.sha256(source.read_bytes()).hexdigest()
                event, seconds = self.bridge('translate', source)
                self.assertEqual(event['type'], 'result', event)
                target = Path(event['files'][0])
                part = 'word/document.xml' if source.suffix == '.docx' else 'OPS/chapter.xhtml'
                with ZipFile(source) as original, ZipFile(target) as translated:
                    self.assertEqual(original.namelist(), translated.namelist())
                    for name in original.namelist():
                        if name != part:
                            self.assertEqual(original.read(name), translated.read(name), name)
                    root = etree.fromstring(translated.read(part))
                    text = ''.join(root.itertext())
                    self.assert_translation_content(text)
                    for tag in ('b', 'i') if source.suffix == '.docx' else ('b', 'pre', 'img'):
                        self.assertEqual(len(root.xpath(f'//*[local-name()="{tag}"]')), 1, tag)
                    if source.suffix == '.epub':
                        self.assertEqual(translated.infolist()[0].compress_type, ZIP_STORED)
                        self.assertEqual(root.xpath('//*[local-name()="pre"]/text()'), ['print("keep this code")'])
                self.assertEqual(hashlib.sha256(source.read_bytes()).hexdigest(), before)
                record = {'format': source.suffix[1:], 'model': MODEL, 'base_url': BASE_URL,
                          'seconds': seconds, 'source': str(source), 'output': str(target),
                          'text': text, 'resources_unchanged': True, 'source_unchanged': True}
                self.save_record(record)
                print(f'\n{source.suffix}: {seconds}s — {text}', flush=True)


if __name__ == '__main__':
    unittest.main()
