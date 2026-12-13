"""BabelDOC worker. One stdin JSON request; remaining lines are cancellation commands.

Only protocol events reach stdout. Credentials never appear in command arguments
or persisted application settings. A worker owns exactly one document.
"""
import asyncio
import contextlib
import json
import logging
import sys
import threading
from pathlib import Path

if "model_client" not in globals():
    from providers import model_client, completion_options, pdf_translator, load_glossaries, pdf_configuration

PROTOCOL_OUT = sys.stdout


def emit(kind, **payload):
    PROTOCOL_OUT.write(json.dumps({"type": kind, **payload}, ensure_ascii=False) + "\n")
    PROTOCOL_OUT.flush()


def check_engine():
    import babeldoc
    from babeldoc import _rust_il  # noqa: F401
    import pymupdf  # noqa: F401
    import onnxruntime  # noqa: F401
    import lxml.etree  # noqa: F401

    emit("checked", message=f"BabelDOC {babeldoc.__version__} · Python {sys.version.split()[0]}")


def service_models(request):
    import urllib.error
    import urllib.request

    url = request["settings"]["base_url"].strip().rstrip("/") + "/models"
    key = request.get("api_key", "")
    headers = {"Accept": "application/json"}
    if key:
        headers["Authorization"] = "Bearer " + key
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=20) as response:
            payload = response.read(1048577)
        if len(payload) > 1048576:
            raise ValueError("模型列表过大，请手动填写模型名称")
        data = json.loads(payload)
        if not isinstance(data, dict) or not isinstance(data.get("data"), list):
            raise ValueError("服务返回的模型列表格式无效，请手动填写模型名称")
        models = sorted({item["id"] for item in data["data"]
                         if isinstance(item, dict) and isinstance(item.get("id"), str)
                         and item["id"].strip() and len(item["id"]) <= 256})
        if len(models) > 1000:
            raise ValueError("模型数量过多，请手动填写模型名称")
        return models
    except urllib.error.HTTPError as error:
        if error.code in (404, 405):
            raise RuntimeError("服务未提供 /models 接口，无法通过此方式检查连接；可尝试翻译一页") from None
        raise RuntimeError(f"连接检查失败（HTTP {error.code}），请检查 API 地址和密钥") from None
    except urllib.error.URLError:
        raise RuntimeError("无法连接模型服务，请确认服务已启动，并检查 API 地址和端口") from None


def check_connection(request):
    with model_client(request) as client:
        response = client.chat.completions.create(
            **completion_options(request["settings"], request_json=True),
            messages=[{"role": "system", "content":
                       'Translate the input into Simplified Chinese. Return only JSON {"translations":["translation"]}.'},
                      {"role": "user", "content": "Hello, world."}],
        )
    try:
        translations = json.loads(response.choices[0].message.content)["translations"]
        if not isinstance(translations, list) or len(translations) != 1 or not isinstance(translations[0], str) or not translations[0].strip():
            raise ValueError()
    except (ValueError, KeyError, IndexError, TypeError):
        raise ValueError("模型未返回有效的测试译文，请检查模型和接口兼容选项") from None
    emit("checked", message="测试成功，模型已返回有效译文（已发送一次 API 请求）")


def list_models(request):
    emit("models", base_url=request["settings"]["base_url"].strip().rstrip("/"),
         models=service_models(request))


def preview_pdf(request):
    import pymupdf

    output = Path(request["job_output"])
    output.mkdir(parents=True, exist_ok=True)
    with pymupdf.open(request["input"]) as document:
        if document.needs_pass:
            raise ValueError("预览不支持加密 PDF，请使用未加密副本")
        if not document.page_count:
            raise ValueError("PDF 没有页面")
        page_number = max(1, min(int(request.get("page", 1)), document.page_count))
        page = document[page_number - 1]
        scale = min(2, 1400 / max(page.rect.width, page.rect.height, 1))
        image = output / f"page-{page_number}.png"
        page.get_pixmap(matrix=pymupdf.Matrix(scale, scale), alpha=False).save(image)
        emit("preview", image=str(image), pages=document.page_count, page=page_number)


