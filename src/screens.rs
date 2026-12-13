use crate::{
    model::{DualLayout, OutputMode, PdfFont},
    provider::Provider,
    state::Workspace,
    ui::{self, ButtonKind},
};
use nsh_base::theme;
use nsh_core::prelude::*;
use std::path::Path;

pub(crate) fn workspace(s: Workspace) -> View {
    let wide = computed(|| window().width.0 >= 900.0);
    view()
        .flex_1()
        .flex_row()
        .child(when(wide, move || sidebar(s)))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(when(
                    move || !wide.get(),
                    move || {
                        view()
                            .flex_row()
                            .px_4()
                            .py_2()
                            .gap_2()
                            .child(ui::button("翻译", ButtonKind::Quiet, move || {
                                s.page.set(0)
                            }))
                            .child(ui::button("记录", ButtonKind::Quiet, move || {
                                s.page.set(1)
                            }))
                            .child(ui::button("队列", ButtonKind::Quiet, move || {
                                s.page.set(3)
                            }))
                            .child(ui::button("设置", ButtonKind::Quiet, move || {
                                s.page.set(2)
                            }))
                    },
                ))
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(dynamic(move || match s.page.get() {
                            1 => history(s).into_element(),
                            2 => settings(s).into_element(),
                            3 => queue(s).into_element(),
                            4 => preview(s).into_element(),
                            _ => translate(s).into_element(),
                        })),
                )
                .child(when(
                    move || s.notice.with(|n| !n.is_empty()),
                    move || {
                        view()
                            .px_6()
                            .py_3()
                            .border_t_1()
                            .border_color(move || theme().border)
                            .bg(move || theme().card)
                            .child(
                                text(move || s.notice.get())
                                    .test_id("notice")
                                    .text_size(px(13.0))
                                    .text_color(move || {
                                        if s.error.get() {
                                            theme().destructive
                                        } else {
                                            theme().foreground
                                        }
                                    }),
                            )
                    },
                )),
        )
}

fn sidebar(s: Workspace) -> View {
    view()
        .w(px(208.0))
        .p_5()
        .bg(move || theme().sidebar)
        .border_r_1()
        .border_color(move || theme().border)
        .child(
            view()
                .pt_4()
                .pb(px(38.0))
                .gap_1()
                .child(
                    text("BabelDOC")
                        .text_size(px(24.0))
                        .font_weight(FontWeight::BOLD),
                )
                .child(ui::caption("STUDIO / 文档翻译")),
        )
        .child(
            view().gap_2().children(
                [
                    (0, "翻译文档"),
                    (3, "批量队列"),
                    (1, "任务记录"),
                    (2, "模型与引擎"),
                ]
                .into_iter()
                .map(move |(page, label)| {
                    ui::button(label, ButtonKind::Quiet, move || s.page.set(page))
                        .justify_start()
                        .selected(move || s.page.get() == page)
                        .bg(move || {
                            if s.page.get() == page {
                                theme().accent
                            } else {
                                theme().sidebar
                            }
                        })
                        .border_1()
                        .border_color(move || {
                            if s.page.get() == page {
                                theme().border
                            } else {
                                theme().sidebar
                            }
                        })
                }),
            ),
        )
        .child(view().flex_1())
        .child(
            view()
                .gap_2()
                .child(ui::caption("本地工作空间"))
                .child(
                    text("文档在本机处理，翻译内容发送至你配置的模型服务。")
                        .text_size(px(12.0))
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    text("原生界面 · NSH")
                        .mt_3()
                        .text_size(px(11.0))
                        .text_color(move || theme().muted_foreground),
                ),
        )
}

fn header(title: &'static str, description: &'static str) -> View {
    view()
        .gap_2()
        .mb_2()
        .child(
            text(title)
                .text_size(px(28.0))
                .font_weight(FontWeight::SEMIBOLD)
                .role(AccessibilityRole::Header),
        )
        .child(
            text(description)
                .text_size(px(13.0))
                .text_color(move || theme().muted_foreground),
        )
}

