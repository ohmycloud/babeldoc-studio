# Python 版功能核对

核对日期：2026-12-11。桌面应用 0.2.0 build 16；PDF 引擎 BabelDOC 0.8.1；nsh 主分支 `de5c273`。

**当前是 Python 引擎的部分功能界面，还没有与 BabelDOC CLI 或 PDFMathTranslate-next 完整对齐。**

## 两个基准的区别

- BabelDOC 核心通过 `OpenAITranslator` 连接 OpenAI 兼容模型服务。Base URL、模型 ID、API Key 决定使用哪家服务，并不限制为 OpenAI 或 Ollama。
- PDFMathTranslate-next 在 BabelDOC 上增加服务适配、配置和 Web UI；它的 `translate_engine_model.py` 中还包含 DeepL、Google、Bing、Azure、腾讯翻译、Dify、AnythingLLM 等。不能因为接入 BabelDOC 就声称拥有这些服务适配。
- 本应用使用 nsh 原生桌面 UI，通过独立 Python 子进程调用 BabelDOC。DOCX / EPUB 是应用独立实现的文本容器翻译流程，不属于 BabelDOC PDF 引擎能力。

## Provider 支持

统一选择器提供下列预设；全部使用同一条 OpenAI Chat Completions 兼容调用路径。云端填写开发者 API Key，不使用聊天产品订阅账号登录。

| 选项 | 默认 Base URL | 方式 |
| --- | --- | --- |
| OpenAI | `https://api.openai.com/v1` | API Key |
| DeepSeek | `https://api.deepseek.com` | API Key |
| 阿里云百炼 | `https://dashscope.aliyuncs.com/compatible-mode/v1` | API Key，北京公共地址；其他地域/空间修改 URL |
| 硅基流动 | `https://api.siliconflow.cn/v1` | API Key |
| OpenRouter | `https://openrouter.ai/api/v1` | API Key |
| Gemini | `https://generativelanguage.googleapis.com/v1beta/openai` | Gemini API Key，官方兼容接口 |
| 千问（本地） | `http://127.0.0.1:8088/v1` | LookAtMyQuant / lamq，Qwen4 14.7GB，无需密钥 |
| Ollama | `http://127.0.0.1:11434/v1` | 本地，通常无密钥 |
| 自定义 | 手动填写 | OpenAI 兼容云端、代理或本地服务 |

预设只填服务地址，不假定当前可用模型。选择后读取模型列表或手动填写服务控制台给出的模型 ID；选择服务商不会自动发请求。已有设置根据完整服务地址识别预设；自定义 URL 显示为自定义服务。

模型列表使用 `GET /models`；不提供列表的服务仍可手动设置模型并翻译。发送测试翻译使用实际 `POST /chat/completions`，验证鉴权、模型和 JSON 输出，可能消耗少量额度；不等同于复杂文档质量验证。

API Key 按完整 Base URL 在内存中隔离。切换地址不会沿用其他地址的密钥。等待任务使用自身保存的地址和对应会话密钥；重启后预设云端任务缺少密钥会保留并暂停。密钥不保存到设置、任务历史、队列文件或命令参数。

## 功能差异

