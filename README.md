# BabelDOC Studio 0.2

使用 **nsh + Rust** 构建的中文文档翻译应用，包含桌面工作空间及 iOS、Android、Web、Linux 共享客户端。macOS 使用 AppKit，无 Tauri、WebView 或 Node 前端运行时。PDF 使用 BabelDOC 0.8.1 引擎；DOCX / EPUB 使用独立的容器文本翻译链路。

升级到 [nsh 最新正式版 0.9.0](https://github.com/longbridge/nsh/releases/tag/v0.9.0)，所有 nsh crate 由 Cargo.lock 锁定到同一版本。当前安装包为 0.2.0 build 18。多端运行方式与功能范围见 [平台说明](docs/platforms.md)。

## 直接使用

本机已生成 `dist/build-18/BabelDOC Studio.app` 和 `dist/build-18/BabelDOC-Studio-0.2.0.dmg`，适用于 **macOS Apple Silicon**。DMG 内可将应用拖入 Applications。

打包版本包含独立 Python 3.12 和全部 Python 依赖，不需要本机安装 Python、uv 或保留源码目录。首次 PDF 翻译仍可能下载布局模型和字体资源。当前使用本地 ad-hoc 签名，尚未使用 Apple Developer ID 签名和公证，不能视为已经公开发行的安装包。

1. 打开「模型与引擎」，从「服务提供商」选择云端 API 服务商或本地模型，填写对应 API Key 和模型 ID。选择「使用内置引擎」并「检查引擎」。
2. 使用「读取模型列表」选择模型，或手动填写模型 ID。「发送测试翻译」会实际发送一句示例文本，可能消耗少量 API 额度。
3. 返回「翻译文档」，选择或拖入 PDF、DOCX、EPUB，可一次多选。
4. 点击「开始翻译」将所选文档加入队列并开始；或点击「加入队列」，在「批量队列」中继续。
5. 结果可以系统打开；PDF 支持应用内预览、翻页和缩放。`examples/welcome.pdf` 可用于单页验证。

API 密钥仅保留在当前会话，通过 stdin 传递，不写入设置、历史或命令参数。重启应用后需要重新填写。文档在本机解析，翻译文本会发送到你配置的服务。

### 选择云端或本地 Provider

统一选择器包含 OpenAI、DeepSeek、百炼、硅基流动、OpenRouter、Gemini、Ollama、自定义兼容服务。云端使用开发者 API Key；Gemini 通过官方 OpenAI 兼容接口。预设会填写地址，不自动发送请求，模型 ID 从服务读取或手动输入。百炼预设为北京公共地址，其他地域/专属空间应填写自己的 Base URL。

所有下拉列表从选择框下方向下展开；靠近窗口底部时会留出空间并限制列表高度，长列表内部滚动。正文与术语服务商选择器使用简洁名称和前置品牌图标，图标内嵌于应用，无需联网。来源及许可证见 `assets/providers/README.md`。

本地 Ollama 先启动服务、下载模型，再选择「Ollama」，点击「读取模型列表」。本地默认 QPS / 并发均为 1；通常不需要密钥。新增模型后重新读取列表即可。已有手动模型选择不会被刷新覆盖，旧服务的异步响应也不会覆盖新地址。

### 本地千问 Qwen4（LookAtMyQuant）

已接入 [Qwen4-35B-A3B-LookAtMyQuant-14.7GB](https://huggingface.co/shinmegamiboson/Qwen4-35B-A3B-LookAtMyQuant-14.7GB)。该量化格式使用独立安装的 [LookAtMyQuant / lamq](https://github.com/ShinMegamiBoson/lookatmyquant)，模型和运行时不捆绑在安装包中。本机已有完整缓存及 lamq，无需重新下载。

1. 在「模型与引擎 → 服务提供商」选择「千问（本地）」。
2. 点击「打开千问启动脚本」，终端看到 `loaded` 和 `serving` 后读取模型列表或发送测试翻译。关闭终端或 Ctrl+C 停止服务。
3. 预设地址 `http://127.0.0.1:8088/v1`，模型 `qwen4-35b-a3b-lamq`，无需密钥；QPS / 并发为 1。正文和独立术语模型均可选择该预设。
4. 附加 JSON 参数默认 `{"reasoning_effort":"none","max_tokens":2048}`，关闭思考用于翻译。可修改输出上限；启动脚本上下文为 8192 tokens，需为输入和输出都预留空间。

启动脚本 `scripts/start-qwen.command` 优先使用 `BABELDOC_QWEN_MODEL` 指定目录，否则读取 Hugging Face 缓存的 main revision；支持 `HF_HUB_CACHE` / `HF_HOME` 和 `LAMQ_BIN`。仅使用本地文件，启用 `HF_HUB_OFFLINE=1`。默认只监听本机回环地址，不改变已有 Ollama 或百炼预设。手动调整端口后，在 API 地址中填写对应地址。

2026-12-11 已用本机缓存和安装包内 Python 实测：Word 12.21 秒，EPUB 10.20 秒，PDF 单语 / 双语共 195.22 秒。内容与结构检查通过；PDF 长提示词明显较慢。本次 PDF 导入 CSV 术语、关闭自动提取；尚未验证整本书。译文与记录见 [千问验证报告](output/pdf/qwen-2026-12-11/index.html)。

复现实测（复用同一套 Word / EPUB / PDF 内容、结构与原件检查）：

```sh
BABELDOC_RUN_LOCAL=1 \
BABELDOC_LOCAL_BASE_URL=http://127.0.0.1:8088/v1 \
BABELDOC_LOCAL_MODEL=qwen4-35b-a3b-lamq \
BABELDOC_LOCAL_EXTRA_BODY='{"reasoning_effort":"none","max_tokens":2048}' \
engine/.venv/bin/python -B -m unittest discover -s engine -p test_ollama.py -v
```

密钥按完整服务地址在会话内隔离，切换服务不会误用其他服务的密钥，队列也按各任务的地址取密钥。重启后云端预设任务缺少密钥时暂停，填写后继续。密钥始终不落盘。

PDF、Word、EPUB 共用 JSON 模式、是否发送温度参数、reasoning 和 thinking 设置。不是每个模型都支持所有字段，应根据服务文档调整。当前尚未与 Python 版完整对齐，逐项状态和验证限制见 [Python 功能差异](docs/python-parity.md)。

「模型接口兼容选项」支持选择温度 0 / 0.1 / 0.2 / 0.5 / 0.7 / 1 / 1.5 / 2，翻译推荐 0；不支持温度的模型可关闭「发送温度参数」。PDF 缓存会区分温度，避免修改温度后复用旧译文。独立术语模型可分别设置温度与请求超时；首次启用时复制正文配置，已有术语配置使用自身值。

附加请求参数支持最多 16 KB 的 JSON 对象，例如 `{"seed":42,"top_p":0.9}`。参数发送到 Chat Completions 请求体，适用于 PDF、Word、EPUB 和测试翻译；正文 / 独立术语模型分别配置，首次启用术语模型时复制正文值。切换预设服务商时清空附加参数，已有队列仍保留入队快照。PDF 翻译缓存会区分附加参数，键顺序和空白不同不影响同一配置的缓存。

该字段不能覆盖模型、消息、流式模式、工具调用、温度、输出格式、现有推理开关或认证字段；无效 JSON、重复字段、非有限数值在发送请求前拒绝。内容会保存到设置、队列和历史，请勿填写密钥。参数是否受支持及其取值由服务商决定；仍未提供自定义请求头。Ollama 的兼容字段见[官方文档](https://docs.ollama.com/api/openai-compatibility)。

请求超时可选自动或 30 / 60 / 120 / 300 / 600 / 1200 / 1800 秒。自动保持原行为：PDF 请求 600 秒，Word / EPUB 与测试翻译请求 60 秒。该设置是网络操作超时，不是整份文档的总时长；自动重试可能延长总等待。测试翻译的外层等待上限随配置调整，设置页可直接「取消当前操作」。模型列表、PDF 预览与更新检查保持各自的独立超时。

2026-12-03 已使用本机 `gemma3:12b` 和安装包内 Python 实测英译中：PDF 单语 / 双语约 44.56 秒（同一次任务），Word 10.38 秒，EPUB 9.41 秒。核对指定术语、数字、日期、否定句、原件和容器资源；PDF 另核对公式与页面显示，并修复补充提示词导致上下文标题重复输出的问题。验证记录、译文和渲染图见 [本机验证报告](output/pdf/ollama-2026-12-03/index.html)。短样例通过不代表复杂文档的最终翻译质量和排版已验证。

## PDF 排版与输出

翻译页点击「展开排版选项」，可选择双语并排或交替页、原文或译文在前、译文字体族，以及长文档每段处理页数。不分段对应关闭分段策略；默认每段 30 页，全部处理后自动合并成最终 PDF。

页码支持 `1-5,8,12-`，其中 `12-` 表示从第 12 页到结尾，`-10` 表示前 10 页。默认保留未选页原文；开启「仅导出页码范围内的页面」后，只保留选定页面。这里的「已选页」不表示模型翻译一定成功。

译文字体使用 BabelDOC 内置字体族与目标语言回退。旧设置保持原有默认行为，排版选项随任务入队保存；上述选项不作用于 Word / EPUB。

BabelDOC 自 0.7 起不再添加水印；旧 `WatermarkOutputMode` 只影响输出名称和份数，内容不变，因此界面不提供水印开关。桥接层可接收全部兼容输出并去重。参见 [上游 0.7 发布说明](https://github.com/funstory-ai/BabelDOC/blob/main/docs/release-notes/v0.7.0.md)。

### 公式、段落与兼容处理

点击「PDF 公式与段落 → 展开处理选项」，可设置：

- 公式字体、字符的 Python 正则规则。留空使用引擎默认行为；每条最多 4 KB，翻译前检查语法。字体规则定制公式字体匹配，字符规则补充公式起始字符；匹配为公式的内容由引擎保留处理。
- 最短翻译文本长度：界面提供 0 / 1 / 3 / 5 / 10 / 20 / 50 个字符，默认 5；短于阈值的文本段保留原文。0 不按长度跳过，但仍受引擎其他筛选规则限制。
- 跳过公式位置偏移计算，默认关闭；遇到公式位置异常时可尝试开启。
- 解析阶段的图形元素处理，默认开启；可在复杂 PDF 的兼容性排查中关闭，不等同于识别或翻译图片文字。
- 短行拆分及系数，阈值为当前页行长中位数乘系数；默认关闭，系数 0.8。拆分可能造成段落碎片，建议先用少量页面试译。
- 合并交替行号布局，默认开启。
- 清理段落区域的非公式线条，并配置段落重叠、图表保护阈值。默认关闭，阈值均为 0.9；不启用额外的表格文字识别。
- 分别关闭富文本翻译、跳过 PDF 清理，用于尝试解决特殊文档的兼容问题。默认均关闭；OCR 兼容模式可能覆盖富文本开关。

这些选项仅作用于 PDF，随队列配置保存。既有设置、历史和等待任务缺少新字段时使用原有引擎默认值。

## 术语表与翻译要求

翻译页新增「术语表与翻译要求」：导入一份或多份 CSV 后，可点击「检查术语表」验证格式和适用于当前目标语言的条目数。CSV 必须有 `source,target` 列，可选 `tgt_lng` 列；目标语言不符的条目会过滤。最多 20 份、每份 5 MB。示例见 `examples/glossary.csv`。

PDF 将导入文件交给 BabelDOC；Word / EPUB 将当前文本命中的术语作为模型参考，不进行可能破坏句子或样式的事后字符串替换。「补充翻译提示词」适用于三种格式；PDF 会保留基础翻译角色并追加用户要求，明确上下文标题和术语表只供参考；Word / EPUB 同时保留 JSON 和分段输出约束。「忽略 PDF 翻译缓存」用于需要重新生成 PDF 译文的情况，Word / EPUB 当前没有翻译缓存。

在「模型与引擎 → PDF 术语提取模型」开启独立配置，可以选择另一服务商、模型、密钥、JSON / 温度 / 推理参数和提取并发。默认关闭，跟随正文模型；独立配置仅对开启自动提取术语的 PDF 生效，请求速率仍受全局 QPS 限制。

术语密钥与正文密钥分别在会话内按地址保留。术语密钥留空时仅在两个 Base URL 相同的情况下沿用正文密钥；不同地址必须单独填写所需密钥。队列缺少预设云端术语服务的密钥时保留任务并暂停；等待任务使用入队时保存的配置。术语表保存文件路径，执行任务时读取文件内容。

## 功能与行为

- **批量队列**：按顺序处理，多选去重，每个任务保存入队时的设置。支持暂停、继续、移除、清空等待任务和从历史重试。后续修改模型、语言等设置不会改变已有任务。
- **失败与取消**：失败会记录原因并继续下一份；取消当前任务会暂停队列。关闭窗口会终止引擎进程组。重启后等待队列保持暂停，进行中的任务标为中断，可以重新入队。
- **PDF**：单语 / 双语输出、页码范围、术语表提取、OCR 自动 / 强制 / 关闭兼容模式、请求速率和并发配置。
- **PDF 预览**：独立后台进程在本机按页渲染，不调用模型。来源与结果均可预览。无法读取或尚未下载到本机的文件会超时提示，可用文件选择器重新选择。
- **Word / EPUB**：输出同格式译文，保留 ZIP 资源、图片、XML 命名空间和文本样式边界，验证模型返回的文本段数后才写入结果，原文件保持不变。EPUB 仅翻译 spine 中的 XHTML 正文，保留代码、数学及 SVG 内容。PDF 专用的页码、自动术语提取、OCR、双语选项不作用于这些格式。
- **历史与设置**：最近 30 个已执行任务、输出文件夹与重试。系统浅色 / 深色主题，窄窗口导航。
- **更新检查**：可配置 HTTPS 更新清单，手动检查或启动时自动检查，发现新版本后打开下载页。尚未部署实际更新源，也不自动替换已安装应用。

Word / EPUB 需要支持 JSON 输出的模型。译文长度可能改变 Word 的分页；复杂域、目录、修订、嵌入对象及多种字体的实际显示仍需在 Word / 阅读器中复核。暂不支持旧 `.doc`、带签名或加密资源的文档，以及 DOCX / EPUB 内嵌预览。OCR 复用 BabelDOC 的兼容处理，不保证所有扫描件都能识别。

## 开发启动

需要 Rust 1.97+、Xcode Command Line Tools 和 [uv](https://docs.astral.sh/uv/)。

```sh
cd /Users/ohmycloud/opt/rust/rust-ui/babeldoc-studio
./scripts/setup-engine.sh
cargo run
```

全局旧版 nsh CLI 不参与构建。开发模式默认使用 `engine/.venv`；打包模式优先使用 app 内的 Python。已有的默认开发虚拟环境设置会迁移到内置引擎，自定义 Python 路径会保留。

## 架构

```text
nsh / Rust 原生窗口
  screens + ui     翻译、队列、历史、设置、PDF 预览
  state            响应式状态、队列调度、任务生命周期
  model            配置与输入验证
  persistence      配置、历史、等待队列；不含密钥
  worker           后台线程、独立子进程组、取消、NDJSON 事件
        │ stdin JSON 请求 / stdout JSON 事件
        ▼
  engine/bridge.py
    PDF       → BabelDOC：解析、布局、翻译、排版、输出
    DOCX/EPUB → documents.py：提取文本、模型翻译、校验、原子写入
    Preview   → PyMuPDF：按页渲染 PNG
    Update    → HTTPS 更新清单
        ▼
  用户配置的 OpenAI 兼容模型服务
```

Python 桥接脚本编译进 Rust 二进制，不依赖外部脚本路径。PDF 内容读取与校验在子进程进行，避免云盘或损坏文件阻塞界面。预览和翻译使用独立工作进程。

系统配置目录下的 `babeldoc-studio/state.json` 保存设置、历史和等待队列。每个任务在输出目录创建 `translation-<任务 ID>`，避免覆盖。PDF `.working` 为引擎工作目录。任务配置不保存 API 密钥；继续队列时使用该任务服务地址对应的会话密钥。

## 构建 macOS 安装镜像

```sh
./scripts/build-app.sh --bundle-engine --dmg
# 可分发构建建议使用优化版：
./scripts/build-app.sh --release --dmg
```

脚本复制可重定位的 Python 解释器与依赖，验证引擎导入，附带依赖版本、锁文件与可发现的许可证文件，进行 ad-hoc 签名并生成 DMG。布局模型和字体由 BabelDOC 在用户缓存目录维护，不打进安装包。

Windows / Linux 的 nsh 原生后端依赖已声明，但尚未在相应系统构建或制作安装包。

## 应用图标

图标采用用户提供的猫咪 SVG，保留原有轮廓，搭配暖橘色与奶油白底板。原件、透明上色版与应用矢量源文件保存在 `assets/icon/`。

`./scripts/build-icon.sh` 使用 `rsvg-convert`（`brew install librsvg`）直接从 SVG 渲染 1024px PNG、16–1024px 图标集，再使用 macOS 自带的 `iconutil` 导出原生 ICNS。打包脚本会自动生成并接入应用资源与 `Info.plist`，`nsh.json` 也已配置对应 PNG。

## 更新清单

在你自己的 HTTPS 服务发布以下 JSON，再在应用设置中填写其地址：

```json
{
  "version": "0.3.0",
  "url": "https://your-domain/releases/0.3.0"
}
```

版本使用 `major.minor.patch`；下载页必须是 HTTPS。默认不检查更新，不连接任何预设第三方更新服务。上线更新仍需要实际的发行地址与产物；无感安装更新还需实现签名校验及替换流程，并配置开发者签名公证。

## 验证

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo doc --no-deps
engine/.venv/bin/python -m unittest discover -s engine -p 'test_*.py' -v
# 使用本地模拟模型，运行真实 PDF 全流程：
BABELDOC_RUN_PDF_SMOKE=1 engine/.venv/bin/python -m unittest discover -s engine -p 'test_*.py' -v
# 使用本机 Ollama 的真实模型验证模型发现、PDF、Word 与 EPUB：
BABELDOC_RUN_OLLAMA=1 engine/.venv/bin/python -m unittest discover -s engine -p test_ollama.py -v
# 可用 BABELDOC_OLLAMA_MODEL 更换模型，默认为 gemma3:12b。
```

Rust 测试包括进程取消 / 窗口销毁、错误脱敏、非零退出、页面交互、队列配置快照与失败后继续。Python 测试包括真实依赖加载、连接验证、PDF 渲染、版本比较、DOCX / EPUB 资源保留、模型异常保护和取消，以及通过本地 HTTP 模型服务的 DOCX 与完整 PDF 翻译流程。PDF 测试会实际执行布局识别、翻译回调、排版与单语 / 双语 PDF 输出，并核对输出文本；中间渲染保存在 `tmp/`。这些测试不会调用外部付费模型，不能替代真实模型翻译质量验证。

Ollama 测试默认跳过，仅在设置 `BABELDOC_RUN_OLLAMA=1` 时请求本机 `127.0.0.1:11434`。它使用应用同样的内嵌桥接脚本，保留测试输入、译文和 JSON 验证记录在 `tmp/ollama-live-*`；验证模型列表、指定术语、数字、日期、否定句、源文件哈希、样式标记、图片与代码资源，以及 PDF 单语 / 双语输出和公式文本。真实模型测试会消耗本机算力，最长可等待每份文档 10 分钟。普通测试还覆盖配置兼容、术语表语言过滤与错误输入、正文和术语密钥隔离、脱敏、模型发现及旧地址响应隔离。完整 PDF 模拟测试实际调用不同 URL / 模型 / 密钥的两个服务，核对补充提示词、导入术语、自动术语表和单语 / 双语输出；Word / EPUB 验证提示词和命中术语被写入模型请求。

参考：[nsh](https://github.com/longbridge/nsh)、[BabelDOC](https://github.com/funstory-ai/BabelDOC)、[PDFMathTranslate-next](https://github.com/PDFMathTranslate-next/PDFMathTranslate-next)。

### 部分页码翻译出现 total_pages > 0（build 16 已修复）

BabelDOC 0.8.1 在分段翻译且保留未选页时，会把不含选中页的分段送入解析器，导致空页面断言。应用现在将这些未翻译区域并入相邻的有效分段，保留全书页序及未选页原文，每个分段都至少含一个选中页。包含未选页的物理分段可能大于设置页数；实际参与翻译的页仍受原分段范围限制。仅导出所选页的模式继续使用引擎自身的跳过逻辑；整个范围越界时显示 PDF 总页数和可理解的错误。

已用 Production_Rust_mini_eBook.pdf（137 页）、本地千问和原配置验证第 2–5 页，生成单语与双语全书。单语版文本变化页恰好为 2、3、4、5，其余页文本与原文一致。本次复用了先前任务的翻译缓存，耗时不能代表首次翻译速度。目录页仍存在换行和文字拥挤，尚需排版优化。


### 自动术语提取与本地模型资源

build 17 将自动术语提取显示为中文，并区分整本进度、分段编号、本阶段百分比和段落计数。`352/473` 是当前分段的段落计数，不是模型请求数；引擎按页合并短段落后请求模型。整本进度是阶段加权值，不是剩余时间估计。

本地 Qwen4 35B 14.7 GB 模型由独立的 Python 3.14 / lamq 服务加载，权重和推理缓存占用的内存与 PDF Python 3.12 进程分开。减少 PDF 分段页数或关闭术语提取不会卸载模型权重。长书可取消“自动提取术语”以省去额外推理，导入的 CSV 术语仍有效；也可配置较小的独立术语模型。额外加载另一个本地模型可能增加总内存，需按设备容量选择。配置变化仅用于下一次任务，不影响正在执行的任务。

为保留正在运行的安装包，可用 `BABELDOC_DIST_DIR="$PWD/dist/build-17" ./scripts/build-app.sh --release --dmg` 输出到另一个目录。当前任务结束后再退出旧应用并打开新版。


多端入口和服务部署见 [多端构建与运行](docs/platforms.md)。