fn translate(s: Workspace) -> impl IntoElement {
    scroll().flex_1().child(
        view()
            .p(px(32.0))
            .gap_5()
            .child(header(
                "让文档，跨越语言。",
                "翻译 PDF、Word 和 EPUB 书籍，保留文档结构。",
            ))
            .child(
                ui::panel()
                    .gap_3()
                    .on_file_drop(move |drop: &FileDropEvent| {
                        let paths = drop
                            .uris
                            .iter()
                            .filter_map(|uri| url::Url::parse(uri).ok())
                            .filter_map(|uri| uri.to_file_path().ok())
                            .map(|path| path.to_string_lossy().into_owned())
                            .collect();
                        s.select_documents(paths);
                    })
                    .child(ui::heading("01  选择文档"))
                    .child(
                        view()
                            .py_5()
                            .gap_3()
                            .items_start()
                            .child(
                                text(move || {
                                    s.selected.with(|paths| {
                                        let input = paths.first().map(String::as_str).unwrap_or("");
                                        if input.is_empty() {
                                            "拖入文档，或选择多份文件".into()
                                        } else {
                                            format!(
                                                "{}{}",
                                                Path::new(input)
                                                    .file_name()
                                                    .unwrap_or_default()
                                                    .to_string_lossy(),
                                                if paths.len() > 1 {
                                                    format!(" · 共 {} 份文档", paths.len())
                                                } else {
                                                    String::new()
                                                }
                                            )
                                        }
                                    })
                                })
                                .test_id("selected-file")
                                .text_size(px(18.0))
                                .font_weight(FontWeight::MEDIUM),
                            )
                            .child(
                                text(move || {
                                    s.selected.with(|paths| {
                                        let input = paths.first().map(String::as_str).unwrap_or("");
                                        if input.is_empty() {
                                            "支持 PDF、DOCX、EPUB，可多选并加入批量队列。".into()
                                        } else {
                                            paths.join("\n")
                                        }
                                    })
                                })
                                .text_size(px(12.0))
                                .text_color(move || theme().muted_foreground),
                            )
                            .child(ui::button(
                                "选择文档",
                                ButtonKind::Secondary,
                                move || s.pick_pdf(),
                            ))
                            .child(
                                ui::button("预览所选文档", ButtonKind::Quiet, move || {
                                    s.preview_selected()
                                })
                                .disabled(move || s.selected.with(Vec::is_empty)),
                            ),
                    ),
            )
            .child(
                ui::panel()
                    .child(ui::heading("02  翻译选项"))
                    .child(
                        view()
                            .flex_row()
                            .gap_4()
                            .child(ui::field(
                                "源语言",
                                ui::select(
                                    "源语言",
                                    languages(),
                                    move || s.settings.with(|v| v.lang_in.clone()),
                                    move |v| s.settings.update(|s| s.lang_in = v.into()),
                                ),
                            ))
                            .child(ui::field(
                                "目标语言",
                                ui::select(
                                    "目标语言",
                                    languages(),
                                    move || s.settings.with(|v| v.lang_out.clone()),
                                    move |v| s.settings.update(|s| s.lang_out = v.into()),
                                ),
                            ))
                            .child(ui::field(
                                "页码范围",
                                ui::input(
                                    "页码范围",
                                    "全部，或 1-5,8,12-",
                                    move || s.settings.with(|v| v.pages.clone()),
                                    move |v| s.settings.update(|s| s.pages = v.into()),
                                ),
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_4()
                            .items_end()
                            .child(ui::field(
                                "输出内容",
                                ui::select(
                                    "输出内容",
                                    vec![
                                        ("both", "译文与双语 PDF"),
                                        ("mono", "仅译文 PDF"),
                                        ("dual", "仅双语 PDF"),
                                    ],
                                    move || {
                                        s.settings.with(|s| {
                                            match s.output {
                                                OutputMode::Both => "both",
                                                OutputMode::Mono => "mono",
                                                OutputMode::Dual => "dual",
                                            }
                                            .into()
                                        })
                                    },
                                    move |v| {
                                        s.settings.update(|s| {
                                            s.output = match v {
                                                "mono" => OutputMode::Mono,
                                                "dual" => OutputMode::Dual,
                                                _ => OutputMode::Both,
                                            }
                                        })
                                    },
                                ),
                            ))
                            .child(view().flex_1().pb_2().child(ui::checkbox(
                                "自动提取术语，保持译法一致",
                                move || s.settings.with(|s| s.auto_glossary),
                                move |v| s.settings.update(|s| s.auto_glossary = v),
                            ))),
                    )
                    .child(when(move || s.settings.with(|v| v.auto_glossary), move || {
                        view().gap_2()
                            .child(ui::caption("自动术语提取会在正文翻译前额外调用模型；长书使用本地大模型时可能耗时较长。可取消勾选以跳过，已导入的 CSV 术语表仍会用于翻译。修改仅对下次任务生效。"))
                            .child(ui::button("配置独立术语模型", ButtonKind::Quiet, move || s.page.set(2)))
                    }))
                    .child(
                        view().gap_2().child(ui::caption("输出文件夹")).child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(
                                    text(move || s.settings.with(|s| s.output_dir.clone()))
                                        .flex_1()
                                        .number_of_lines(2)
                                        .text_size(px(12.0))
                                        .text_color(move || theme().muted_foreground),
                                )
                                .child(
                                    ui::button("更改文件夹", ButtonKind::Quiet, move || {
                                        s.pick_output()
                                    })
                                    .disabled(move || s.busy.get()),
                                ),
                        ),
                    ),
            )
            .child(advanced_options(s))
            .child(pdf_output_options(s))
            .child(pdf_processing_options(s))
            .child(translation_rules(s))
            .child(
                ui::panel()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                view()
                                    .flex_1()
                                    .gap_1()
                                    .child(ui::heading("03  开始翻译"))
                                    .child(ui::caption(move || {
                                        s.settings.with(|s| {
                                            format!(
                                                "{} · {}",
                                                Provider::for_url(&s.base_url).label(),
                                                s.model
                                            )
                                        })
                                    })),
                            )
                            .child(ui::button("模型设置", ButtonKind::Quiet, move || {
                                s.page.set(2)
                            }))
                            .child(
                                ui::button(
                                    move || {
                                        if s.busy.get() {
                                            "正在处理…"
                                        } else {
                                            "开始翻译"
                                        }
                                    },
                                    ButtonKind::Primary,
                                    move || s.launch("translate"),
                                )
                                .test_id("start-translation")
                                .disabled(move || s.busy.get()),
                            )
                            .child(ui::button(
                                "加入队列",
                                ButtonKind::Secondary,
                                move || s.enqueue(),
                            ))
                            .child(ui::button(
                                move || format!("队列 ({})", s.queue.with(Vec::len)),
                                ButtonKind::Quiet,
                                move || s.page.set(3),
                            ))
                            .child(when(
                                move || s.busy.get(),
                                move || {
                                    ui::button(
                                        move || {
                                            if s.cancelling.get() {
                                                "正在取消…"
                                            } else {
                                                "取消任务"
                                            }
                                        },
                                        ButtonKind::Secondary,
                                        move || s.cancel(),
                                    )
                                    .disabled(move || s.cancelling.get())
                                },
                            )),
                    )
                    .child(
                        nsh_base::progress()
                            .value(move || s.progress.get())
                            .accessibility_label("文档翻译进度")
                            .track_style(|s| {
                                s.h(px(6.0))
                                    .rounded_full()
                                    .bg(move || theme().muted)
                                    .overflow_hidden()
                            })
                            .indicator_style(|s| {
                                s.h_full().rounded_full().bg(move || theme().primary)
                            }),
                    )
                    .child(
                        view()
                            .flex_row()
                            .child(ui::caption(move || s.stage.get()).flex_1())
                            .child(ui::caption(move || format!("整本进度 {:.0}%", s.progress.get()))),
                    )
                    .child(when(
                        move || s.result.with(|r| !r.is_empty()),
                        move || {
                            view().gap_2().child(ui::heading("翻译结果")).child(each(
                                move || s.result.get(),
                                |path: &String| path.clone(),
                                move |path, _| {
                                    let target = path.get_untracked();
                                    let label = Path::new(&target)
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned();
                                    let preview_target = target.clone();
                                    view()
                                        .flex_row()
                                        .gap_2()
                                        .child(
                                            ui::button(label, ButtonKind::Secondary, move || {
                                                s.open(target.clone())
                                            })
                                            .justify_start(),
                                        )
                                        .child(ui::button("预览", ButtonKind::Quiet, move || {
                                            s.preview(preview_target.clone(), 1)
                                        }))
                                },
                            ))
                        },
                    )),
            ),
    )
}

