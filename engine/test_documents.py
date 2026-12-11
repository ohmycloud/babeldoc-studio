"""Container and failure tests with deterministic model output, no external API."""
import json
from pathlib import Path
import tempfile
import threading
import unittest
from zipfile import ZipFile, ZIP_STORED
from lxml import etree
from documents import translate_archive

WORD = b'''<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w"><w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hello </w:t></w:r><w:r><w:t>world</w:t></w:r></w:p></w:body></w:document>'''
CONTAINER = b'<container><rootfiles><rootfile full-path="OPS/content.opf"/></rootfiles></container>'
OPF = b'<package><manifest><item id="ch" href="chapter.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch"/></spine></package>'
CHAPTER = b'<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Title</title></head><body><p>Hello <b>world</b> today.</p><pre>keep code</pre><img src="cover.png"/></body></html>'


class DocumentTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.events = []

    def tearDown(self):
        self.temp.cleanup()

    def run_document(self, source, translator=lambda texts: ['译文' for _ in texts], cancelled=None):
        translate_archive({'input': str(source), 'job_output': str(self.root / 'output'),
                           'settings': {'qps': 20}}, lambda kind, **payload: self.events.append({'type': kind, **payload}), translator, cancelled)

    def make_docx(self):
        source = self.root / 'book.docx'
        with ZipFile(source, 'w') as archive:
            archive.writestr('word/document.xml', WORD)
            archive.writestr('word/media/image.png', b'unchanged image')
        return source

    def test_docx_keeps_styles_whitespace_and_binary_resources(self):
        source = self.make_docx()
        original = source.read_bytes()
        self.run_document(source)
        with ZipFile(self.events[-1]['files'][0]) as archive:
            root = etree.fromstring(archive.read('word/document.xml'))
            self.assertEqual(root.xpath('//*[local-name()="t"]/text()'), ['译文 ', '译文'])
            self.assertEqual(len(root.xpath('//*[local-name()="b"]')), 1)
            self.assertIn('xmlns:mc=', archive.read('word/document.xml').decode())
            self.assertEqual(archive.read('word/media/image.png'), b'unchanged image')
        self.assertEqual(source.read_bytes(), original)

    def test_epub_keeps_mimetype_first_stored_and_code_unchanged(self):
        source = self.root / 'book.epub'
        with ZipFile(source, 'w') as archive:
            archive.writestr('mimetype', 'application/epub+zip', compress_type=ZIP_STORED)
            archive.writestr('META-INF/container.xml', CONTAINER)
            archive.writestr('OPS/content.opf', OPF)
            archive.writestr('OPS/chapter.xhtml', CHAPTER)
            archive.writestr('OPS/cover.png', b'cover image')
        self.run_document(source)
        with ZipFile(self.events[-1]['files'][0]) as archive:
            self.assertEqual(archive.infolist()[0].filename, 'mimetype')
            self.assertEqual(archive.infolist()[0].compress_type, ZIP_STORED)
            root = etree.fromstring(archive.read('OPS/chapter.xhtml'))
            self.assertEqual(root.xpath('//*[local-name()="pre"]/text()'), ['keep code'])
            self.assertEqual(root.xpath('//*[local-name()="b"]/text()'), ['译文'])
            self.assertEqual(archive.read('OPS/cover.png'), b'cover image')

    def test_invalid_model_output_never_publishes_a_partial_document(self):
        with self.assertRaisesRegex(ValueError, '数量'):
            self.run_document(self.make_docx(), lambda _texts: ['incomplete'])
        self.assertFalse(list((self.root / 'output').glob('*.docx')))
        self.assertFalse(list((self.root / 'output').glob('*.partial')))

    def test_cancelled_document_never_publishes_a_result(self):
        cancelled = threading.Event()
        cancelled.set()
        self.run_document(self.make_docx(), cancelled=cancelled)
        self.assertEqual(self.events[-1]['type'], 'cancelled')
        self.assertFalse(list((self.root / 'output').glob('*.docx')))

    def test_signed_or_drm_documents_are_rejected(self):
        source = self.make_docx()
        with ZipFile(source, 'a') as archive:
            archive.writestr('_xmlsignatures/sig1.xml', '<signature/>')
        with self.assertRaisesRegex(ValueError, '签名'):
            self.run_document(source)


if __name__ == '__main__':
    unittest.main()
