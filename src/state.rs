use crate::{
    model::{self, Job, JobStatus, PendingJob, Settings, TermSettings},
    persistence::{self, Saved},
    provider::{self, Credentials, Provider},
    worker::{self, Event, Request, Running},
};
use nsh_core::prelude::*;
use std::{path::Path, sync::mpsc::TryRecvError, time::Duration};

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub settings: Signal<Settings>,
    pub api_key: Signal<String>,
    pub term_api_key: Signal<String>,
    pub available_models: Signal<Vec<String>>,
    credentials: Stored<Credentials>,
    term_credentials: Stored<Credentials>,
    pub input: Signal<String>,
    pub selected: Signal<Vec<String>>,
    pub jobs: Signal<Vec<Job>>,
    pub queue: Signal<Vec<PendingJob>>,
    pub queue_running: Signal<bool>,
    pub page: Signal<u32>,
    pub busy: Signal<bool>,
    pub cancelling: Signal<bool>,
    pub progress: Signal<f32>,
    pub stage: Signal<String>,
    pub notice: Signal<String>,
    pub error: Signal<bool>,
    pub engine: Signal<String>,
    pub result: Signal<Vec<String>>,
    pub preview_path: Signal<String>,
    pub preview_image: Signal<String>,
    pub preview_page: Signal<u32>,
    pub preview_pages: Signal<u32>,
    pub preview_busy: Signal<bool>,
    pub zoom: Signal<f32>,
    pub update: Signal<Option<(String, String)>>,
    active_job: Stored<Option<u64>>,
    action: Stored<Option<&'static str>>,
    running: Stored<Option<Running>>,
    preview_worker: Stored<Option<Running>>,
    preview_dir: Stored<Option<std::path::PathBuf>>,
    persistent: bool,
}

impl Workspace {
    pub fn new(saved: Saved) -> Self {
        Self::create(saved, true)
    }

    #[cfg(test)]
    pub fn isolated(saved: Saved) -> Self {
        Self::create(saved, false)
    }

    fn create(saved: Saved, persistent: bool) -> Self {
        let auto_update = saved.settings.check_updates && !saved.settings.update_url.is_empty();
        let state = Self {
            settings: signal(saved.settings),
            api_key: signal(String::new()),
            term_api_key: signal(String::new()),
            available_models: signal(Vec::new()),
            credentials: stored(Credentials::default()),
            term_credentials: stored(Credentials::default()),
            input: signal(String::new()),
            selected: signal(Vec::new()),
            jobs: signal(saved.jobs),
            queue: signal(saved.queue),
            queue_running: signal(false),
            page: signal(0),
            busy: signal(false),
            cancelling: signal(false),
            progress: signal(0.0),
            stage: signal("等待选择文档".into()),
            notice: signal(String::new()),
            error: signal(false),
            engine: signal("尚未检查引擎".into()),
            result: signal(Vec::new()),
            active_job: stored(None),
            action: stored(None),
            running: stored(None),
            preview_worker: stored(None),
            preview_dir: stored(None),
            preview_path: signal(String::new()),
            preview_image: signal(String::new()),
            preview_page: signal(1),
            preview_pages: signal(0),
            preview_busy: signal(false),
            zoom: signal(1.0),
            update: signal(None),
            persistent,
        };
        set_interval(Duration::from_millis(100), move || state.poll());
        cleanup(move || {
            state.running.try_with(|worker| {
                worker.take();
            });
            state.preview_worker.try_with(|worker| {
                worker.take();
            });
            state.preview_dir.try_with(|path| {
                if let Some(path) = path.take() {
                    let _ = std::fs::remove_dir_all(path);
                }
            });
        });
        if auto_update {
            state.launch("update");
        }
        state
    }

    pub fn message(self, message: impl Into<String>, error: bool) {
        self.notice.set(message.into());
        self.error.set(error);
    }

    pub fn set_service(self, base_url: &str) {
        let old = self.settings.get_untracked();
        let key = self.api_key.get_untracked();
        self.credentials
            .with(|keys| keys.remember(&old.base_url, &key));
        let key = self.credentials.with(|keys| keys.for_url(base_url));
        self.api_key.set(key);
        self.available_models.set(Vec::new());
        self.settings
            .update(|settings| settings.base_url = base_url.into());
    }

    pub fn set_api_key(self, key: &str) {
        self.api_key.set(key.into());
        self.settings.with(|settings| {
            self.credentials
                .with(|keys| keys.remember(&settings.base_url, key))
        });
    }