fn languages() -> Vec<(&'static str, &'static str)> {
    vec![
        ("en", "English"),
        ("zh", "简体中文"),
        ("zh-tw", "繁體中文"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("de", "Deutsch"),
        ("fr", "Français"),
    ]
}

fn settings(s: Workspace) -> impl IntoElement {
    scroll().flex_1().child(view().p(px(32.0)).gap_5().child(header("模型与引擎", "连接你的模型服务，配置本地翻译引擎。"))
        .child(when(move || s.busy.get(), move || {
            view().gap_2()
                .child(ui::caption("当前操作正在执行，修改配置将在下次执行时生效。"))
                .child(view().flex_row().child(ui::button(
                    move || if s.cancelling.get() { "正在取消…" } else { "取消当前操作" },
                    ButtonKind::Secondary, move || s.cancel()).disabled(move || s.cancelling.get())))
        }))
        .child(ui::panel().child(ui::heading("模型服务"))
            .child(ui::caption("选择云端 API 服务商或本地模型。云端使用开发者 API Key，按 API 用量计费。"))
            .child(ui::field("服务提供商", ui::provider_select("服务提供商",
                move || s.settings.with(|v| Provider::for_url(&v.base_url).id().into()), move |id| s.select_provider(id))))
            .child(ui::caption(move || s.settings.with(|v| Provider::for_url(&v.base_url).hint())))
            .child(when(move || s.settings.with(|v| Provider::for_url(&v.base_url) == Provider::LocalQwen), move || {
                view().gap_2()
                    .child(ui::caption("已下载的模型从 Hugging Face 本地缓存加载，不重复下载。启动脚本使用单独安装的 lamq；关闭其终端窗口会停止模型服务。"))
                    .child(ui::caption("此 35B 量化模型的权重约 14.7 GB，加载后还需推理缓存。活动监视器中的 Python 3.14 是模型服务，Python 3.12 是 PDF 引擎；降低 PDF 分段页数不会释放模型权重。术语提取可改用较小的独立模型，以减少额外推理耗时。"))
                    .child(ui::button("打开千问启动脚本", ButtonKind::Secondary, move || s.open_qwen_launcher()))
            }))
            .child(ui::field("API 地址", ui::input("API 地址", "服务控制台的 Base URL", move || s.settings.with(|v| v.base_url.clone()), move |v| s.set_service(v))))
            .child(ui::field("API 密钥", ui::input("API 密钥", "当前服务的 API Key；仅保留在本次会话", move || s.api_key.get(), move |v| s.set_api_key(v)).masked(true)))
            .child(view().flex_row().gap_3()
                .child(ui::button("读取模型列表", ButtonKind::Secondary, move || s.launch("models")).disabled(move || s.busy.get())))
            .child(when(move || s.available_models.with(|models| !models.is_empty()), move || {
                ui::field("已发现的模型", ui::model_select(move || s.available_models.get(),
                    move || s.settings.with(|v| v.model.clone()),
                    move |v| s.settings.update(|settings| settings.model = v.into())))
            }))
            .child(ui::field("模型名称", ui::input("模型名称", "模型服务提供的 model ID", move || s.settings.with(|v| v.model.clone()), move |v| s.settings.update(|s| s.model = v.into()))))
            .child(ui::caption("读取列表不发起翻译；服务不提供列表时，可手动填写模型 ID。测试翻译会发送一句示例文本，消耗少量 API 额度。"))
            .child(view().flex_row().gap_3().child(ui::button("发送测试翻译", ButtonKind::Secondary, move || s.launch("connection")).disabled(move || s.busy.get()))))
        .child(provider_options(s))
        .child(term_options(s))
        .child(ui::panel().child(ui::heading("本地翻译引擎"))
            .child(ui::field("Python 路径", ui::input("Python 路径", "已安装 BabelDOC 的 Python 完整路径", move || s.settings.with(|v| v.python.clone()), move |v| s.settings.update(|s| s.python = v.into()))))
            .child(ui::caption(move || s.engine.get()))
            .child(ui::caption(if crate::model::bundled_python().is_some() { "应用已包含 Python 和翻译引擎。首次翻译可能下载字体和版面模型。" } else { "开发模式：运行 scripts/setup-engine.sh 安装引擎。首次翻译可能下载字体和版面模型。" }))
            .child(view().flex_row().gap_3().child(ui::button("检查引擎", ButtonKind::Secondary, move || s.launch("check")).disabled(move || s.busy.get()))
                .child(ui::button("使用内置引擎", ButtonKind::Quiet, move || s.use_bundled_engine()).disabled(move || s.busy.get()))))
        .child(update_settings(s))
        .child(view().flex_row().gap_3().child(ui::button("保存设置", ButtonKind::Primary, move || s.save())).child(ui::button("返回翻译", ButtonKind::Quiet, move || s.page.set(0)))))
}

fn provider_options(s: Workspace) -> View {
    ui::panel().child(ui::heading("模型接口兼容选项"))
        .child(ui::caption("PDF、Word 和 EPUB 共用这些选项。仅在模型文档要求时调整；切换服务商后恢复默认。"))
        .child(ui::checkbox("请求 JSON 模式", move || s.settings.with(|v| v.json_mode), move |v| s.settings.update(|s| s.json_mode = v)))
        .child(ui::checkbox("发送温度参数", move || s.settings.with(|v| v.send_temperature), move |v| s.settings.update(|s| s.send_temperature = v)))
        .child(when(move || s.settings.with(|v| v.send_temperature), move || {
            ui::field("采样温度", ui::select("采样温度", temperature_choices(),
                move || s.settings.with(|v| v.temperature.to_string()),
                move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.temperature = value); } }))
        }))
        .child(ui::field("请求超时", ui::select("请求超时", timeout_choices(),
            move || s.settings.with(|v| v.request_timeout_seconds.map(|v| v.to_string()).unwrap_or_default()),
            move |v| s.settings.update(|s| s.request_timeout_seconds = v.parse().ok()))))
        .child(ui::caption("翻译推荐温度 0；提高温度会增加输出变化。超时选自动时，PDF 为 600 秒，Word / EPUB 和测试翻译为 60 秒。失败重试可能延长总等待，超时不限制整份文档的翻译时长。"))
        .child(ui::caption("不支持 response_format 的接口可关闭 JSON 模式；不支持 temperature 的推理模型可关闭温度参数。Word / EPUB 仍要求模型返回有效 JSON。"))
        .child(ui::field("Reasoning effort", ui::input("Reasoning effort", "留空使用服务默认值，例如 low / medium / high", move || s.settings.with(|v| v.reasoning.clone()), move |v| s.settings.update(|s| s.reasoning = v.into()))))
        .child(ui::field("Thinking", ui::select("Thinking", vec![("", "服务默认值"), ("enabled", "启用"), ("disabled", "关闭")],
            move || s.settings.with(|v| v.thinking.clone()), move |v| s.settings.update(|s| s.thinking = v.into()))))
        .child(ui::caption("Reasoning / Thinking 使用 BabelDOC 的 OpenAI 兼容扩展字段；仅适用于支持相应字段的接口。"))
        .child(ui::field("附加请求参数（JSON）", ui::input("附加请求参数（JSON）", r#"例如：{"seed":42,"top_p":0.9}"#, move || s.settings.with(|v| v.extra_body.clone()), move |v| s.settings.update(|s| s.extra_body = v.into())).multiline(true).h(px(100.0))).flex_none().min_h(px(128.0)))
        .child(ui::caption("留空不添加。仅填写服务支持的 JSON 对象，最多 16 KB；不能覆盖模型、消息、输出格式或现有开关。此内容会保存到设置和队列，请勿填写密钥。").test_id("extra-body-help"))
}

fn temperature_choices() -> Vec<(&'static str, &'static str)> {
    vec![
        ("0", "0（推荐）"),
        ("0.1", "0.1"),
        ("0.2", "0.2"),
        ("0.5", "0.5"),
        ("0.7", "0.7"),
        ("1", "1.0"),
        ("1.5", "1.5"),
        ("2", "2.0"),
    ]
}

fn timeout_choices() -> Vec<(&'static str, &'static str)> {
    vec![
        ("", "自动"),
        ("30", "30 秒"),
        ("60", "60 秒"),
        ("120", "120 秒"),
        ("300", "300 秒"),
        ("600", "600 秒"),
        ("1200", "1200 秒"),
        ("1800", "1800 秒"),
    ]
}

fn term_options(s: Workspace) -> View {
    ui::panel().child(ui::heading("PDF 术语提取模型"))
        .child(ui::caption("默认跟随正文模型。启用后可用另一家服务或另一个模型提取术语；仅在 PDF 开启自动提取术语时生效。"))
        .child(ui::checkbox("使用独立术语提取模型", move || s.settings.with(|v| v.term.is_some()), move |enabled| s.set_term_enabled(enabled)))
        .child(when(move || s.settings.with(|v| v.term.is_some()), move || {
            view().gap_4()
                .child(ui::field("术语服务提供商", ui::provider_select("术语服务提供商",
                    move || Provider::for_url(&s.term_settings().base_url).id().into(), move |id| s.select_term_provider(id))))
                .child(ui::field("术语 API 地址", ui::input("术语 API 地址", "术语模型服务的 Base URL", move || s.term_settings().base_url, move |v| s.set_term_service(v))))
                .child(ui::field("术语模型名称", ui::input("术语模型名称", "术语提取使用的 model ID", move || s.term_settings().model, move |v| s.update_term(|t| t.model = v.into()))))
                .child(ui::field("术语 API 密钥", ui::input("术语 API 密钥", "同地址留空沿用正文密钥；不同地址需单独填写", move || s.term_api_key.get(), move |v| s.set_term_key(v)).masked(true)))
                .child(ui::caption("两个密钥分开保留在本次会话。地址不同时不会沿用正文密钥。"))
                .child(ui::checkbox("术语模型请求 JSON 模式", move || s.term_settings().json_mode, move |v| s.update_term(|t| t.json_mode = v)))
                .child(ui::checkbox("术语模型发送温度参数", move || s.term_settings().send_temperature, move |v| s.update_term(|t| t.send_temperature = v)))
                .child(when(move || s.term_settings().send_temperature, move || {
                    ui::field("术语采样温度", ui::select("术语采样温度", temperature_choices(),
                        move || s.term_settings().temperature.to_string(),
                        move |v| { if let Ok(value) = v.parse() { s.update_term(|t| t.temperature = value); } }))
                }))
                .child(ui::field("术语请求超时", ui::select("术语请求超时", timeout_choices(),
                    move || s.term_settings().request_timeout_seconds.map(|v| v.to_string()).unwrap_or_default(),
                    move |v| s.update_term(|t| t.request_timeout_seconds = v.parse().ok()))))
                .child(ui::caption("温度和请求超时独立于正文模型。自动超时在 PDF 中为 600 秒，测试术语模型时为 60 秒。"))
                .child(ui::field("术语 Reasoning effort", ui::input("术语 Reasoning effort", "留空使用服务默认值", move || s.term_settings().reasoning, move |v| s.update_term(|t| t.reasoning = v.into()))))
                .child(ui::field("术语 Thinking", ui::select("术语 Thinking", vec![("", "服务默认值"), ("enabled", "启用"), ("disabled", "关闭")],
                    move || s.term_settings().thinking, move |v| s.update_term(|t| t.thinking = v.into()))))
                .child(ui::field("术语附加请求参数（JSON）", ui::input("术语附加请求参数（JSON）", r#"例如：{"seed":7}"#, move || s.term_settings().extra_body, move |v| s.update_term(|t| t.extra_body = v.into())).multiline(true).h(px(100.0))).flex_none().min_h(px(128.0)))
                .child(ui::caption("附加参数独立于正文；首次启用时复制正文设置，切换术语服务商时清空。不要在此填写密钥。").test_id("term-extra-body-help"))
                .child(ui::field("术语提取并发", ui::select("术语提取并发", vec![("1", "1"), ("2", "2"), ("4", "4"), ("8", "8"), ("16", "16"), ("32", "32")],
                    move || s.term_settings().workers.to_string(), move |v| { if let Ok(value) = v.parse() { s.update_term(|t| t.workers = value); } })))
                .child(ui::caption("请求速率仍受全局 QPS 限制。测试会发送一句示例文本，可能消耗少量 API 额度。"))
                .child(ui::button("测试术语模型", ButtonKind::Secondary, move || s.launch("term_connection")).disabled(move || s.busy.get()))
        }))
}

fn translation_rules(s: Workspace) -> View {
    ui::panel().child(ui::heading("术语表与翻译要求"))
        .child(ui::caption("导入的术语表和补充提示词用于 PDF、Word、EPUB。自动术语提取与导出仅用于 PDF。"))
        .child(view().flex_row().flex_wrap().gap_3()
            .child(ui::button("导入 CSV 术语表", ButtonKind::Secondary, move || s.pick_glossaries()).disabled(move || s.busy.get()))
            .child(ui::button("检查术语表", ButtonKind::Quiet, move || s.launch("glossary")).disabled(move || s.busy.get() || s.settings.with(|v| v.glossary_files.is_empty()))))
        .child(ui::caption("CSV 必须有 source、target 列，可选 tgt_lng 指定目标语言；最多 20 份，每份不超过 5 MB。"))
        .child(each(move || s.settings.with(|v| v.glossary_files.clone()), |path: &String| path.clone(), move |path, _| {
            let path = path.get_untracked();
            let remove = path.clone();
            view().flex_row().gap_3().items_center()
                .child(ui::caption(path).flex_1())
                .child(ui::button("移除术语表", ButtonKind::Quiet, move || s.settings.update(|v| v.glossary_files.retain(|path| path != &remove))))
        }))
        .child(ui::field("补充翻译提示词", ui::input("补充翻译提示词", "例如：使用简体中文，保留产品名，采用技术文档的语气。", move || s.settings.with(|v| v.custom_prompt.clone()), move |v| s.settings.update(|s| s.custom_prompt = v.into())).multiline(true).h(px(100.0))).flex_none().min_h(px(128.0)))
        .child(ui::caption("留空使用默认翻译要求。Word / EPUB 会保留 JSON 输出与分段约束。配置随任务入队保存。"))
        .child(ui::checkbox("忽略 PDF 翻译缓存", move || s.settings.with(|v| v.ignore_cache), move |v| s.settings.update(|s| s.ignore_cache = v)))
}

fn history(s: Workspace) -> View {
    view()
        .flex_1()
        .p(px(32.0))
        .gap_5()
        .child(header(
            "任务记录",
            "最近 30 次翻译。每次任务使用独立文件夹，避免覆盖已有结果。",
        ))
        .child(when(
            move || s.jobs.with(|jobs| jobs.is_empty()),
            move || {
                ui::panel()
                    .child(ui::heading("还没有翻译记录"))
                    .child(ui::caption("选择一份文档，开始你的第一次翻译。"))
                    .child(ui::button(
                        "选择文档",
                        ButtonKind::Secondary,
                        move || {
                            s.page.set(0);
                            s.pick_pdf();
                        },
                    ))
            },
        ))
        .child(
            list(
                move || s.jobs.with(Vec::len),
                move |at| {
                    dynamic(move || {
                        let job = s.jobs.with(|jobs| jobs.get(at.index()).cloned());
                        let Some(job) = job else {
                            return view();
                        };
                        let filename = Path::new(&job.input)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        let output = job.output_dir.clone();
                        let input = job.input.clone();
                        let retry_job = job.clone();
                        let preview_file = job
                            .files
                            .iter()
                            .find(|file| file.ends_with(".pdf"))
                            .cloned();
                        view().pb_3().child(
                            ui::panel()
                                .p_4()
                                .gap_2()
                                .child(
                                    view()
                                        .flex_row()
                                        .gap_3()
                                        .child(
                                            text(filename)
                                                .flex_1()
                                                .number_of_lines(1)
                                                .font_weight(FontWeight::MEDIUM),
                                        )
                                        .child(ui::caption(job.status.label())),
                                )
                                .child(ui::caption(job.message))
                                .child(
                                    view()
                                        .flex_row()
                                        .gap_3()
                                        .child(
                                            ui::button(
                                                "重新选择",
                                                ButtonKind::Quiet,
                                                move || {
                                                    s.select_pdf(input.clone());
                                                    s.page.set(0);
                                                },
                                            )
                                            .disabled(move || s.busy.get()),
                                        )
                                        .child(ui::button(
                                            "重新加入队列",
                                            ButtonKind::Quiet,
                                            move || s.retry(retry_job.clone()),
                                        ))
                                        .child(when(
                                            move || preview_file.is_some(),
                                            move || {
                                                let file = job
                                                    .files
                                                    .iter()
                                                    .find(|file| file.ends_with(".pdf"))
                                                    .cloned()
                                                    .unwrap_or_default();
                                                ui::button(
                                                    "预览结果",
                                                    ButtonKind::Quiet,
                                                    move || s.preview(file.clone(), 1),
                                                )
                                            },
                                        ))
                                        .child(ui::button(
                                            "打开输出文件夹",
                                            ButtonKind::Secondary,
                                            move || s.open(output.clone()),
                                        )),
                                ),
                        )
                    })
                },
            )
            .flex_1()
            .estimated_item_size(px(150.0)),
        )
}

fn pdf_output_options(s: Workspace) -> View {
    let expanded = signal(false);
    ui::panel()
        .child(view().flex_row().items_center().justify_between()
            .child(ui::heading("PDF 排版与输出"))
            .child(ui::button(move || if expanded.get() { "收起排版选项" } else { "展开排版选项" }, ButtonKind::Quiet, move || expanded.update(|v| *v = !*v))))
        .child(ui::caption("设置双语阅读方式和译文字体；分段处理可降低长书的内存占用，完成后自动合并。只影响 PDF。"))
        .child(when(move || expanded.get(), move || {
            view().gap_4()
                .child(when(move || s.settings.with(|v| v.output != OutputMode::Mono), move || {
                    view().flex_row().gap_4()
                        .child(ui::field("双语阅读方式", ui::select("双语阅读方式", vec![("side_by_side", "原文与译文并排"), ("alternating", "原文与译文交替页")],
                            move || s.settings.with(|v| match v.pdf.dual_layout { DualLayout::SideBySide => "side_by_side", DualLayout::Alternating => "alternating" }.into()),
                            move |v| s.settings.update(|s| s.pdf.dual_layout = if v == "alternating" { DualLayout::Alternating } else { DualLayout::SideBySide }))))
                        .child(ui::field("双语顺序", ui::select("双语顺序", vec![("original", "原文在前"), ("translated", "译文在前")],
                            move || s.settings.with(|v| if v.pdf.translate_first { "translated" } else { "original" }.into()),
                            move |v| s.settings.update(|s| s.pdf.translate_first = v == "translated"))))
                }))
                .child(view().flex_row().gap_4()
                    .child(ui::field("译文字体", ui::select("译文字体", vec![("auto", "自动匹配"), ("serif", "衬线体"), ("sans-serif", "无衬线体"), ("script", "手写体")],
                        move || s.settings.with(|v| match v.pdf.font { PdfFont::Auto => "auto", PdfFont::Serif => "serif", PdfFont::SansSerif => "sans-serif", PdfFont::Script => "script" }.into()),
                        move |v| s.settings.update(|s| s.pdf.font = match v { "serif" => PdfFont::Serif, "sans-serif" => PdfFont::SansSerif, "script" => PdfFont::Script, _ => PdfFont::Auto }))))
                )
                .child(ui::field("每段处理页数", ui::select("每段处理页数", vec![("0", "不分段"), ("10", "10 页"), ("30", "30 页（默认）"), ("50", "50 页"), ("100", "100 页")],
                    move || s.settings.with(|v| v.pdf.max_pages_per_part.to_string()),
                    move |v| { if let Ok(pages) = v.parse() { s.settings.update(|s| s.pdf.max_pages_per_part = pages); } })))
                .child(ui::checkbox("仅导出页码范围内的页面", move || s.settings.with(|v| v.pdf.only_translated_pages), move |v| s.settings.update(|s| s.pdf.only_translated_pages = v)))
                .child(ui::caption("页码范围留空表示全部；支持 1-5、8、12-（从第 12 页到结尾）、-10（前 10 页）。默认保留未选页的原文。字体使用引擎内置字体，具体字形取决于目标语言。"))
        }))
}

fn pdf_processing_options(s: Workspace) -> View {
    let expanded = signal(false);
    ui::panel()
        .child(view().flex_row().items_center().justify_between()
            .child(ui::heading("PDF 公式与段落"))
            .child(ui::button(move || if expanded.get() { "收起处理选项" } else { "展开处理选项" }, ButtonKind::Quiet, move || expanded.update(|v| *v = !*v))))
        .child(ui::caption("调整公式识别、短行分段和兼容处理；默认沿用引擎行为。只影响 PDF。"))
        .child(when(move || expanded.get(), move || {
            view().gap_4()
                .child(ui::field("最短翻译文本长度", ui::select("最短翻译文本长度", vec![("0", "0（不按长度跳过）"), ("1", "1 个字符"), ("3", "3 个字符"), ("5", "5 个字符（默认）"), ("10", "10 个字符"), ("20", "20 个字符"), ("50", "50 个字符")],
                    move || s.settings.with(|v| v.pdf.min_text_length.to_string()),
                    move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.pdf.min_text_length = value); } })))
                .child(ui::caption("短于该长度的文本段保留原文；调低可翻译短标题，调高可减少零散文本请求。0 仍保留引擎的其他文本筛选规则。"))
                .child(ui::field("公式字体规则", ui::input("公式字体规则", "留空使用默认识别，例如 .*Math.*",
                    move || s.settings.with(|v| v.pdf.formula_font_pattern.clone()),
                    move |v| s.settings.update(|s| s.pdf.formula_font_pattern = v.into()))))
                .child(ui::field("公式字符规则", ui::input("公式字符规则", "留空使用默认识别，例如 [∑∫]",
                    move || s.settings.with(|v| v.pdf.formula_char_pattern.clone()),
                    move |v| s.settings.update(|s| s.pdf.formula_char_pattern = v.into()))))
                .child(ui::caption("使用 Python 正则表达式；字体规则用于自定义公式字体匹配，字符规则补充公式起始字符识别。匹配内容按公式处理，翻译前会检查语法。"))
                .child(ui::checkbox("跳过公式位置偏移计算", move || s.settings.with(|v| v.pdf.skip_formula_offset_calculation), move |v| s.settings.update(|s| s.pdf.skip_formula_offset_calculation = v)))
                .child(ui::caption("默认计算公式偏移以辅助排版；公式位置异常时可尝试跳过，建议先试译含公式的少量页面。"))
                .child(ui::checkbox("处理图形元素", move || s.settings.with(|v| v.pdf.enable_graphic_element_process), move |v| s.settings.update(|s| s.pdf.enable_graphic_element_process = v)))
                .child(ui::caption("默认开启解析阶段的图形元素处理；复杂图形导致兼容问题时可尝试关闭。此选项不等同于翻译图片内的文字。"))
                .child(ui::checkbox("按短行拆分段落", move || s.settings.with(|v| v.pdf.split_short_lines), move |v| s.settings.update(|s| s.pdf.split_short_lines = v)))
                .child(when(move || s.settings.with(|v| v.pdf.split_short_lines), move || {
                    ui::field("短行拆分系数", ui::select("短行拆分系数", vec![("0.5", "0.5"), ("0.6", "0.6"), ("0.8", "0.8（默认）"), ("1", "1.0"), ("1.2", "1.2")],
                        move || s.settings.with(|v| v.pdf.short_line_split_factor.to_string()),
                        move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.pdf.short_line_split_factor = value); } }))
                }))
                .child(ui::caption("短行阈值 = 当前页行长中位数 × 系数。拆分有助于避免短行误合并，也可能使段落和排版变碎，建议先试译少量页面。"))
                .child(ui::checkbox("合并交替行号布局", move || s.settings.with(|v| v.pdf.merge_alternating_line_numbers), move |v| s.settings.update(|s| s.pdf.merge_alternating_line_numbers = v)))
                .child(ui::checkbox("清理段落区域的非公式线条", move || s.settings.with(|v| v.pdf.remove_non_formula_lines), move |v| s.settings.update(|s| s.pdf.remove_non_formula_lines = v)))
                .child(when(move || s.settings.with(|v| v.pdf.remove_non_formula_lines), move || {
                    view().gap_4()
                        .child(ui::field("段落线条重叠阈值", ui::select("段落线条重叠阈值", vec![("0.5", "0.5"), ("0.75", "0.75"), ("0.9", "0.9（默认）"), ("0.95", "0.95"), ("1", "1.0")],
                            move || s.settings.with(|v| v.pdf.non_formula_line_iou_threshold.to_string()),
                            move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.pdf.non_formula_line_iou_threshold = value); } })))
                        .child(ui::field("图表线条保护阈值", ui::select("图表线条保护阈值", vec![("0.5", "0.5"), ("0.75", "0.75"), ("0.9", "0.9（默认）"), ("0.95", "0.95"), ("1", "1.0")],
                            move || s.settings.with(|v| v.pdf.figure_table_protection_threshold.to_string()),
                            move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.pdf.figure_table_protection_threshold = value); } })))
                        .child(ui::caption("清理段落内的装饰线，同时按图表区域保护线条；这不会启用额外的表格文字识别。"))
                }))
                .child(ui::checkbox("关闭富文本翻译", move || s.settings.with(|v| v.pdf.disable_rich_text), move |v| s.settings.update(|s| s.pdf.disable_rich_text = v)))
                .child(ui::checkbox("跳过 PDF 清理步骤", move || s.settings.with(|v| v.pdf.skip_clean), move |v| s.settings.update(|s| s.pdf.skip_clean = v)))
                .child(ui::caption("遇到特殊 PDF 的样式或输出兼容问题时，可分别尝试这两个开关。OCR 兼容模式可能由引擎强制关闭富文本翻译。"))
        }))
}

