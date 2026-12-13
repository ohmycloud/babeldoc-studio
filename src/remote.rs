//! Network client shared by mobile, browser and desktop NSH hosts.
use crate::{
    provider::Provider,
    ui::{self, ButtonKind},
};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Copy)]
struct Client {
    server: Signal<String>,
    token: Signal<String>,
    base: Signal<String>,
    model: Signal<String>,
    key: Signal<String>,
    pages: Signal<String>,
    language: Signal<String>,
    terms: Signal<bool>,
    name: Signal<String>,
    file: Stored<Vec<u8>>,
    job: Signal<String>,
    status: Signal<String>,
    busy: Signal<bool>,
    files: Signal<Vec<String>>,
}

impl Client {
    fn new() -> Self {
        Self {
            server: signal("http://127.0.0.1:8787".into()),
            token: signal(String::new()),
            base: signal(Provider::LocalQwen.base_url().into()),
            model: signal(Provider::LocalQwen.default_model().into()),
            key: signal(String::new()),
            pages: signal(String::new()),
            language: signal("zh".into()),
            terms: signal(false),
            name: signal(String::new()),
            file: stored(Vec::new()),
            job: signal(String::new()),
            status: signal("连接你的电脑或服务器，文档将在该服务中处理。".into()),
            busy: signal(false),
            files: signal(Vec::new()),
        }
    }
    async fn request(self, path: &str, data: Option<Value>) -> Result<Value, String> {
        let url = format!(
            "{}{path}",
            self.server.get_untracked().trim_end_matches('/')
        );
        let request = if let Some(data) = data {
            HttpRequest::post(url, data.to_string()).header("Content-Type", "application/json")
        } else {
            HttpRequest::get(url)
        };
        let response = fetch(request.header(
            "Authorization",
            format!("Bearer {}", self.token.get_untracked()),
        ))
        .await?;
        let data: Value =
            serde_json::from_str(&response.text()).map_err(|_| "服务响应格式无效".to_owned())?;
        if !response.ok() {
            return Err(data["error"].as_str().unwrap_or("请求失败").to_owned());
        }
        Ok(data)
    }
    fn upload_file(self, name: String, bytes: Vec<u8>) {
        if bytes.len() > 100 * 1024 * 1024 {
            self.status.set("文档不能超过 100 MB".into());
            return;
        }
        self.name.set(name);
        self.file.replace(bytes);
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn choose(self) {
        let answer = pick_paths(nsh_core::file_dialog::OpenDialog::files().filter(
            nsh_core::file_dialog::FileFilter::new("书籍文档", ["pdf", "docx", "epub"]),
        ));
        spawn(async move {
            match answer.await {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        if std::fs::metadata(path).is_ok_and(|meta| meta.len() > 100 * 1024 * 1024)
                        {
                            self.status.set("文档不能超过 100 MB".into());
                            return;
                        }
                        match std::fs::read(path) {
                            Ok(bytes) => self.upload_file(
                                path.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into(),
                                bytes,
                            ),
                            Err(error) => self.status.set(error.to_string()),
                        }
                    }
                }
                Err(error) => self.status.set(error),
                _ => {}
            }
        });
    }
    #[cfg(target_arch = "wasm32")]
    fn choose(self) {
        use wasm_bindgen::{JsCast, closure::Closure};
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let Ok(element) = document.create_element("input") else {
            return;
        };
        let Ok(input) = element.dyn_into::<web_sys::HtmlInputElement>() else {
            return;
        };
        input.set_type("file");
        input.set_accept(".pdf,.docx,.epub");
        // DOM callbacks run outside NSH's reactive graph. Resolve a promise here;
        // read files and update signals only from the engine-owned task below.
        let mut callback = None;
        let selected = input.clone();
        let selection = js_sys::Promise::new(&mut |resolve, _reject| {
            let selected = selected.clone();
            callback = Some(Closure::<dyn FnMut()>::new(move || {
                let value = selected
                    .files()
                    .and_then(|files| files.get(0))
                    .map(wasm_bindgen::JsValue::from)
                    .unwrap_or(wasm_bindgen::JsValue::UNDEFINED);
                let _ = resolve.call1(&wasm_bindgen::JsValue::NULL, &value);
            }));
        });
        let Some(callback) = callback else {
            return;
        };
        input.set_onchange(Some(callback.as_ref().unchecked_ref()));
        input.set_oncancel(Some(callback.as_ref().unchecked_ref()));
        input.click();
        spawn(async move {
            let selection = wasm_bindgen_futures::JsFuture::from(selection).await;
            input.set_onchange(None);
            input.set_oncancel(None);
            drop(callback);
            let Ok(value) = selection else {
                return;
            };
            let Ok(file) = value.dyn_into::<web_sys::File>() else {
                return;
            };
            if file.size() > 100.0 * 1024.0 * 1024.0 {
                self.status.set("文档不能超过 100 MB".into());
                return;
            }
            match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                Ok(buffer) => {
                    self.upload_file(file.name(), js_sys::Uint8Array::new(&buffer).to_vec())
                }
                Err(_) => self.status.set("无法读取文档".into()),
            }
        });
    }

    fn start(self) {
        if self.busy.get_untracked() {
            return;
        }
        if self.name.get_untracked().is_empty() {
            self.status.set("请先选择文档".into());
            return;
        }
        if Provider::for_url(&self.base.get_untracked()).requires_key()
            && self.key.get_untracked().is_empty()
        {
            self.status.set("请填写模型服务的 API Key".into());
            return;
        }
        self.busy.set(true);
        self.job.set(String::new());
        self.files.set(Vec::new());
        self.status.set("正在上传文档…".into());
        spawn(async move {
            if let Err(error) = self.translate().await {
                self.status.set(error);
            }
            self.busy.set(false);
        });
    }
    async fn translate(self) -> Result<(), String> {
        let name: String =
            url::form_urlencoded::byte_serialize(self.name.get_untracked().as_bytes()).collect();
        let response = fetch(
            HttpRequest::post(
                format!(
                    "{}/uploads?name={name}",
                    self.server.get_untracked().trim_end_matches('/')
                ),
                self.file.with(|bytes| bytes.clone()),
            )
            .header(
                "Authorization",
                format!("Bearer {}", self.token.get_untracked()),
            ),
        )
        .await?;
        let upload: Value = serde_json::from_str(&response.text()).map_err(|_| "上传响应无效")?;
        if !response.ok() {
            return Err(upload["error"].as_str().unwrap_or("上传失败").into());
        }
        let result = self.request("/jobs", Some(json!({"upload": upload["upload"], "api_key": self.key.get_untracked(),
            "settings": {"base_url": self.base.get_untracked(), "model": self.model.get_untracked(),
                "lang_in": "en", "lang_out": self.language.get_untracked(), "pages": self.pages.get_untracked(),
                "output": "both", "auto_glossary": self.terms.get_untracked(), "workers": 1, "qps": 1,
                "reasoning": "", "thinking": "", "extra_body": Provider::for_url(&self.base.get_untracked()).default_extra_body(), "pdf": {"max_pages_per_part": 30}}}))).await?;
        let id = result["id"].as_str().ok_or("任务编号无效")?.to_owned();
        self.job.set(id.clone());
        loop {
            let result = self.request(&format!("/jobs/{id}"), None).await?;
            self.status.set(format!(
                "{} · {:.0}%",
                result["stage"].as_str().unwrap_or("正在处理"),
                result["progress"].as_f64().unwrap_or(0.0)
            ));
            if result["status"] != "running" {
                self.files.set(
                    result["files"]
                        .as_array()
                        .map(|files| {
                            files
                                .iter()
                                .filter_map(|f| f.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                );
                break;
            }
            timer(Duration::from_secs(2)).await;
        }
        Ok(())
    }
}

/// Mobile and web use the same NSH component and translation gateway protocol.
#[component]
pub fn RemoteApp() -> impl IntoElement {
    let c = Client::new();
    nsh_core::element::desktop::window().id("main").title("BabelDOC Studio").content(move || {
        scroll().flex_1().child(view().p_5().pt(px(56.0)).gap_4()
            .child(ui::heading("BabelDOC Studio"))
            .child(ui::caption("文档翻译 · 连接电脑或服务器"))
            .child(ui::field("翻译服务地址", ui::input("翻译服务地址", "https://your-server.example", move || c.server.get(), move |v| c.server.set(v.into()))))
            .child(ui::field("服务令牌", ui::input("服务令牌", "仅在本次会话保留", move || c.token.get(), move |v| c.token.set(v.into())).masked(true)))
            .child(ui::button("检查服务连接", ButtonKind::Quiet, move || { spawn(async move { c.status.set(match c.request("/health", None).await { Ok(_) => "连接成功".into(), Err(error) => error }); }); }))
            .child(ui::field("模型服务", ui::provider_select("模型服务", move || Provider::for_url(&c.base.get()).id().into(), move |id| { let p = Provider::from_id(id); c.base.set(p.base_url().into()); c.model.set(p.default_model().into()); c.key.set(String::new()); })))
            .child(ui::field("模型 API 地址", ui::input("模型 API 地址", "服务端可访问的模型地址", move || c.base.get(), move |v| c.base.set(v.into()))))
            .child(ui::field("模型名称", ui::input("模型名称", "model ID", move || c.model.get(), move |v| c.model.set(v.into()))))
            .child(ui::field("模型 API Key", ui::input("模型 API Key", "本地服务可留空", move || c.key.get(), move |v| c.key.set(v.into())).masked(true)))
            .child(ui::caption(move || if Provider::for_url(&c.base.get()).is_local() { "请先在翻译服务器上启动本地模型服务。" } else { "填写所选服务的开发者 API Key 和模型 ID。" }))
            .child(ui::caption(move || if Provider::for_url(&c.base.get()).is_local() { "本地模型运行在翻译服务器上。" } else { "模型请求由翻译服务器发送。" }))
            .child(ui::caption("模型地址中的 localhost 指翻译服务器；文档和 API Key 会发送到上方配置的翻译服务。"))
            .child(ui::button("选择 PDF / Word / EPUB", ButtonKind::Secondary, move || c.choose()).disabled(move || c.busy.get()))
            .child(ui::caption(move || c.name.get()))
            .child(ui::field("页码范围", ui::input("页码范围", "全部，或 2-5", move || c.pages.get(), move |v| c.pages.set(v.into()))))
            .child(ui::field("目标语言", ui::input("目标语言", "zh / en / ja", move || c.language.get(), move |v| c.language.set(v.into()))))
            .child(ui::checkbox("自动提取术语（增加模型请求）", move || c.terms.get(), move |v| c.terms.set(v)))
            .child(ui::button("开始翻译", ButtonKind::Primary, move || c.start()).disabled(move || c.busy.get()))
            .child(ui::button("取消翻译", ButtonKind::Secondary, move || { spawn(async move { if let Err(error) = c.request("/cancel", Some(json!({"id": c.job.get_untracked()}))).await { c.status.set(error); } }); }).disabled(move || !c.busy.get() || c.job.get().is_empty()))
            .child(ui::caption(move || c.status.get()))
            .child(each(move || c.files.get(), |name| name.clone(), move |name, index| {
                ui::button(move || name.get(), ButtonKind::Secondary, move || { spawn(async move {
                    match c.request("/downloads", Some(json!({"id": c.job.get_untracked(), "index": index.get_untracked()}))).await {
                        Ok(data) => { if let Some(path) = data["path"].as_str() { let _ = open_url(format!("{}{path}", c.server.get_untracked().trim_end_matches('/'))).await; } },
                        Err(error) => c.status.set(error),
                    }
                }); })
            })))
    })
}