    fn credential_for(self, settings: &Settings) -> String {
        if self.settings.with(|current| {
            provider::endpoint(&current.base_url) == provider::endpoint(&settings.base_url)
        }) {
            self.api_key.get_untracked()
        } else {
            self.credentials
                .with(|keys| keys.for_url(&settings.base_url))
        }
    }

    pub fn select_provider(self, id: &str) {
        if self.busy.get_untracked() {
            return;
        }
        let provider = Provider::from_id(id);
        let current = self.settings.with(|s| Provider::for_url(&s.base_url));
        if provider == current {
            return;
        }
        if provider == Provider::Custom {
            self.set_service("");
        } else {
            self.set_service(provider.base_url());
        }
        self.settings.update(|settings| {
            settings.model = provider.default_model().into();
            settings.json_mode = true;
            settings.send_temperature = true;
            settings.temperature = 0.0;
            settings.request_timeout_seconds = None;
            settings.reasoning.clear();
            settings.thinking.clear();
            settings.extra_body = provider.default_extra_body().into();
            settings.qps = if provider.is_local() { 1 } else { 2 };
            settings.workers = if provider.is_local() { 1 } else { 4 };
        });
        self.message(
            if provider.is_local() {
                "已选择本地模型，请启动对应服务后读取模型列表或测试翻译"
            } else {
                "已切换服务商，请选择模型并填写此服务的 API Key；不会自动发送请求"
            },
            false,
        );
    }

    pub fn set_term_enabled(self, enabled: bool) {
        if enabled {
            self.settings
                .update(|settings| settings.term = Some(TermSettings::from_main(settings)));
            let url = self.settings.with(|s| {
                s.term
                    .as_ref()
                    .map(|t| t.base_url.clone())
                    .unwrap_or_default()
            });
            self.term_api_key
                .set(self.term_credentials.with(|keys| keys.for_url(&url)));
        } else {
            self.settings.update(|s| s.term = None);
            self.term_api_key.set(String::new());
        }
    }

    pub fn term_settings(self) -> TermSettings {
        self.settings.with(|s| s.term.clone().unwrap_or_default())
    }

    pub fn update_term(self, edit: impl FnOnce(&mut TermSettings)) {
        self.settings.update(|s| {
            if let Some(term) = &mut s.term {
                edit(term);
            }
        });
    }

    pub fn set_term_service(self, base_url: &str) {
        let old = self.term_settings();
        self.term_credentials
            .with(|keys| keys.remember(&old.base_url, &self.term_api_key.get_untracked()));
        self.term_api_key
            .set(self.term_credentials.with(|keys| keys.for_url(base_url)));
        self.update_term(|t| t.base_url = base_url.into());
    }

    pub fn select_term_provider(self, id: &str) {
        let provider = Provider::from_id(id);
        if Provider::for_url(&self.term_settings().base_url) == provider {
            return;
        }
        self.set_term_service(provider.base_url());
        self.update_term(|t| {
            t.model = provider.default_model().into();
            t.reasoning.clear();
            t.thinking.clear();
            t.extra_body = provider.default_extra_body().into();
            t.json_mode = true;
            t.send_temperature = true;
            t.temperature = 0.0;
            t.request_timeout_seconds = None;
            t.workers = if provider.is_local() { 1 } else { 4 };
        });
    }

    pub fn set_term_key(self, key: &str) {
        self.term_api_key.set(key.into());
        self.term_credentials
            .with(|keys| keys.remember(&self.term_settings().base_url, key));
    }

    fn term_key_for(self, settings: &Settings) -> String {
        let Some(term) = &settings.term else {
            return String::new();
        };
        let key = if self.settings.with(|s| {
            s.term.as_ref().is_some_and(|t| {
                provider::endpoint(&t.base_url) == provider::endpoint(&term.base_url)
            })
        }) {
            self.term_api_key.get_untracked()
        } else {
            self.term_credentials
                .with(|keys| keys.for_url(&term.base_url))
        };
        if key.is_empty()
            && provider::endpoint(&term.base_url) == provider::endpoint(&settings.base_url)
        {
            self.credential_for(settings)
        } else {
            key
        }
    }