fn advanced_options(s: Workspace) -> View {
    ui::panel().child(ui::heading("PDF 识别与性能"))
        .child(ui::caption("OCR、页码、双语输出和自动术语提取仅作用于 PDF。Word / EPUB 输出同格式译文，并保留样式与图片。"))
        .child(view().flex_row().gap_4()
            .child(ui::field("OCR 模式", ui::select("OCR 模式", vec![("auto", "自动检测"), ("on", "强制 OCR 兼容模式"), ("off", "关闭 OCR 兼容模式")],
                move || s.settings.with(|v| v.ocr_mode.clone()), move |v| s.settings.update(|s| s.ocr_mode = v.into()))))
            .child(ui::field("每秒请求数", ui::select("每秒请求数", vec![("1", "1"), ("2", "2"), ("4", "4"), ("8", "8"), ("12", "12"), ("20", "20")],
                move || s.settings.with(|v| v.qps.to_string()), move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.qps = value); } })))
            .child(ui::field("并发工作数", ui::select("并发工作数", vec![("1", "1"), ("2", "2"), ("4", "4"), ("8", "8"), ("16", "16"), ("32", "32")],
                move || s.settings.with(|v| v.workers.to_string()), move |v| { if let Ok(value) = v.parse() { s.settings.update(|s| s.workers = value); } }))))
        .child(ui::caption("OCR 使用 BabelDOC 的识别与兼容处理；无法保证所有扫描件均能识别。Word / EPUB 为串行请求，并发设置仅作用于 PDF。"))
}