| Python 能力 | 桌面应用状态 |
| --- | --- |
| OpenAI 兼容 Base URL / 模型 / API Key | 已接入，PDF / DOCX / EPUB 共用 |
| JSON 模式、是否发送 temperature、reasoning、thinking | 已接入；扩展字段沿用 BabelDOC 定义，需模型接口支持 |
| temperature 数值 | 已开放 0 / 0.1 / 0.2 / 0.5 / 0.7 / 1 / 1.5 / 2，或不发送；配置校验范围 0–2，界面未提供任意小数输入 |
| 模型请求超时 | 已开放自动与 30–1800 秒预设，正文 / 术语独立；自动 PDF 600 秒，Word / EPUB 与测试翻译 60 秒；不限制文档总耗时，重试可能延长等待 |
| 附加请求参数 extra_body | 已开放最多 16 KB JSON 对象，正文 / 术语独立；保护模型、消息、输出格式、认证等保留字段，不提供任意覆盖 |
| 自定义请求头 | 未开放 |
| PDF 语言、输出目录、单语 / 双语输出 | 已接入 |
| 页码选择 | 支持单页、闭合范围、`5-`、`-10` 及逗号组合，页码从 1 开始 |
| OCR 模式 | 接入 BabelDOC 的 auto / on / off；未开放全部 OCR 高级参数 |
| QPS、翻译并发 | 已接入；当前 UI 范围 QPS 1–20、并发 1–32 |
| 自动术语提取、自动术语表导出 | 已接入 PDF |
| 外部 CSV 术语表导入 | 已接入 PDF / Word / EPUB；source、target，可选 tgt_lng；按目标语言过滤 |
| 术语提取独立模型 / 地址 / 密钥 / 并发 | 已接入 PDF，可分别选择 provider、JSON / 温度值 / 请求超时 / reasoning / thinking；QPS 仍共享正文设置 |
| 自定义翻译提示词 | 已接入 PDF / Word / EPUB；PDF 保留翻译角色并区分上下文提示与待译正文，Word / EPUB 保留 JSON 和分段约束 |
| 忽略缓存 | 已开放 PDF；Word / EPUB 当前不使用翻译缓存 |
| 译文字体 | 已开放自动、衬线、无衬线、手写字体族；使用引擎内置字体与语言回退 |
| 公式字体 / 字符规则 | 已开放 Python 正则；留空默认，每条最多 4 KB，翻译前校验语法 |
| 短行拆分 | 已开放开关和系数；UI 提供 0.5 / 0.6 / 0.8 / 1.0 / 1.2，校验范围大于 0 且不超过 2 |
| 非公式线条清理 / 图表保护 | 已开放清理开关、段落重叠与图表保护阈值；不代表额外表格文字识别 |
| 交替行号合并 | 已开放，默认开启；对应 merge_alternating_line_numbers |
| PDF 清理 / 富文本兼容 | 已分别开放跳过清理、关闭富文本；未提供会同时改变双语顺序的 enhance_compatibility 总开关 |
| 公式位置偏移计算 | 已开放跳过开关，默认不跳过；用于排版兼容排查 |
| 图形元素处理 | 已开放解析阶段开关，默认开启；不等同于图片文字翻译 |
| 最短翻译文本长度 | 已开放 0 / 1 / 3 / 5 / 10 / 20 / 50 字符，默认 5；配置校验 0–1000；短文本保留原文 |
| 其他调试 / 识别参数 | 未全部开放 |
| 双语布局与顺序 | 已开放并排 / 交替页、原文 / 译文在前 |
| 旧水印模式 | 上游自 0.7 起不再添加水印，旧参数仅影响文件名与份数；界面不提供失效开关，桥接层兼容其输出并去重 |
| 仅保留已选页 | 已接入 `only_include_translated_page`；默认保留未选页原文，不代表过滤模型翻译失败的页面 |
| 分段处理页数 | 已开放不分段、10 / 30 / 50 / 100 页，默认 30；处理后自动合并，不是每段分别交付 |
| 远端布局 RPC、多进程、阶段捕获、离线资源包导入导出 | 未开放 |
| DeepL / Azure / 腾讯翻译等独立协议 | 尚未适配，不能用填写任意 URL 的方式宣称支持 |
| Gemini 原生 SDK | 未适配；当前使用官方 OpenAI 兼容接口 |
| 批量队列、取消、历史、PDF 预览 | 应用已实现；不是 Python CLI 参数逐项映射 |
| PDFMathTranslate-next Web UI / 分享 / Web 鉴权 | 本应用未实现 Web 服务，当前为原生桌面应用 |

## 验证范围

