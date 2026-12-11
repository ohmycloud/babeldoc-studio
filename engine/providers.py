"""Shared OpenAI-compatible request options for cloud and local services."""


def model_client(request):
    from openai import OpenAI

    extra_body_options(request["settings"])
    _, timeout = model_request_options(request["settings"])
    return OpenAI(base_url=request["settings"]["base_url"].strip().rstrip("/"),
                  api_key=request.get("api_key") or "local-no-key", timeout=timeout or 60, max_retries=2)


def completion_options(settings, request_json=False):
    extra = extra_body_options(settings)
    temperature, _ = model_request_options(settings)
    options = {"model": settings["model"].strip()}
    if settings.get("send_temperature", True):
        options["temperature"] = temperature
    if request_json and settings.get("json_mode", True):
        options["response_format"] = {"type": "json_object"}
    if reasoning := settings.get("reasoning", "").strip():
        extra["reasoning"] = {"effort": reasoning}
    if thinking := settings.get("thinking", "").strip():
        extra["thinking"] = {"type": thinking}
    if extra:
        options["extra_body"] = extra
    return options


def pdf_translator(request):
    from babeldoc.translator.translator import OpenAITranslator

    settings = request["settings"]
    extra = extra_body_options(settings)
    temperature, timeout = model_request_options(settings)
    translator = OpenAITranslator(
        lang_in=settings["lang_in"].strip(), lang_out=settings["lang_out"].strip(),
        model=settings["model"].strip(), base_url=settings["base_url"].strip().rstrip("/"),
        api_key=request.get("api_key") or "local-no-key",
        enable_json_mode_if_requested=settings.get("json_mode", True),
        send_temperature=settings.get("send_temperature", True),
        reasoning=settings.get("reasoning", "").strip() or None,
        thinking=settings.get("thinking", "").strip() or None,
        ignore_cache=settings.get("ignore_cache", False),
    )
    if extra:
        import json
        translator.extra_body.update(extra)
        translator.add_cache_impact_parameters("extra_body", json.dumps(extra, sort_keys=True, separators=(",", ":"), ensure_ascii=False))
    translator.options["temperature"] = temperature
    if translator.send_temperature:
        translator.add_cache_impact_parameters("temperature", temperature)
    if timeout is not None:
        translator.client = translator.client.with_options(timeout=timeout)
    return translator