fn queue(s: Workspace) -> impl IntoElement {
    scroll().flex_1().child(
        view()
            .p(px(32.0))
            .gap_5()
            .child(header(
                "批量队列",
                "按顺序翻译，每份文档使用入队时的配置；重启后队列保持暂停。",
            ))
            .child(
                ui::panel()
                    .gap_3()
                    .child(ui::caption(move || {
                        format!(
                            "等待 {} 份 · {}",
                            s.queue.with(Vec::len),
                            if s.queue_running.get() {
                                "队列正在运行"
                            } else {
                                "队列已暂停"
                            }
                        )
                    }))
                    .child(ui::caption(move || {
                        if s.busy.get() {
                            format!("当前：{}", s.input.get())
                        } else {
                            "当前没有正在处理的任务".into()
                        }
                    }))
                    .child(
                        view()
                            .flex_row()
                            .gap_3()
                            .child(ui::button(
                                "选择更多文档",
                                ButtonKind::Secondary,
                                move || {
                                    s.pick_pdf();
                                    s.page.set(0);
                                },
                            ))
                            .child(
                                ui::button("继续队列", ButtonKind::Primary, move || {
                                    s.resume_queue()
                                })
                                .disabled(move || {
                                    s.queue.with(Vec::is_empty) || s.queue_running.get()
                                }),
                            )
                            .child(
                                ui::button("暂停队列", ButtonKind::Secondary, move || {
                                    s.pause_queue()
                                })
                                .disabled(move || !s.queue_running.get()),
                            )
                            .child(
                                ui::button("清空等待队列", ButtonKind::Quiet, move || {
                                    s.clear_queue()
                                })
                                .disabled(move || s.queue.with(Vec::is_empty)),
                            ),
                    ),
            )
            .child(when(
                move || s.queue.with(Vec::is_empty),
                move || {
                    ui::panel()
                        .child(ui::heading("队列为空"))
                        .child(ui::caption(
                            "可在翻译页多选文档，点击「加入队列」或「开始翻译」。",
                        ))
                },
            ))
            .child(each(
                move || s.queue.get(),
                |job: &crate::model::PendingJob| job.id,
                move |job, _| {
                    let job = job.get_untracked();
                    let id = job.id;
                    ui::panel()
                        .p_4()
                        .gap_2()
                        .child(
                            text(
                                Path::new(&job.input)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                            )
                            .font_weight(FontWeight::MEDIUM),
                        )
                        .child(ui::caption(format!(
                            "{} → {} · {} · 页码 {}",
                            job.settings.lang_in,
                            job.settings.lang_out,
                            job.settings.model,
                            if job.settings.pages.is_empty() {
                                "全部"
                            } else {
                                &job.settings.pages
                            }
                        )))
                        .child(ui::caption(job.input))
                        .child(ui::caption(format!("服务：{}", job.settings.base_url)))
                        .child(ui::button("移出队列", ButtonKind::Quiet, move || {
                            s.remove_queued(id)
                        }))
                },
            )),
    )
}