- Rust 测试覆盖服务切换、密钥地址隔离、旧模型列表响应隔离、队列配置快照、重启后缺少云端密钥暂停、失败继续、取消及错误脱敏。
- 正文与术语模型使用不同请求地址、模型 ID 和密钥的完整 PDF 测试已通过，实际核对补充提示词、导入术语、独立术语调用及自动术语表导出。Word / EPUB 也核对提示词与匹配术语进入实际模型请求。
- 本地带 Bearer 鉴权的模拟 API 使用真实 OpenAI Python SDK，验证鉴权成功 / 401、真实测试翻译请求，以及 PDF translator、DOCX、EPUB 的模型、URL 子路径、JSON / 温度开关和 reasoning / thinking 参数。
- 附加参数通过真实 SDK 请求核对 PDF translator、测试翻译、Word / EPUB；正文和术语使用不同 seed 的完整 PDF 测试核对隔离，缓存测试核对键顺序 / 空白等价与不同参数不复用缓存。
- 非零温度经实际 SDK 请求核对 PDF translator、测试翻译、Word / EPUB；完整 PDF 流程检查正文温度 0.7 与术语温度 0.2。HTTP transport 核对超时值进入真实请求扩展；配置测试核对正文 / 术语独立值、默认超时、非法值拒绝与温度缓存隔离。没有用真实云端服务逐项压测超时与限流策略。
- 模拟模型的完整 PDF 流程执行真实 BabelDOC 解析、版面识别、翻译回调、排版与单语 / 双语文件输出。
- 多页 PDF 测试核对开放页码、仅保留所选页、并排 / 交替页、双语顺序、字体族和分段合并；同时核对旧水印模式的四份文件兼容输出（内容没有水印差别）。通过应用同样的内嵌脚本执行，检查页数、文本位置和原件哈希，保留渲染图与验证记录。
- 配置测试通过实际 TranslationConfig 和公式匹配函数核对新增处理参数；非法正则、非有限数值与越界阈值在创建模型客户端之前报错。多页完整流程开启自定义公式字体、短行拆分、清理和兼容设置，并检查公式文本保留、中文译文与原件哈希；该样例不能替代复杂论文图表的视觉质量评估。
- 新增选项通过实际 TranslationConfig 验证默认值与非默认值；完整 PDF 流程同时关闭图形处理、跳过公式偏移并设置最短长度 10，核对公式文本保留和中文输出。另用最短长度 1000 的案例验证没有模型请求、输出保留原文且源文件哈希不变。
- Ollama `gemma3:12b` 已有真实 PDF / Word / EPUB 翻译记录；实测附加 seed / top_p、导入术语、数字、日期和否定句，PDF 同时核对公式文本与单语 / 双语输出。短样例通过不能替代复杂文档的人工翻译质量审阅。
- 2026-12-11 本地千问 Qwen4 14.7GB / lamq 实测模型列表、DOCX、EPUB、PDF 单语及双语通过。安装包启动脚本入口和应用内测试翻译均已验证；正文与术语预设配置、切回云端复位由 Rust 测试覆盖。仅测试短样例，PDF 实测约 195 秒，未验证整本书或自动术语提取性能。
- **未使用真实云端 API Key 对各服务逐家实测**；预设和本地协议测试不能替代云端额度、区域、模型权限及模型特性验证。

参考代码：[BabelDOC CLI](https://github.com/funstory-ai/BabelDOC/blob/main/babeldoc/main.py)、[BabelDOC translator](https://github.com/funstory-ai/BabelDOC/blob/main/babeldoc/translator/translator.py)、[PDFMathTranslate-next 服务配置](https://github.com/PDFMathTranslate-next/PDFMathTranslate-next/blob/main/pdf2zh_next/config/translate_engine_model.py)、[PDFMathTranslate-next 全局配置](https://github.com/PDFMathTranslate-next/PDFMathTranslate-next/blob/main/pdf2zh_next/config/model.py)。

兼容接口文档：[DeepSeek](https://api-docs.deepseek.com/)、[百炼](https://help.aliyun.com/zh/model-studio/compatibility-of-openai-with-dashscope)、[硅基流动](https://docs.siliconflow.cn/docs/api/chat-completions-post)、[OpenRouter](https://openrouter.ai/docs/api_reference/overview)、[Gemini](https://aistudio.google.com/docs/openai)。