    pub fn pick_glossaries(self) {
        let picked = pick_paths(
            nsh_core::file_dialog::OpenDialog::files()
                .multiple(true)
                .filter(nsh_core::file_dialog::FileFilter::new(
                    "CSV 术语表",
                    ["csv"],
                )),
        );
        spawn(async move {
            match picked.await {
                Ok(Some(paths)) => self.settings.update(|s| {
                    for path in paths {
                        let path = path.to_string_lossy().into_owned();
                        if !s.glossary_files.contains(&path) {
                            s.glossary_files.push(path);
                        }
                    }
                }),
                Ok(None) => {}
                Err(error) => self.message(format!("无法选择术语表：{error}"), true),
            }
        });
    }

    fn receive_models(self, base_url: &str, models: Vec<String>) {
        let current = self
            .settings
            .with(|settings| settings.base_url.trim().trim_end_matches('/') == base_url);
        if !current {
            self.message("服务地址已更改，请重新读取模型列表", false);
            return;
        }
        if let Some(first) = models.first() {
            self.settings.update(|settings| {
                // Cloud lists also include embedding/audio models without chat support.
                if settings.model.trim().is_empty()
                    && Provider::for_url(&settings.base_url).is_local()
                {
                    settings.model.clone_from(first);
                }
            });
        }
        let message = if models.is_empty() {
            "服务没有返回模型。使用 Ollama 时，请先下载模型，再点击读取模型列表。".into()
        } else {
            format!(
                "已发现 {} 个模型，可从列表选择；也可以手动填写模型名称",
                models.len()
            )
        };
        self.available_models.set(models);
        self.message(message, false);
    }

    pub fn save(self) {
        match persistence::save(
            self.settings.get_untracked(),
            self.jobs.get_untracked(),
            self.queue.get_untracked(),
        ) {
            Ok(()) => self.message("设置已保存，API 密钥仅用于当前会话", false),
            Err(error) => self.message(format!("保存失败：{error:#}"), true),
        }
    }

    pub fn pick_pdf(self) {
        let picked = pick_paths(
            nsh_core::file_dialog::OpenDialog::files()
                .multiple(true)
                .filter(nsh_core::file_dialog::FileFilter::new(
                    "书籍与文档",
                    ["pdf", "docx", "epub"],
                )),
        );
        spawn(async move {
            match picked.await {
                Ok(Some(paths)) => self.select_documents(
                    paths
                        .into_iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect(),
                ),
                Ok(None) => {}
                Err(error) => self.message(format!("无法选择文件：{error}"), true),
            }
        });
    }

    pub fn select_pdf(self, path: String) {
        self.select_documents(vec![path]);
    }

    pub fn select_documents(self, paths: Vec<String>) {
        if paths.iter().any(|path| !model::supported_document(path)) {
            self.message("请选择 PDF、DOCX 或 EPUB 文档", true);
            return;
        }
        let mut unique = Vec::new();
        for path in paths {
            if !unique.contains(&path) {
                unique.push(path);
            }
        }
        if unique.is_empty() {
            return;
        }
        if !self.busy.get_untracked() {
            self.input.set(unique[0].clone());
            self.result.set(Vec::new());
            self.progress.set(0.0);
            self.stage.set("文档已就绪".into());
        }
        self.selected.set(unique);
        self.message("", false);
    }