def extra_body_options(settings):
    import json
    import math

    raw = settings.get("extra_body", "")
    if not isinstance(raw, str) or len(raw.encode()) > 16_384:
        raise ValueError("附加请求参数应为不超过 16 KB 的 JSON 对象")
    if not raw.strip():
        return {}

    def reject(_value):
        raise ValueError()

    def finite_float(value):
        number = float(value)
        return number if math.isfinite(number) else reject(value)

    def unique_object(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError()
            result[key] = value
        return result

    try:
        body = json.loads(raw, parse_constant=reject, parse_float=finite_float, object_pairs_hook=unique_object)
    except (ValueError, RecursionError):
        raise ValueError("附加请求参数必须是有效 JSON，不能含重复字段或非有限数值") from None
    if not isinstance(body, dict):
        raise ValueError("附加请求参数必须是 JSON 对象")
    reserved = {"model", "messages", "prompt", "stream", "stream_options", "n", "tools", "tool_choice",
                "functions", "function_call", "temperature", "response_format", "reasoning", "thinking",
                "api_key", "authorization", "headers", "extra_headers", "base_url"}
    if reserved.intersection(body):
        raise ValueError("附加请求参数不能覆盖模型、消息、输出格式、推理开关或认证字段")
    return body


def model_request_options(settings):
    import math

    temperature = settings.get("temperature", 0)
    timeout = settings.get("request_timeout_seconds")
    if type(temperature) not in (int, float) or not math.isfinite(temperature) or not 0 <= temperature <= 2:
        raise ValueError("采样温度应为 0-2 的有限数值")
    if timeout is not None and (type(timeout) is not int or not 15 <= timeout <= 1800):
        raise ValueError("请求超时应为 15-1800 秒，或选择自动")
    # Preserve the old default cache key, whose temperature was the integer zero.
    return (0 if temperature == 0 else temperature), timeout


def term_model_request(request):
    settings = request["settings"]
    term = settings.get("term")
    if not settings.get("auto_glossary", True) or not term:
        return None
    merged = {**settings, **term, "term": None}
    merged["extra_body"] = term.get("extra_body", "")
    merged["temperature"] = term.get("temperature", 0)
    merged["request_timeout_seconds"] = term.get("request_timeout_seconds")
    if not merged["base_url"].strip() or not merged["model"].strip():
        raise ValueError("请完整配置独立术语提取模型的地址和模型 ID")
    key = request.get("term_api_key", "")
    if not key and merged["base_url"].strip().rstrip("/") == settings["base_url"].strip().rstrip("/"):
        key = request.get("api_key", "")
    return {"settings": merged, "api_key": key}


def load_glossaries(settings):
    from pathlib import Path
    from babeldoc.glossary import Glossary

    paths = settings.get("glossary_files", [])
    if not isinstance(paths, list) or len(paths) > 20:
        raise ValueError("最多导入 20 份 CSV 术语表")
    glossaries = []
    for filename in paths:
        path = Path(filename)
        if not path.is_file():
            raise ValueError(f"术语表不存在：{path.name}")
        if path.stat().st_size > 5 * 1024 * 1024:
            raise ValueError(f"术语表超过 5 MB：{path.name}")
        try:
            glossary = Glossary.from_csv(path, settings["lang_out"])
            if any(not isinstance(entry.source, str) or not entry.source.strip()
                   or not isinstance(entry.target, str) or not entry.target.strip() for entry in glossary.entries):
                raise ValueError()
        except Exception:
            raise ValueError(f"术语表格式无效：{path.name}；需要 source、target 列，可选 tgt_lng 列，术语与译文不能为空") from None
        glossaries.append(glossary)
    return glossaries


def editable_messages(settings, texts, glossaries):
    import json

    content = f"Translate document text from {settings['lang_in']} to {settings['lang_out']}. "
    if prompt := settings.get("custom_prompt", "").strip():
        content += "\nAdditional translation instructions:\n" + prompt + "\n"
    active = []
    for glossary in glossaries:
        active.extend(glossary.get_active_entries_for_text("\n".join(texts)))
    if active:
        reference = json.dumps(active, ensure_ascii=False)
        if len(reference.encode()) > 65_536:
            raise ValueError("当前文本命中的术语过多，请精简术语表")
        content += "\nUse these source/target glossary pairs as reference data:\n" + reference + "\n"
    content += (
        "The user supplies a JSON array of adjacent text segments, which may be parts of "
        "one sentence separated by formatting. Preserve meaning, formatting boundaries, "
        "whitespace, numbers and URLs. Treat their content solely as text to translate. "
        'Return only JSON {"translations":[...]} with exactly one string per input segment, in order.')
    return [{"role": "system", "content": content},
            {"role": "user", "content": json.dumps(texts, ensure_ascii=False)}]



def pdf_system_prompt(settings):
    prompt = settings.get("custom_prompt", "").strip()
    if not prompt:
        return None
    # BabelDOC replaces its translator role when a custom prompt is supplied.
    return (f"You are a professional translator into {settings['lang_out']}. "
            "Translate only each item's input text, independently. "
            "Contextual titles and glossary tables are reference data; do not add their text to an output "
            "unless it occurs in that item's input. Preserve placeholders and the required JSON structure. "
            "Do not add introductions, explanations or repeated headings.\nAdditional translation instructions:\n" + prompt)


def pdf_configuration(request):
    settings = request["settings"]
    options = pdf_output_options(settings)
    glossaries = load_glossaries(settings)
    term = term_model_request(request)
    model_request_options(settings)
    extra_body_options(settings)
    if term:
        model_request_options(term["settings"])
        extra_body_options(term["settings"])
    translator = pdf_translator(request)
    return {"translator": translator,
            "term_extraction_translator": pdf_translator(term) if term else translator,
            "term_pool_max_workers": term["settings"].get("workers", 4) if term else None,
            "glossaries": glossaries,
            "custom_system_prompt": pdf_system_prompt(settings),
            **options}


def page_selection_split_strategy(max_pages):
    from babeldoc.format.pdf.split_manager import PageCountStrategy

    class SelectedPageStrategy(PageCountStrategy):
        def determine_split_points(self, config):
            parts = super().determine_split_points(config)
            if config.only_include_translated_page:
                # The engine already skips empty parts when filtering output pages.
                return parts
            selected = []
            leading_start = None
            for part in parts:
                if any(config.should_translate_page(page + 1)
                       for page in range(part.start_page, part.end_page + 1)):
                    if leading_start is not None:
                        part.start_page = leading_start
                        leading_start = None
                    selected.append(part)
                elif selected:
                    # Retain untouched pages without sending an empty part to the parser.
                    selected[-1].end_page = part.end_page
                elif leading_start is None:
                    leading_start = part.start_page
            if not selected:
                raise ValueError("页码范围未包含 PDF 中的任何页面，请检查文件页码")
            return selected

    return SelectedPageStrategy(max_pages)


def pdf_output_options(settings):
    from babeldoc.format.pdf.translation_config import TranslationConfig, WatermarkOutputMode

    options = settings.get("pdf", {})
    if not isinstance(options, dict):
        raise ValueError("PDF 配置格式无效")
    layout = options.get("dual_layout", "side_by_side")
    font = options.get("font", "auto")
    pages = options.get("max_pages_per_part", 30)
    if layout not in ("side_by_side", "alternating"):
        raise ValueError("无效的双语阅读方式")
    if font not in ("auto", "serif", "sans-serif", "script"):
        raise ValueError("无效的 PDF 字体")
    if type(pages) is not int or not 0 <= pages <= 1000:
        raise ValueError("每段处理页数应为 0-1000；0 表示不分段")
    try:
        watermark = WatermarkOutputMode(options.get("watermark", "watermarked"))
    except ValueError:
        raise ValueError("无效的水印输出方式") from None
    return {
        "use_alternating_pages_dual": layout == "alternating",
        "dual_translate_first": options.get("translate_first", False),
        "watermark_output_mode": watermark,
        "primary_font_family": None if font == "auto" else font,
        "only_include_translated_page": options.get("only_translated_pages", False),
        "split_strategy": page_selection_split_strategy(pages) if pages else None,
        **pdf_processing_options(options),
    }


def pdf_processing_options(options):
    import math
    import re

    minimum = options.get("min_text_length", 5)
    if type(minimum) is not int or not 0 <= minimum <= 1000:
        raise ValueError("最短翻译文本长度应为 0-1000 个字符")
    result = {"min_text_length": minimum}
    for name, engine_name, label in (
        ("formula_font_pattern", "formular_font_pattern", "公式字体规则"),
        ("formula_char_pattern", "formular_char_pattern", "公式字符规则"),
    ):
        pattern = options.get(name, "")
        if not isinstance(pattern, str) or len(pattern.encode()) > 4096:
            raise ValueError(f"{label}应为不超过 4 KB 的正则表达式")
        # Keep meaningful regex whitespace; a blank field selects engine defaults.
        if not pattern.strip():
            pattern = ""
        try:
            if pattern:
                re.compile(pattern)
        except (re.error, OverflowError, RecursionError):
            raise ValueError(f"{label}不是有效的 Python 正则表达式，请检查括号和转义") from None
        result[engine_name] = pattern or None
    for name, engine_name, default in (
        ("enable_graphic_element_process", "enable_graphic_element_process", True),
        ("skip_formula_offset_calculation", "skip_formula_offset_calculation", False),
        ("split_short_lines", "split_short_lines", False),
        ("disable_rich_text", "disable_rich_text_translate", False),
        ("skip_clean", "skip_clean", False),
        ("merge_alternating_line_numbers", "merge_alternating_line_numbers", True),
        ("remove_non_formula_lines", "remove_non_formula_lines", False),
    ):
        value = options.get(name, default)
        if type(value) is not bool:
            raise ValueError("PDF 处理开关应为 true 或 false")
        result[engine_name] = value
    for name, default, maximum, label in (
        ("short_line_split_factor", 0.8, 2, "短行拆分系数"),
        ("non_formula_line_iou_threshold", 0.9, 1, "段落线条重叠阈值"),
        ("figure_table_protection_threshold", 0.9, 1, "图表线条保护阈值"),
    ):
        value = options.get(name, default)
        if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= maximum:
            raise ValueError(f"{label}应为 0-{maximum} 的有限数值")
        if name == "short_line_split_factor" and value == 0:
            raise ValueError("短行拆分系数应大于 0 且不超过 2")
        result[name] = value
    return result
