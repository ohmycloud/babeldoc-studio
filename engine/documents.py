"""Translate editable DOCX/EPUB text while preserving their archive resources."""
import json
import posixpath
import re
import threading
import time
from pathlib import Path
from urllib.parse import unquote
from zipfile import ZipFile


def document_parts(archive, kind):
    from lxml import etree

    names = archive.namelist()
    if len(names) != len(set(names)):
        raise ValueError("文档包含重复资源，无法安全写入")
    if len(names) > 10000 or sum(item.file_size for item in archive.infolist()) > 256 * 1024 * 1024:
        raise ValueError("文档解压后过大，请拆分文档后重试")
    if any(item.flag_bits & 1 for item in archive.infolist()):
        raise ValueError("不支持加密文档")
    if any(name.startswith("_xmlsignatures/") for name in names) or any(name in names for name in ("META-INF/encryption.xml", "META-INF/signatures.xml")):
        raise ValueError("不支持带数字签名或 DRM/加密资源的文档，请使用未加密副本")
    if kind == "docx":
        if "word/document.xml" not in names:
            raise ValueError("DOCX 缺少正文")
        return [name for name in names if re.fullmatch(
            r"word/(document|header\d+|footer\d+|footnotes|endnotes)\.xml", name)]
    parser = etree.XMLParser(resolve_entities=False, no_network=True)
    container = etree.fromstring(archive.read("META-INF/container.xml"), parser)
    roots = container.xpath("//*[local-name()='rootfile']/@full-path")
    if not roots:
        raise ValueError("EPUB 缺少内容清单")
    opf_path = roots[0]
    opf = etree.fromstring(archive.read(opf_path), parser)
    manifest = {item.get("id"): item for item in opf.xpath("//*[local-name()='manifest']/*")}
    parts = []
    for item in opf.xpath("//*[local-name()='spine']/*"):
        entry = manifest.get(item.get("idref"))
        if entry is not None and entry.get("media-type") == "application/xhtml+xml":
            name = posixpath.normpath(posixpath.join(posixpath.dirname(opf_path), unquote(entry.get("href", ""))))
            if name not in names:
                raise ValueError("EPUB 章节资源不存在")
            if name not in parts:
                parts.append(name)
    if not parts:
        raise ValueError("EPUB 没有可翻译的 XHTML 章节")
    return parts


def text_slots(root, kind):
    from lxml import etree

    if kind == "docx":
        return [(node, "text") for node in root.iter("{http://schemas.openxmlformats.org/wordprocessingml/2006/main}t")
                if node.text and node.text.strip()]
    slots = []
    excluded = {"script", "style", "code", "pre", "math", "svg"}
    for node in root.iter():
        if not isinstance(node.tag, str):
            continue
        lineage = [node, *node.iterancestors()]
        in_body = any(etree.QName(parent).localname == "body" for parent in lineage)
        if not in_body:
            continue
        if node.text and node.text.strip() and not any(etree.QName(p).localname in excluded for p in lineage):
            slots.append((node, "text"))
        if node.tail and node.tail.strip() and not any(etree.QName(p).localname in excluded for p in lineage[1:]):
            slots.append((node, "tail"))
    return slots


def translate_archive(request, emit, translate_batch=None, cancelled=None):
    """Write a new archive only after every model response has been validated."""
    from lxml import etree

    settings = request["settings"]
    cancelled = cancelled or threading.Event()
    source = Path(request["input"])
    kind = source.suffix.lower()[1:]
    output = Path(request["job_output"])
    output.mkdir(parents=True, exist_ok=True)
    destination = output / (source.stem + ".translated." + kind)
    temporary = destination.with_suffix(destination.suffix + ".partial")
    if source.resolve() in (destination.resolve(), temporary.resolve()):
        raise ValueError("输出位置不能覆盖源文档")
    client = None
    if translate_batch is None:
        if "model_client" in globals():
            glossaries = globals()["load_glossaries"](settings)
            client = globals()["model_client"](request)
            options = globals()["completion_options"](settings, request_json=True)
            messages = globals()["editable_messages"]
        else:
            from providers import model_client, completion_options, load_glossaries, editable_messages
            glossaries = load_glossaries(settings)
            client = model_client(request)
            options = completion_options(settings, request_json=True)
            messages = editable_messages

        def translate_batch(texts):
            response = client.chat.completions.create(
                **options,
                messages=messages(settings, texts, glossaries),
            )
            try:
                return json.loads(response.choices[0].message.content)["translations"]
            except (ValueError, KeyError, TypeError, IndexError):
                raise ValueError("模型返回了无效的文档翻译结果，请选择支持 JSON 输出的模型") from None

    started = time.monotonic()
    try:
        with ZipFile(source) as archive:
            parts = document_parts(archive, kind)
            changed = {}
            completed = 0
            for index, name in enumerate(parts):
                if cancelled.is_set():
                    emit("cancelled")
                    return
                root = etree.fromstring(archive.read(name), etree.XMLParser(resolve_entities=False, no_network=True))
                slots = text_slots(root, kind)
                pieces = []
                for node, attribute in slots:
                    text = getattr(node, attribute)
                    # Bound requests even when an entire chapter is a single XML text node.
                    chunks = [text[at:at + 2500] for at in range(0, len(text), 2500)]
                    pieces.extend((node, attribute, chunk) for chunk in chunks)
                values = {}
                cursor = 0
                while cursor < len(pieces):
                    if cancelled.is_set():
                        emit("cancelled")
                        return
                    batch = []
                    size = 0
                    while cursor < len(pieces) and len(batch) < 40:
                        piece = pieces[cursor]
                        if batch and size + len(piece[2]) > 5000:
                            break
                        batch.append(piece)
                        size += len(piece[2])
                        cursor += 1
                    translated = translate_batch([piece[2] for piece in batch])
                    if not isinstance(translated, list) or len(translated) != len(batch) or not all(isinstance(t, str) and t.strip() for t in translated):
                        raise ValueError("模型改变了文本段落数量或返回空文本，已停止写入以保护文档结构")
                    for (node, attribute, original), replacement in zip(batch, translated):
                        leading = original[:len(original) - len(original.lstrip())]
                        trailing = original[len(original.rstrip()):]
                        values.setdefault((node, attribute), []).append(leading + replacement.strip() + trailing)
                    completed += len(batch)
                    emit("progress", stage=f"正在翻译章节 {index + 1}/{len(parts)} · 文本段 {completed}",
                         progress=95 * (index + cursor / max(1, len(pieces))) / len(parts))
                    if cancelled.wait(1 / max(1, settings.get("qps", 2))):
                        emit("cancelled")
                        return
                for (node, attribute), fragments in values.items():
                    setattr(node, attribute, "".join(fragments))
                changed[name] = etree.tostring(root, encoding="utf-8", xml_declaration=True)
            if completed == 0:
                raise ValueError("文档中没有可翻译的文本")
            if cancelled.is_set():
                emit("cancelled")
                return
            with ZipFile(temporary, "w") as target:
                for item in archive.infolist():
                    target.writestr(item, changed[item.filename] if item.filename in changed else archive.read(item))
        if cancelled.is_set():
            emit("cancelled")
            return
        temporary.replace(destination)
        emit("result", files=[str(destination)], message=f"翻译完成 · {time.monotonic() - started:.1f} 秒")
    finally:
        temporary.unlink(missing_ok=True)
        if client is not None:
            client.close()