    pub fn pick_output(self) {
        let picked = pick_paths(nsh_core::file_dialog::OpenDialog::folders());
        spawn(async move {
            match picked.await {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        self.settings
                            .update(|s| s.output_dir = path.to_string_lossy().into_owned());
                    }
                }
                Ok(None) => {}
                Err(error) => self.message(format!("无法选择文件夹：{error}"), true),
            }
        });
    }

    fn next_id(self) -> u64 {
        self.jobs
            .with(|jobs| jobs.iter().map(|job| job.id).max().unwrap_or(0))
            .max(
                self.queue
                    .with(|jobs| jobs.iter().map(|job| job.id).max().unwrap_or(0)),
            )
            .saturating_add(1)
            .max(model::timestamp())
    }

    pub fn enqueue(self) {
        let paths = self.selected.get_untracked();
        if paths.is_empty() {
            self.message("请先选择一份 PDF 文档，或 DOCX / EPUB 文档", true);
            return;
        }
        let settings = self.settings.get_untracked();
        for path in &paths {
            if let Err(error) = model::validate_translation(&settings, path) {
                self.message(
                    format!(
                        "{}：{error:#}",
                        Path::new(path)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                    ),
                    true,
                );
                return;
            }
        }
        let count = paths.len();
        for input in paths {
            let id = self.next_id();
            self.queue.update(|queue| {
                queue.push(PendingJob {
                    id,
                    input,
                    settings: settings.clone(),
                })
            });
        }
        self.persist();
        self.message(format!("已将 {count} 份文档加入队列，配置已保存"), false);
    }

    pub fn resume_queue(self) {
        self.queue_running.set(true);
        if !self.busy.get_untracked() {
            self.start_next();
        }
    }

    pub fn pause_queue(self) {
        self.queue_running.set(false);
        self.message("队列已暂停，当前任务会继续完成", false);
    }

    pub fn remove_queued(self, id: u64) {
        self.queue.update(|q| q.retain(|job| job.id != id));
        self.persist();
        self.message("已移出等待队列", false);
    }

    pub fn clear_queue(self) {
        self.queue.set(Vec::new());
        self.queue_running.set(false);
        self.persist();
        self.message("等待队列已清空", false);
    }

    pub fn use_bundled_engine(self) {
        if let Some(python) = model::bundled_python() {
            self.settings
                .update(|settings| settings.python = python.to_string_lossy().into_owned());
            self.message("已选择内置 Python 引擎", false);
        } else {
            self.message("当前开发构建未打包内置引擎，请运行打包脚本", true);
        }
    }

    pub fn retry(self, job: Job) {
        let id = self.next_id();
        self.queue.update(|queue| {
            queue.push(PendingJob {
                id,
                input: job.input,
                settings: job
                    .settings
                    .unwrap_or_else(|| self.settings.get_untracked()),
            })
        });
        self.persist();
        self.page.set(3);
        self.message("已加入队列；使用原任务配置及对应服务地址的会话密钥", false);
    }

    pub fn launch(self, action: &'static str) {
        if action == "translate" {
            let old_len = self.queue.with(Vec::len);
            self.enqueue();
            if self.queue.with(Vec::len) > old_len {
                self.resume_queue();
            }
            return;
        }
        if self.busy.get_untracked() {
            return;
        }
        let settings = self.settings.get_untracked();
        let (settings, api_key) = if action == "term_connection" {
            let Some(term) = &settings.term else {
                self.message("请先启用独立术语提取模型", true);
                return;
            };
            (term.apply_to(&settings), self.term_key_for(&settings))
        } else {
            (settings.clone(), self.credential_for(&settings))
        };
        let validation = if action == "models" {
            model::validate_service(&settings)
        } else if matches!(action, "connection" | "term_connection") {
            model::validate_connection(&settings)
        } else if !Path::new(&settings.python).is_file() {
            Err(anyhow::anyhow!(
                "请先安装引擎，或填写已有 Python 的完整路径"
            ))
        } else {
            Ok(())
        };
        if let Err(error) = validation {
            self.message(format!("{error:#}"), true);
            return;
        }
        if matches!(action, "models" | "connection" | "term_connection")
            && Provider::for_url(&settings.base_url).requires_key()
            && api_key.trim().is_empty()
        {
            self.message("请填写当前服务商的 API Key", true);
            return;
        }
        let request = Request {
            action: if action == "term_connection" {
                "connection"
            } else {
                action
            },
            settings,
            input: String::new(),
            job_output: String::new(),
            api_key,
            term_api_key: String::new(),
            page: 1,
        };
        match worker::start(request) {
            Ok(running) => {
                self.running.replace(Some(running));
                self.busy.set(true);
                self.action.replace(Some(action));
                self.message(
                    if action == "models" {
                        "正在读取模型列表…"
                    } else {
                        "正在检查，请稍候…"
                    },
                    false,
                );
            }
            Err(error) => self.message(format!("启动失败：{error:#}"), true),
        }
    }

    fn start_next(self) {
        if self.busy.get_untracked() || !self.queue_running.get_untracked() {
            return;
        }
        let next = self.queue.with(|queue| queue.first().cloned());
        let Some(job) = next else {
            self.queue_running.set(false);
            return;
        };
        let api_key = self.credential_for(&job.settings);
        let term_api_key = self.term_key_for(&job.settings);
        if Path::new(&job.input).is_file()
            && Provider::for_url(&job.settings.base_url).requires_key()
            && api_key.trim().is_empty()
        {
            self.queue_running.set(false);
            self.message(
                format!(
                    "队列已暂停：请在设置中为 {} 填写对应的 API Key，再继续队列",
                    job.settings.base_url
                ),
                true,
            );
            return;
        }
        let pdf = Path::new(&job.input)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf"));
        if pdf
            && job.settings.auto_glossary
            && let Some(term) = &job.settings.term
            && Provider::for_url(&term.base_url).requires_key()
            && term_api_key.trim().is_empty()
        {
            self.queue_running.set(false);
            self.message(
                format!(
                    "队列已暂停：请为术语提取服务 {} 填写 API Key",
                    term.base_url
                ),
                true,
            );
            return;
        }
        self.queue.update(|queue| {
            queue.remove(0);
        });
        let output = Path::new(&job.settings.output_dir).join(format!("translation-{}", job.id));
        let request = Request {
            action: "translate",
            settings: job.settings.clone(),
            input: job.input.clone(),
            job_output: output.to_string_lossy().into_owned(),
            api_key,
            term_api_key,
            page: 1,
        };
        self.active_job.replace(Some(job.id));
        self.action.replace(Some("translate"));
        self.input.set(job.input.clone());
        self.progress.set(0.0);
        self.result.set(Vec::new());
        self.cancelling.set(false);
        self.stage.set(format!(
            "正在启动 · {}",
            Path::new(&job.input)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
        ));
        self.jobs.update(|jobs| {
            jobs.insert(
                0,
                Job {
                    id: job.id,
                    input: job.input.clone(),
                    output_dir: output.to_string_lossy().into_owned(),
                    status: JobStatus::Running,
                    files: Vec::new(),
                    message: "正在启动".into(),
                    settings: Some(job.settings.clone()),
                },
            );
            jobs.truncate(30);
        });
        self.persist();
        if let Err(error) = model::validate_translation(&job.settings, &job.input) {
            self.message(format!("{error:#}"), true);
            self.finish(JobStatus::Failed, error.to_string(), Vec::new());
            return;
        }
        match worker::start(request) {
            Ok(running) => {
                self.running.replace(Some(running));
                self.busy.set(true);
                self.message("", false);
            }
            Err(error) => {
                self.message(format!("启动失败：{error:#}"), true);
                self.finish(JobStatus::Failed, error.to_string(), Vec::new());
            }
        }
    }

    pub fn cancel(self) {
        self.queue_running.set(false);
        self.running.with(|running| {
            if let Some(running) = running {
                running.cancel();
            }
        });
        self.cancelling.set(true);
        self.message("正在取消当前任务，队列已暂停…", false);
    }

    fn persist(self) {
        if !self.persistent {
            return;
        }
        if let Err(error) = persistence::save(
            self.settings.get_untracked(),
            self.jobs.get_untracked(),
            self.queue.get_untracked(),
        ) {
            self.message(format!("无法保存任务记录：{error:#}"), true);
        }
    }

    fn finish(self, status: JobStatus, message: String, files: Vec<String>) {
        if let Some(id) = self.active_job.replace(None) {
            self.jobs.update(|jobs| {
                if let Some(job) = jobs.iter_mut().find(|job| job.id == id) {
                    job.status = status;
                    job.message = message;
                    job.files = files;
                }
            });
        }
        self.busy.set(false);
        self.cancelling.set(false);
        self.running.replace(None);
        self.action.replace(None);
        self.persist();
    }

    pub fn preview(self, path: String, page: u32) {
        if !Path::new(&path)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
        {
            self.open(path);
            return;
        }
        self.preview_worker.replace(None);
        self.message("", false);
        if path != self.preview_path.get_untracked() {
            self.preview_pages.set(0);
            self.zoom.set(1.0);
        }
        if let Some(old) = self.preview_dir.replace(None) {
            let _ = std::fs::remove_dir_all(old);
        }
        let dir = std::env::temp_dir().join(format!(
            "babeldoc-preview-{}-{}",
            std::process::id(),
            model::timestamp()
        ));
        self.preview_dir.replace(Some(dir.clone()));
        self.preview_busy.set(true);
        self.preview_image.set(String::new());
        self.preview_path.set(path.clone());
        self.preview_page.set(page);
        self.page.set(4);
        let request = Request {
            action: "preview",
            settings: self.settings.get_untracked(),
            input: path,
            job_output: dir.to_string_lossy().into_owned(),
            api_key: String::new(),
            term_api_key: String::new(),
            page,
        };
        match worker::start(request) {
            Ok(running) => {
                self.preview_worker.replace(Some(running));
            }
            Err(error) => {
                self.preview_busy.set(false);
                self.message(format!("无法预览：{error:#}"), true);
            }
        }
    }

    pub fn preview_selected(self) {
        if let Some(path) = self.selected.with(|files| files.first().cloned()) {
            self.preview(path, 1);
        }
    }

    fn poll_preview(self) {
        let (events, disconnected) = collect_events(self.preview_worker);
        let mut finished = false;
        for event in events {
            match event {
                Event::Preview { image, pages, page } => {
                    self.preview_image.set(image);
                    self.preview_pages.set(pages);
                    self.preview_page.set(page);
                    finished = true;
                }
                Event::Error { message } => {
                    self.message(format!("预览失败：{message}"), true);
                    finished = true;
                }
                Event::Cancelled => {
                    finished = true;
                }
                _ => {}
            }
        }
        if finished || disconnected {
            self.preview_busy.set(false);
            self.preview_worker.replace(None);
        }
    }

    fn poll(self) {
        self.poll_preview();
        let (events, disconnected) = collect_events(self.running);
        for event in events {
            match event {
                Event::Progress {
                    stage,
                    progress,
                    current,
                    total,
                } => {
                    self.stage.set(if total > 0 {
                        format!("{stage} · {current}/{total}")
                    } else {
                        stage
                    });
                    if let Some(progress) = progress.filter(|p| p.is_finite()) {
                        self.progress
                            .update(|value| *value = value.max(progress.clamp(0.0, 99.0)));
                    }
                }
                Event::Result { files, message } => {
                    self.progress.set(100.0);
                    self.stage.set("翻译完成".into());
                    self.result.set(files.clone());
                    self.message(&message, false);
                    self.finish(JobStatus::Succeeded, message, files);
                }
                Event::Checked { message } => {
                    if self.action.with(|value| *value) == Some("check") {
                        self.engine.set(message.clone());
                    }
                    self.message(&message, false);
                    self.finish(JobStatus::Succeeded, message, Vec::new());
                }
                Event::Models { base_url, models } => {
                    self.receive_models(&base_url, models);
                    self.finish(JobStatus::Succeeded, String::new(), Vec::new());
                }
                Event::Update { version, url } => {
                    self.update.set(Some((version.clone(), url)));
                    self.message(format!("发现新版本 {version}，可在设置中打开下载页"), false);
                    self.finish(JobStatus::Succeeded, String::new(), Vec::new());
                }
                Event::Error { message } => {
                    self.stage.set("任务失败".into());
                    self.message(&message, true);
                    self.finish(JobStatus::Failed, message, Vec::new());
                }
                Event::Cancelled => {
                    self.stage.set("已取消".into());
                    self.message("任务已取消，队列已暂停", false);
                    self.finish(JobStatus::Cancelled, "用户取消".into(), Vec::new());
                }
                Event::Preview { .. } => {}
            }
        }
        if disconnected && self.busy.get_untracked() {
            self.message("翻译工作线程意外结束，请重试", true);
            self.finish(JobStatus::Failed, "工作线程意外结束".into(), Vec::new());
        }
        self.start_next();
    }

    pub fn open_update(self) {
        if let Some((_, url)) = self.update.get_untracked() {
            spawn(async move {
                let _ = open_url(url).await;
            });
        }
    }

    pub fn open_qwen_launcher(self) {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources/start-qwen.command")));
        let path = bundled
            .filter(|path| path.is_file())
            .unwrap_or_else(|| Path::new(model::PROJECT_ROOT).join("scripts/start-qwen.command"));
        self.open(path.to_string_lossy().into_owned());
    }

    pub fn open(self, path: String) {
        spawn(async move {
            if let Err(error) = open_path(path).await {
                self.message(format!("无法打开文件：{error}"), true);
            }
        });
    }
}