def check_update(request):
    import re
    import urllib.request
    from urllib.parse import urlparse

    url = request["settings"].get("update_url", "").strip()
    parsed = urlparse(url)
    if parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.password:
        raise ValueError("请先填写 HTTPS 更新清单地址")
    with urllib.request.urlopen(url, timeout=20) as response:
        payload = response.read(65537)
    if len(payload) > 65536:
        raise ValueError("更新清单过大")
    manifest = json.loads(payload)
    version = str(manifest.get("version", "")).removeprefix("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("更新清单版本应为 major.minor.patch")
    target = urlparse(manifest.get("url", ""))
    if target.scheme != "https" or not target.hostname or target.username or target.password:
        raise ValueError("更新下载页必须是 HTTPS 地址")
    if tuple(map(int, version.split("."))) > (0, 2, 0):
        emit("update", version=version, url=manifest["url"])
    else:
        emit("checked", message="当前已是最新版本 · 0.2.0")


def translate_editable(request):
    if "translate_archive" not in globals():
        from documents import translate_archive
    else:
        translate_archive = globals()["translate_archive"]
    cancelled = threading.Event()

    def watch_cancel():
        for line in sys.stdin:
            if line.strip() == "cancel":
                cancelled.set()
                return

    threading.Thread(target=watch_cancel, daemon=True).start()
    translate_archive(request, emit, cancelled=cancelled)


def pdf_progress_stage(event):
    """Keep part-local counts distinct from the engine's whole-book percentage."""
    stage = event.get("stage", "正在翻译")
    labels = {"Automatic Term Extraction": "自动提取术语",
              "Translate Paragraphs": "翻译正文",
              "Typesetting": "排版"}
    label = labels.get(stage, stage)
    part, parts = event.get("part_index"), event.get("total_parts")
    if isinstance(part, int) and isinstance(parts, int) and parts > 1:
        label = f"第 {part}/{parts} 段 · {label}"
    current, total = event.get("stage_current", 0), event.get("stage_total", 0)
    if isinstance(current, (int, float)) and isinstance(total, (int, float)) and total > 0:
        label += f"（本阶段 {min(100, max(0, current / total * 100)):.0f}%）"
    return label


async def translate(request):
    from babeldoc.format.pdf.high_level import async_translate, init
    from babeldoc.format.pdf.translation_config import TranslationConfig
    from babeldoc.translator.translator import set_translate_rate_limiter

    settings = request["settings"]
    emit("progress", stage="正在准备翻译引擎与字体资源", progress=0)
    options = pdf_configuration(request)
    set_translate_rate_limiter(settings.get("qps", 2))
    output_dir = Path(request["job_output"])
    output_dir.mkdir(parents=True, exist_ok=True)
    config = TranslationConfig(
        **options,
        input_file=request["input"],
        lang_in=settings["lang_in"].strip(),
        lang_out=settings["lang_out"].strip(),
        doc_layout_model=None,
        output_dir=output_dir,
        working_dir=output_dir / ".working",
        pages=settings["pages"].strip() or None,
        no_mono=settings["output"] == "dual",
        no_dual=settings["output"] == "mono",
        auto_extract_glossary=settings["auto_glossary"],
        save_auto_extracted_glossary=settings["auto_glossary"],
        use_rich_pbar=False,
        pool_max_workers=settings.get("workers", 4),
        qps=settings.get("qps", 2),
        ocr_mode=settings.get("ocr_mode", "auto"),
    )

    import pymupdf
    with pymupdf.open(request["input"]) as document:
        if not any(config.should_translate_page(page + 1) for page in range(document.page_count)):
            raise ValueError(f"页码范围未包含任何页面；PDF 共 {document.page_count} 页，请按文件页面顺序填写页码")
    init()

    def watch_cancel():
        for line in sys.stdin:
            if line.strip() == "cancel":
                config.cancel_translation()
                return

    threading.Thread(target=watch_cancel, daemon=True).start()
    async for event in async_translate(config):
        kind = event.get("type")
        if kind in ("progress_start", "progress_update", "progress_end"):
            emit("progress", stage=pdf_progress_stage(event),
                 progress=event.get("overall_progress"),
                 current=event.get("stage_current", 0), total=event.get("stage_total", 0))
        elif kind == "error":
            raise RuntimeError(str(event.get("error", "翻译失败")))
        elif kind == "finish":
            result = event["translate_result"]
            files = pdf_result_files(result)
            if not any(Path(path).suffix.lower() == ".pdf" for path in files):
                raise RuntimeError("引擎结束但未生成 PDF，请检查页码和输入文档")
            emit("result", files=files, message=f"翻译完成 · {result.total_seconds:.1f} 秒")
            return
    raise RuntimeError("引擎未返回完成结果")


def pdf_result_files(result):
    # No-watermark-only results alias the ordinary paths; expose each file once.
    files = []
    for name in ("mono_pdf_path", "dual_pdf_path", "no_watermark_mono_pdf_path",
                 "no_watermark_dual_pdf_path", "auto_extracted_glossary_path"):
        path = getattr(result, name, None)
        if path and Path(path).is_file() and str(path) not in files:
            files.append(str(path))
    return files


def main():
    logging.basicConfig(level=logging.WARNING, stream=sys.stderr)
    request = {}
    try:
        request = json.loads(sys.stdin.readline())
        with contextlib.redirect_stdout(sys.stderr):
            if request["action"] == "translate":
                source = Path(request["input"])
                if not source.is_file():
                    raise ValueError("所选文档不存在，或不是普通文件")
                with source.open("rb") as stream:
                    signature = stream.read(4)
                expected = b"%PDF" if source.suffix.lower() == ".pdf" else b"PK\x03\x04"
                if signature != expected:
                    raise ValueError("文档格式或文件头无效，请选择有效的 PDF、DOCX 或 EPUB")
            if request["action"] == "check":
                check_engine()
            elif request["action"] == "glossary":
                glossaries = load_glossaries(request["settings"])
                emit("checked", message=f"已载入 {len(glossaries)} 个术语表，共 {sum(len(g.entries) for g in glossaries)} 条适用于目标语言的术语")
            elif request["action"] == "connection":
                check_connection(request)
            elif request["action"] == "models":
                list_models(request)
            elif request["action"] == "preview":
                preview_pdf(request)
            elif request["action"] == "update":
                check_update(request)
            elif request["action"] == "translate" and Path(request["input"]).suffix.lower() in (".docx", ".epub"):
                translate_editable(request)
            elif request["action"] == "translate":
                asyncio.run(translate(request))
            else:
                raise ValueError("未知的引擎操作")
    except BaseException as error:
        # Never include provider response bodies, which may contain document text.
        message = str(error) or type(error).__name__
        if type(error).__module__.startswith("openai"):
            status = getattr(error, "status_code", None)
            message = f"模型服务请求失败（HTTP {status}），请检查地址、密钥、模型和额度" if status else "模型服务请求超时或连接失败，请检查地址和网络后重试"
        for key in (request.get("api_key", ""), request.get("term_api_key", "")):
            if key:
                message = message.replace(key, "[redacted]")
        emit("error", message=message[:1500])
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