fn preview(s: Workspace) -> impl IntoElement {
    scroll().flex_1().child(
        view()
            .p(px(24.0))
            .gap_4()
            .child(header("PDF 预览", "在本机渲染页面；预览不会调用模型服务。"))
            .child(ui::caption(move || s.preview_path.get()))
            .child(
                view()
                    .flex_row()
                    .gap_3()
                    .items_center()
                    .child(ui::button("返回翻译", ButtonKind::Quiet, move || {
                        s.page.set(0)
                    }))
                    .child(
                        ui::button("上一页", ButtonKind::Secondary, move || {
                            s.preview(
                                s.preview_path.get_untracked(),
                                s.preview_page.get_untracked().saturating_sub(1),
                            )
                        })
                        .disabled(move || s.preview_busy.get() || s.preview_page.get() <= 1),
                    )
                    .child(ui::caption(move || {
                        format!("{} / {}", s.preview_page.get(), s.preview_pages.get())
                    }))
                    .child(
                        ui::button("下一页", ButtonKind::Secondary, move || {
                            s.preview(
                                s.preview_path.get_untracked(),
                                s.preview_page.get_untracked() + 1,
                            )
                        })
                        .disabled(move || {
                            s.preview_busy.get() || s.preview_page.get() >= s.preview_pages.get()
                        }),
                    )
                    .child(ui::button("缩小", ButtonKind::Quiet, move || {
                        s.zoom.update(|zoom| *zoom = (*zoom - 0.25).max(0.5))
                    }))
                    .child(ui::button("放大", ButtonKind::Quiet, move || {
                        s.zoom.update(|zoom| *zoom = (*zoom + 0.25).min(2.0))
                    }))
                    .child(ui::button("系统打开", ButtonKind::Quiet, move || {
                        s.open(s.preview_path.get_untracked())
                    })),
            )
            .child(when(
                move || s.preview_busy.get(),
                || ui::caption("正在渲染页面…"),
            ))
            .child(when(
                move || !s.preview_image.get().is_empty(),
                move || {
                    image(move || {
                        url::Url::from_file_path(s.preview_image.get())
                            .map(|url| url.to_string())
                            .unwrap_or_default()
                    })
                    .w_full()
                    .h(move || px(700.0 * s.zoom.get()))
                    .object_fit(ResizeMode::Contain)
                    .label("PDF 页面预览")
                },
            )),
    )
}

