"""Configuration boundaries: glossary filtering, request secrets, and PDF options."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from providers import load_glossaries, pdf_configuration, pdf_output_options, term_model_request, pdf_translator


class ConfigurationTests(unittest.TestCase):
    def test_page_selection_keeps_empty_regions_without_empty_translation_parts(self):
        from providers import page_selection_split_strategy
        from types import SimpleNamespace
        import pymupdf
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / 'long.pdf'
            with pymupdf.open() as document:
                for _ in range(137):
                    document.new_page()
                document.save(source)
            for selected, expected in ((set(range(2, 6)), [(0, 136)]),
                    ({1, 65}, [(0, 59), (60, 136)]),
                    ({137}, [(0, 136)]),
                    (set(range(1, 138)), [(0, 29), (30, 59), (60, 89), (90, 119), (120, 136)])):
                config = SimpleNamespace(input_file=str(source), only_include_translated_page=False,
                    should_translate_page=lambda page: page in selected)
                parts = page_selection_split_strategy(30).determine_split_points(config)
                self.assertEqual([(p.start_page, p.end_page) for p in parts], expected)
                self.assertEqual([page for part in parts for page in range(part.start_page, part.end_page + 1)], list(range(137)))
                self.assertTrue(all(any(page + 1 in selected for page in range(part.start_page, part.end_page + 1)) for part in parts))
            config.should_translate_page = lambda page: False
            with self.assertRaisesRegex(ValueError, '页码范围'):
                page_selection_split_strategy(30).determine_split_points(config)
            config.only_include_translated_page = True
            self.assertEqual(len(page_selection_split_strategy(30).determine_split_points(config)), 5)

    def test_extra_body_is_validated_before_clients_and_cannot_override_protocol(self):
        from providers import model_client, completion_options, pdf_translator
        invalid = ('[]', 'null', 'true', '{', '{"seed": NaN}', '{"top_p": 1e999}',
                   '{"nested": {"value": Infinity}}', '{"seed": 42, "seed": 43}',
                   '{"model":"other"}', '{"messages":[]}', '{"stream":true}',
                   '{"temperature":0.2}', '{"response_format":{}}', '{"thinking":{}}',
                   '{"reasoning":{}}', '{"extra_headers":{}}', '{"api_key":"secret"}',
                   '{"tools":[]}', '{"n":2}', ' ' * 16385, 42)
        for body in invalid:
            with self.subTest(body=body), patch('openai.OpenAI') as client:
                for action in (model_client, pdf_translator):
                    with self.assertRaises(ValueError):
                        action({'settings': {'extra_body': body}})
                with self.assertRaises(ValueError):
                    completion_options({'extra_body': body})
                client.assert_not_called()

    def test_extra_body_cache_is_canonical_and_term_options_are_independent(self):
        settings = {'base_url': 'http://127.0.0.1:1/v1', 'model': 'test', 'lang_in': 'en',
                    'lang_out': 'zh', 'extra_body': '{"seed":42,"top_p":0.9}', 'auto_glossary': True,
                    'term': {'base_url': 'http://127.0.0.1:1/v1', 'model': 'test', 'extra_body': '{"seed":7}'}}
        options = pdf_configuration({'settings': settings})
        main, term = options['translator'], options['term_extraction_translator']
        try:
            self.assertEqual(main.extra_body, {'seed': 42, 'top_p': 0.9})
            self.assertEqual(term.extra_body, {'seed': 7})
            self.assertNotEqual(main.cache.translate_engine_params, term.cache.translate_engine_params)
            equivalent = pdf_translator({'settings': {**settings, 'extra_body': ' { "top_p": 0.9, "seed": 42 } '}})
            try:
                self.assertEqual(main.cache.translate_engine_params, equivalent.cache.translate_engine_params)
            finally:
                equivalent.client.close()
            settings['term'].pop('extra_body')
            self.assertEqual(term_model_request({'settings': settings})['settings']['extra_body'], '')
        finally:
            main.client.close()
            term.client.close()

    def test_temperature_and_timeout_defaults_and_independent_term_settings(self):
        from providers import model_client, completion_options, pdf_translator

        settings = {'base_url': 'http://127.0.0.1:1/v1', 'model': 'test', 'lang_in': 'en', 'lang_out': 'zh'}
        with model_client({'settings': settings}) as client:
            self.assertEqual(client.timeout, 60)
        default = pdf_translator({'settings': settings})
        try:
            self.assertEqual(default.client.timeout.read, 600)
        finally:
            default.client.close()
        settings.update(temperature=0.7, request_timeout_seconds=120, auto_glossary=True,
            term={'base_url': settings['base_url'], 'model': 'term', 'temperature': 0.2, 'request_timeout_seconds': 300})
        with model_client({'settings': settings}) as client:
            self.assertEqual(client.timeout, 120)
        options = pdf_configuration({'settings': settings})
        try:
            main, term = options['translator'], options['term_extraction_translator']
            self.assertEqual(main.options['temperature'], 0.7)
            self.assertEqual(main.cache.params['temperature'], 0.7)
            self.assertEqual(main.client.timeout, 120)
            self.assertEqual(term.options['temperature'], 0.2)
            self.assertEqual(term.client.timeout, 300)
            self.assertNotEqual(main.cache.translate_engine_params, term.cache.translate_engine_params)
            self.assertEqual(completion_options(settings)['temperature'], 0.7)
            different = pdf_translator({'settings': {**settings, 'temperature': 1.0}})
            try:
                self.assertNotEqual(main.cache.translate_engine_params, different.cache.translate_engine_params,
                                    'temperature changes must not reuse an old PDF translation cache')
            finally:
                different.client.close()
            settings['send_temperature'] = False
            self.assertNotIn('temperature', completion_options(settings))
        finally:
            main.client.close()
            term.client.close()

    def test_invalid_model_request_options_fail_before_clients_are_created(self):
        from providers import model_client, completion_options, pdf_translator

        for bad in ({'temperature': -0.1}, {'temperature': 2.1}, {'temperature': float('nan')},
                    {'temperature': True}, {'request_timeout_seconds': 0}, {'request_timeout_seconds': 1801},
                    {'request_timeout_seconds': True}, {'request_timeout_seconds': '120'}):
            with self.subTest(bad=bad), patch('openai.OpenAI') as client:
                for action in (model_client, pdf_translator):
                    with self.assertRaises(ValueError):
                        action({'settings': bad})
                with self.assertRaises(ValueError):
                    completion_options(bad)
                client.assert_not_called()

    def test_configured_timeout_is_attached_to_actual_http_requests(self):
        import httpx
        from providers import model_client, pdf_translator, completion_options

        observed = []
        def handle(request):
            observed.append(request.extensions['timeout'])
            return httpx.Response(200, json={'id': 'test', 'object': 'chat.completion', 'created': 0,
                'model': 'test', 'choices': [{'index': 0, 'finish_reason': 'stop',
                    'message': {'role': 'assistant', 'content': '译文'}}]})

        settings = {'base_url': 'http://local.test/v1', 'model': 'test', 'lang_in': 'en',
                    'lang_out': 'zh', 'request_timeout_seconds': 120}
        query = {'settings': settings}
        translator = pdf_translator(query)
        try:
            with httpx.Client(transport=httpx.MockTransport(handle)) as transport:
                translator.client = translator.client.with_options(http_client=transport)
                self.assertEqual(translator.do_translate('Hello'), '译文')
            with model_client(query) as client, httpx.Client(transport=httpx.MockTransport(handle)) as transport:
                with client.with_options(http_client=transport) as configured:
                    configured.chat.completions.create(**completion_options(settings), messages=[{'role': 'user', 'content': 'Hello'}])
            self.assertEqual(len(observed), 2)
            for timeout in observed:
                self.assertTrue(all(value == 120 for value in timeout.values()), timeout)
        finally:
            translator.client.close()

    def test_pdf_processing_options_reach_engine_and_formula_matching(self):
        from types import SimpleNamespace
        from babeldoc.format.pdf.document_il.utils.formular_helper import is_formulas_font, is_formulas_start_char

        defaults = pdf_output_options({})
        self.assertIsNone(defaults['formular_font_pattern'])
        self.assertIsNone(defaults['formular_char_pattern'])
        self.assertTrue(defaults['merge_alternating_line_numbers'])
        self.assertFalse(defaults['split_short_lines'])
        self.assertEqual(defaults['short_line_split_factor'], 0.8)
        self.assertEqual(defaults['min_text_length'], 5)
        self.assertTrue(defaults['enable_graphic_element_process'])
        self.assertFalse(defaults['skip_formula_offset_calculation'])
        self.assertEqual(pdf_output_options({'pdf': {'formula_char_pattern': ' @ '}})['formular_char_pattern'], ' @ ')
        choices = {'formula_font_pattern': r'^CustomEquation$', 'formula_char_pattern': r'[@]',
            'split_short_lines': True, 'short_line_split_factor': 0.6, 'disable_rich_text': True,
            'skip_clean': True, 'merge_alternating_line_numbers': False, 'remove_non_formula_lines': True,
            'non_formula_line_iou_threshold': 0.95, 'figure_table_protection_threshold': 0.75,
            'min_text_length': 10, 'enable_graphic_element_process': False, 'skip_formula_offset_calculation': True}
        settings = {'base_url': 'http://127.0.0.1:1/v1', 'model': 'test', 'lang_in': 'en',
                    'lang_out': 'zh', 'auto_glossary': False, 'pdf': choices}
        options = pdf_configuration({'settings': settings})
        try:
            from babeldoc.format.pdf.translation_config import TranslationConfig
            with tempfile.TemporaryDirectory() as directory:
                config = TranslationConfig(**options, input_file=Path(__file__).parent.parent / 'examples/welcome.pdf',
                    lang_in='en', lang_out='zh', doc_layout_model=object(), output_dir=directory,
                    working_dir=Path(directory) / 'work', ocr_mode='off', auto_extract_glossary=False)
                for name in ('split_short_lines', 'short_line_split_factor', 'skip_clean',
                             'merge_alternating_line_numbers', 'remove_non_formula_lines',
                             'non_formula_line_iou_threshold', 'figure_table_protection_threshold',
                             'min_text_length', 'enable_graphic_element_process', 'skip_formula_offset_calculation'):
                    self.assertEqual(getattr(config, name), choices[name], name)
                self.assertTrue(config.disable_rich_text_translate)
                self.assertTrue(is_formulas_font('CustomEquation', config.formular_font_pattern))
                self.assertFalse(is_formulas_font('OrdinaryText', config.formular_font_pattern))
                font_mapper = SimpleNamespace(has_char=lambda _char: True)
                self.assertTrue(is_formulas_start_char('@', font_mapper, config))
        finally:
            options['translator'].client.close()

    def test_invalid_pdf_rules_fail_before_model_clients_are_created(self):
        invalid = ({'formula_font_pattern': '['}, {'formula_char_pattern': '(bad'},
                   {'formula_font_pattern': 'x' * 4097}, {'formula_char_pattern': 123},
                   {'short_line_split_factor': 0}, {'short_line_split_factor': 2.1},
                   {'short_line_split_factor': float('nan')}, {'non_formula_line_iou_threshold': float('inf')},
                   {'non_formula_line_iou_threshold': -0.1}, {'figure_table_protection_threshold': 1.1},
                   {'split_short_lines': 'true'}, {'skip_clean': 1},
                   {'min_text_length': -1}, {'min_text_length': 1001}, {'min_text_length': True},
                   {'min_text_length': 1.5}, {'min_text_length': '5'},
                   {'enable_graphic_element_process': 1}, {'skip_formula_offset_calculation': 'false'})
        with patch('providers.pdf_translator') as translator, patch('providers.load_glossaries') as glossary:
            for options in (*invalid, None, []):
                with self.subTest(options=options), self.assertRaises(ValueError):
                    pdf_configuration({'settings': {'pdf': options}})
            translator.assert_not_called()
            glossary.assert_not_called()

    def test_pdf_output_defaults_and_explicit_choices_use_real_engine_types(self):
        from babeldoc.format.pdf.translation_config import WatermarkOutputMode

        defaults = pdf_output_options({})
        self.assertEqual(defaults['split_strategy'].max_pages_per_part, 30)
        self.assertEqual(defaults['watermark_output_mode'], WatermarkOutputMode.Watermarked)
        self.assertFalse(defaults['use_alternating_pages_dual'])
        self.assertFalse(defaults['only_include_translated_page'])
        self.assertIsNone(defaults['primary_font_family'])
        options = pdf_output_options({'pdf': {'dual_layout': 'alternating', 'translate_first': True,
            'watermark': 'both', 'font': 'sans-serif', 'only_translated_pages': True, 'max_pages_per_part': 0}})
        self.assertTrue(options['use_alternating_pages_dual'])
        self.assertTrue(options['dual_translate_first'])
        self.assertTrue(options['only_include_translated_page'])
        self.assertEqual(options['primary_font_family'], 'sans-serif')
        self.assertEqual(options['watermark_output_mode'], WatermarkOutputMode.Both)
        self.assertIsNone(options['split_strategy'])
        for option in ({'dual_layout': 'unknown'}, {'font': 'unknown'}, {'watermark': 'unknown'},
                       {'max_pages_per_part': -1}, {'max_pages_per_part': True}, {'max_pages_per_part': 1001}):
            with self.subTest(option=option), self.assertRaises(ValueError):
                pdf_output_options({'pdf': option})

    def test_pdf_result_lists_both_watermark_versions_and_deduplicates_aliases(self):
        from types import SimpleNamespace
        from bridge import pdf_result_files

        with tempfile.TemporaryDirectory() as directory:
            paths = [Path(directory) / f'{name}.pdf' for name in ('mono', 'dual', 'clean-mono', 'clean-dual')]
            for path in paths:
                path.write_bytes(b'%PDF-test')
            result = SimpleNamespace(mono_pdf_path=paths[0], dual_pdf_path=paths[1],
                no_watermark_mono_pdf_path=paths[2], no_watermark_dual_pdf_path=paths[3])
            self.assertEqual(pdf_result_files(result), list(map(str, paths)))
            result.no_watermark_mono_pdf_path = paths[0]
            result.no_watermark_dual_pdf_path = paths[1]
            self.assertEqual(pdf_result_files(result), list(map(str, paths[:2])))

    def test_term_key_is_only_inherited_for_the_same_endpoint(self):
        settings = {'base_url': 'https://main.example/v1', 'model': 'main', 'lang_in': 'en',
                    'lang_out': 'zh', 'auto_glossary': True,
                    'term': {'base_url': 'https://term.example/v1', 'model': 'term'}}
        query = {'settings': settings, 'api_key': 'main-only'}
        self.assertEqual(term_model_request(query)['api_key'], '')
        query['term_api_key'] = 'term-only'
        self.assertEqual(term_model_request(query)['api_key'], 'term-only')
        settings['term']['base_url'] = settings['base_url'] + '/'
        query['term_api_key'] = ''
        self.assertEqual(term_model_request(query)['api_key'], 'main-only')
        settings['auto_glossary'] = False
        self.assertIsNone(term_model_request(query))

    def test_csv_filters_target_language_and_reports_invalid_files(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'terms.csv'
            settings = {'lang_out': 'zh', 'glossary_files': [str(path)]}
            path.write_text('source,target,tgt_lng\nbook,书籍,ZH\nbook,livre,fr\nmodel,模型,\n', encoding='utf-8-sig')
            glossary = load_glossaries(settings)[0]
            self.assertEqual([(entry.source, entry.target) for entry in glossary.entries], [('book', '书籍'), ('model', '模型')])
            for text in ('wrong,columns\na,b\n', 'source,target\nbook,\n', 'source,target\n,书籍\n'):
                path.write_text(text, encoding='utf-8')
                with self.subTest(text=text), self.assertRaisesRegex(ValueError, '术语表格式无效'):
                    load_glossaries(settings)
            path.unlink()
            with self.assertRaisesRegex(ValueError, '术语表不存在'):
                load_glossaries(settings)

    def test_pdf_configuration_keeps_main_and_term_options_independent(self):
        settings = {'base_url': 'https://main.example/v1', 'model': 'main', 'lang_in': 'en', 'lang_out': 'zh',
            'auto_glossary': True, 'custom_prompt': 'Technical style', 'ignore_cache': True,
            'term': {'base_url': 'https://term.example/v1', 'model': 'term', 'workers': 2,
                     'json_mode': False, 'send_temperature': False, 'reasoning': 'high'}}
        options = pdf_configuration({'settings': settings, 'api_key': 'main-only', 'term_api_key': 'term-only'})
        main = options['translator']
        term = options['term_extraction_translator']
        try:
            self.assertEqual(main.client.api_key, 'main-only')
            self.assertEqual(term.client.api_key, 'term-only')
            self.assertEqual((main.model, term.model), ('main', 'term'))
            self.assertFalse(term.send_temperature)
            self.assertFalse(term.enable_json_mode_if_requested)
            self.assertEqual(term.extra_body['reasoning'], {'effort': 'high'})
            self.assertIn('Technical style', options['custom_system_prompt'])
            self.assertIn('professional translator', options['custom_system_prompt'])
            self.assertIn('Contextual titles', options['custom_system_prompt'])
            self.assertEqual(options['term_pool_max_workers'], 2)
            self.assertTrue(main.ignore_cache)
            self.assertTrue(term.ignore_cache)
        finally:
            main.client.close()
            term.client.close()