fn collect_events(running: Stored<Option<Running>>) -> (Vec<Event>, bool) {
    running.with(|running| {
        let Some(running) = running else {
            return (Vec::new(), false);
        };
        let mut events = Vec::new();
        loop {
            match running.events.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) => return (events, false),
                Err(TryRecvError::Disconnected) => return (events, true),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    #[component]
    fn TermCredentialFixture() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let s = Workspace::isolated(Saved::default());
            s.set_api_key("main-key");
            s.set_term_enabled(true);
            let original = s.settings.get_untracked();
            view()
                .child(text(move || {
                    let _current_term_key = s.term_api_key.get();
                    format!(
                        "main={}；term={}；original={}",
                        s.api_key.get(),
                        s.term_key_for(&s.settings.get()),
                        s.term_key_for(&original)
                    )
                }))
                .child(crate::ui::button(
                    "独立密钥",
                    crate::ui::ButtonKind::Secondary,
                    move || s.set_term_key("term-key"),
                ))
                .child(crate::ui::button(
                    "另一术语服务",
                    crate::ui::ButtonKind::Secondary,
                    move || s.select_term_provider("deepseek"),
                ))
                .child(crate::ui::button(
                    "回到原术语服务",
                    crate::ui::ButtonKind::Secondary,
                    move || s.set_term_service(Provider::OpenAi.base_url()),
                ))
        })
    }

    #[test]
    fn term_credentials_can_override_the_same_endpoint_without_crossing_services()
    -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<TermCredentialFixture>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("main=main-key；term=main-key；original=main-key")?;
        app.press("独立密钥")?;
        app.wait_for("main=main-key；term=term-key；original=term-key")?;
        app.press("另一术语服务")?;
        app.wait_for("main=main-key；term=；original=term-key")?;
        app.press("回到原术语服务")?;
        app.wait_for("main=main-key；term=term-key；original=term-key")?;
        Ok(())
    }

    #[component]
    fn RestoredTermQueue() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let mut saved = Saved::default();
            saved.settings.term = Some(TermSettings {
                base_url: Provider::DeepSeek.base_url().into(),
                model: "term-test".into(),
                ..TermSettings::default()
            });
            saved.queue.push(PendingJob {
                id: 1,
                input: format!("{}/examples/welcome.pdf", model::PROJECT_ROOT),
                settings: saved.settings.clone(),
            });
            let s = Workspace::isolated(saved);
            s.set_api_key("main-key");
            view()
                .child(text(move || {
                    format!(
                        "pending={}；running={}",
                        s.queue.with(Vec::len),
                        s.queue_running.get()
                    )
                }))
                .child(text(move || s.notice.get()))
                .child(crate::ui::button(
                    "继续",
                    crate::ui::ButtonKind::Primary,
                    move || s.resume_queue(),
                ))
        })
    }

    #[test]
    fn missing_independent_term_key_pauses_without_removing_the_job() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<RestoredTermQueue>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("继续")?;
        app.press("继续")?;
        app.wait_for("队列已暂停：请为术语提取服务 https://api.deepseek.com 填写 API Key")?;
        app.wait_for("pending=1；running=false")?;
        Ok(())
    }

    #[component]
    fn QwenPresetFixture() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let s = Workspace::isolated(Saved::default());
            s.select_provider("qwen-local");
            s.set_term_enabled(true);
            s.select_term_provider("deepseek");
            s.select_term_provider("qwen-local");
            s.settings.with(|settings| {
                assert_eq!(settings.base_url, Provider::LocalQwen.base_url());
                assert_eq!(settings.model, Provider::LocalQwen.default_model());
                assert_eq!(settings.qps, 1);
                assert_eq!(settings.workers, 1);
                let term = settings.term.as_ref().unwrap();
                assert_eq!(term.model, settings.model);
                assert_eq!(term.extra_body, Provider::LocalQwen.default_extra_body());
                assert_eq!(term.workers, 1);
                assert_eq!(term.base_url, settings.base_url);
            });
            s.select_provider("openai");
            assert!(
                s.settings
                    .with(|v| v.model.is_empty() && v.extra_body.is_empty())
            );
            text("千问预设与术语配置通过")
        })
    }

    #[test]
    fn qwen_preset_configures_both_models_and_cloud_switch_resets_it() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<QwenPresetFixture>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("千问预设与术语配置通过")?;
        Ok(())
    }

    #[component]
    fn ProviderFixture() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let s = Workspace::isolated(Saved::default());
            let cloud = s.settings.get_untracked();
            s.set_api_key("cloud-key");
            view()
                .child(text(move || {
                    format!(
                        "provider={}；current={}；cloud={}",
                        s.settings.with(|v| Provider::for_url(&v.base_url).id()),
                        s.api_key.get(),
                        s.credential_for(&cloud)
                    )
                }))
                .child(crate::ui::button(
                    "切换本地",
                    crate::ui::ButtonKind::Secondary,
                    move || s.select_provider("ollama"),
                ))
                .child(crate::ui::button(
                    "本地密钥",
                    crate::ui::ButtonKind::Secondary,
                    move || s.set_api_key("local-key"),
                ))
                .child(crate::ui::button(
                    "切回云端",
                    crate::ui::ButtonKind::Secondary,
                    move || s.select_provider("openai"),
                ))
                .child(crate::ui::button(
                    "新服务",
                    crate::ui::ButtonKind::Secondary,
                    move || s.set_service("https://new.example/v1"),
                ))
        })
    }

    #[test]
    fn provider_switches_and_queued_settings_use_only_their_own_keys() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<ProviderFixture>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("provider=openai；current=cloud-key；cloud=cloud-key")?;
        app.press("切换本地")?;
        app.wait_for("provider=ollama；current=；cloud=cloud-key")?;
        app.press("本地密钥")?;
        app.wait_for("provider=ollama；current=local-key；cloud=cloud-key")?;
        app.press("切回云端")?;
        app.wait_for("provider=openai；current=cloud-key；cloud=cloud-key")?;
        app.press("新服务")?;
        app.wait_for("provider=custom；current=；cloud=cloud-key")?;
        Ok(())
    }

    #[component]
    fn RestoredCloudQueue() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let mut saved = Saved::default();
            saved.queue.push(PendingJob {
                id: 1,
                input: format!("{}/examples/welcome.pdf", model::PROJECT_ROOT),
                settings: saved.settings.clone(),
            });
            let s = Workspace::isolated(saved);
            view()
                .child(text(move || {
                    format!(
                        "pending={}；running={}",
                        s.queue.with(Vec::len),
                        s.queue_running.get()
                    )
                }))
                .child(text(move || s.notice.get()))
                .child(crate::ui::button(
                    "继续",
                    crate::ui::ButtonKind::Primary,
                    move || s.resume_queue(),
                ))
        })
    }

    #[test]
    fn a_restored_cloud_job_waits_for_its_key_without_being_lost_or_started() -> Result<(), String>
    {
        let mut app = Headless::start(EngineConfig::new(Root::of::<RestoredCloudQueue>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("继续")?;
        app.press("继续")?;
        app.wait_for(
            "队列已暂停：请在设置中为 https://api.openai.com/v1 填写对应的 API Key，再继续队列",
        )?;
        app.wait_for("pending=1；running=false")?;
        Ok(())
    }

    #[component]
    fn ModelFixture() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let s = Workspace::isolated(Saved::default());
            s.set_service(model::OLLAMA_URL);
            view()
                .child(text(move || {
                    format!(
                        "模型={}；列表={}",
                        s.settings.with(|v| v.model.clone()),
                        s.available_models.with(Vec::len)
                    )
                }))
                .child(crate::ui::button(
                    "读取模型",
                    crate::ui::ButtonKind::Primary,
                    move || {
                        s.settings.update(|v| v.model.clear());
                        s.receive_models(
                            model::OLLAMA_URL,
                            vec!["gemma3:12b".into(), "gemma4:e4b".into()],
                        );
                    },
                ))
                .child(crate::ui::button(
                    "手动模型",
                    crate::ui::ButtonKind::Secondary,
                    move || {
                        s.settings.update(|v| v.model = "custom-model".into());
                        s.receive_models(model::OLLAMA_URL, vec!["gemma3:12b".into()]);
                    },
                ))
                .child(crate::ui::button(
                    "更改服务",
                    crate::ui::ButtonKind::Secondary,
                    move || {
                        s.set_service("http://localhost:9000/v1");
                        s.receive_models(model::OLLAMA_URL, vec!["stale-model".into()]);
                    },
                ))
                .child(crate::ui::button(
                    "云端列表",
                    crate::ui::ButtonKind::Secondary,
                    move || {
                        s.set_service(Provider::OpenAi.base_url());
                        s.settings.update(|v| v.model.clear());
                        s.receive_models(
                            Provider::OpenAi.base_url(),
                            vec!["embedding-model".into(), "chat-model".into()],
                        );
                    },
                ))
        })
    }

    #[test]
    fn model_discovery_keeps_manual_choices_and_ignores_a_previous_service() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<ModelFixture>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("读取模型")?;
        app.press("读取模型")?;
        app.wait_for("模型=gemma3:12b；列表=2")?;
        app.press("手动模型")?;
        app.wait_for("模型=custom-model；列表=1")?;
        app.press("更改服务")?;
        app.wait_for("模型=custom-model；列表=0")?;
        app.press("云端列表")?;
        app.wait_for("模型=；列表=2")?;
        Ok(())
    }
}