fn update_settings(s: Workspace) -> View {
    ui::panel()
        .child(ui::heading("版本与更新"))
        .child(ui::caption(concat!(
            "BabelDOC Studio ",
            env!("CARGO_PKG_VERSION"),
            " · nsh 0.8.0"
        )))
        .child(ui::field(
            "更新清单地址",
            ui::input(
                "更新清单地址",
                "https://your-domain/app-update.json",
                move || s.settings.with(|v| v.update_url.clone()),
                move |v| s.settings.update(|s| s.update_url = v.into()),
            ),
        ))
        .child(ui::checkbox(
            "启动时检查更新",
            move || s.settings.with(|v| v.check_updates),
            move |v| s.settings.update(|s| s.check_updates = v),
        ))
        .child(ui::caption(
            "需填写已发布的 HTTPS 更新清单。发现新版本后打开下载页，由你完成安装。",
        ))
        .child(
            view()
                .flex_row()
                .gap_3()
                .child(
                    ui::button("检查更新", ButtonKind::Secondary, move || {
                        s.launch("update")
                    })
                    .disabled(move || s.busy.get()),
                )
                .child(when(
                    move || s.update.get().is_some(),
                    move || {
                        ui::button("打开新版本下载页", ButtonKind::Primary, move || {
                            s.open_update()
                        })
                    },
                )),
        )
}
