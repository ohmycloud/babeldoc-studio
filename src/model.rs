use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub(crate) const PROJECT_ROOT: &str = env!("CARGO_MANIFEST_DIR");
pub(crate) const OLLAMA_URL: &str = "http://127.0.0.1:11434/v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub python: String,
    pub base_url: String,
    pub model: String,
    pub json_mode: bool,
    pub send_temperature: bool,
    pub temperature: f64,
    pub request_timeout_seconds: Option<u32>,
    pub reasoning: String,
    pub thinking: String,
    pub extra_body: String,
    pub custom_prompt: String,
    pub glossary_files: Vec<String>,
    pub ignore_cache: bool,
    pub term: Option<TermSettings>,
    pub pdf: PdfOptions,
    pub lang_in: String,
    pub lang_out: String,
    pub output_dir: String,
    pub pages: String,
    pub output: OutputMode,
    pub auto_glossary: bool,
    pub ocr_mode: String,
    pub qps: u32,
    pub workers: u32,
    pub update_url: String,
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let development_python = PathBuf::from(PROJECT_ROOT).join(if cfg!(windows) {
            "engine/.venv/Scripts/python.exe"
        } else {
            "engine/.venv/bin/python"
        });
        let python = bundled_python().unwrap_or(development_python);
        Self {
            python: python.to_string_lossy().into_owned(),
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini".into(),
            json_mode: true,
            send_temperature: true,
            temperature: 0.0,
            request_timeout_seconds: None,
            reasoning: String::new(),
            thinking: String::new(),
            extra_body: String::new(),
            custom_prompt: String::new(),
            glossary_files: Vec::new(),
            ignore_cache: false,
            term: None,
            pdf: PdfOptions::default(),
            lang_in: "en".into(),
            lang_out: "zh".into(),
            output_dir: dirs::download_dir()
                .unwrap_or_else(|| PathBuf::from(PROJECT_ROOT))
                .join("BabelDOC")
                .to_string_lossy()
                .into_owned(),
            pages: String::new(),
            output: OutputMode::Both,
            auto_glossary: true,
            ocr_mode: "auto".into(),
            qps: 2,
            workers: 4,
            update_url: String::new(),
            check_updates: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PdfOptions {
    pub dual_layout: DualLayout,
    pub translate_first: bool,
    pub font: PdfFont,
    pub only_translated_pages: bool,
    pub max_pages_per_part: u32,
    pub min_text_length: u32,
    pub enable_graphic_element_process: bool,
    pub skip_formula_offset_calculation: bool,
    pub formula_font_pattern: String,
    pub formula_char_pattern: String,
    pub split_short_lines: bool,
    pub short_line_split_factor: f64,
    pub disable_rich_text: bool,
    pub skip_clean: bool,
    pub merge_alternating_line_numbers: bool,
    pub remove_non_formula_lines: bool,
    pub non_formula_line_iou_threshold: f64,
    pub figure_table_protection_threshold: f64,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            dual_layout: DualLayout::SideBySide,
            translate_first: false,
            font: PdfFont::Auto,
            only_translated_pages: false,
            max_pages_per_part: 30,
            min_text_length: 5,
            enable_graphic_element_process: true,
            skip_formula_offset_calculation: false,
            formula_font_pattern: String::new(),
            formula_char_pattern: String::new(),
            split_short_lines: false,
            short_line_split_factor: 0.8,
            disable_rich_text: false,
            skip_clean: false,
            merge_alternating_line_numbers: true,
            remove_non_formula_lines: false,
            non_formula_line_iou_threshold: 0.9,
            figure_table_protection_threshold: 0.9,
        }
    }
}

impl PdfOptions {
    pub fn validate(&self) -> Result<()> {
        if self.min_text_length > 1000 {
            bail!("最短翻译文本长度应为 0-1000 个字符");
        }
        if self.max_pages_per_part > 1000 {
            bail!("每段处理页数应为 0-1000；0 表示不分段");
        }
        if !self.short_line_split_factor.is_finite()
            || !(0.0..=2.0).contains(&self.short_line_split_factor)
            || self.short_line_split_factor == 0.0
        {
            bail!("短行拆分系数应大于 0 且不超过 2");
        }
        for (label, value) in [
            ("段落线条重叠阈值", self.non_formula_line_iou_threshold),
            ("图表线条保护阈值", self.figure_table_protection_threshold),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                bail!("{label}应为 0-1");
            }
        }
        if self.formula_font_pattern.len() > 4096 || self.formula_char_pattern.len() > 4096 {
            bail!("每条公式识别规则最多 4 KB");
        }
        // The worker validates Python regex syntax before creating any model clients.
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DualLayout {
    #[default]
    SideBySide,
    Alternating,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PdfFont {
    #[default]
    Auto,
    Serif,
    SansSerif,
    Script,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct TermSettings {
    pub base_url: String,
    pub model: String,
    pub json_mode: bool,
    pub send_temperature: bool,
    pub temperature: f64,
    pub request_timeout_seconds: Option<u32>,
    pub reasoning: String,
    pub thinking: String,
    pub extra_body: String,
    pub workers: u32,
}

impl Default for TermSettings {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            model: String::new(),
            json_mode: true,
            send_temperature: true,
            temperature: 0.0,
            request_timeout_seconds: None,
            reasoning: String::new(),
            thinking: String::new(),
            extra_body: String::new(),
            workers: 4,
        }
    }
}

impl TermSettings {
    pub fn from_main(settings: &Settings) -> Self {
        Self {
            base_url: settings.base_url.clone(),
            model: settings.model.clone(),
            json_mode: settings.json_mode,
            send_temperature: settings.send_temperature,
            temperature: settings.temperature,
            request_timeout_seconds: settings.request_timeout_seconds,
            reasoning: settings.reasoning.clone(),
            thinking: settings.thinking.clone(),
            extra_body: settings.extra_body.clone(),
            workers: settings.workers,
        }
    }

    pub fn apply_to(&self, settings: &Settings) -> Settings {
        Settings {
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            json_mode: self.json_mode,
            send_temperature: self.send_temperature,
            temperature: self.temperature,
            request_timeout_seconds: self.request_timeout_seconds,
            reasoning: self.reasoning.clone(),
            thinking: self.thinking.clone(),
            extra_body: self.extra_body.clone(),
            workers: self.workers,
            term: None,
            ..settings.clone()
        }
    }
}

pub(crate) fn bundled_python() -> Option<PathBuf> {
    let path = std::env::current_exe()
        .ok()?
        .parent()?
        .parent()?
        .join("Resources/python/bin/python3.12");
    path.is_file().then_some(path)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct PendingJob {
    pub id: u64,
    pub input: String,
    pub settings: Settings,
}

pub(crate) fn supported_document(path: &str) -> bool {
    PathBuf::from(path).extension().is_some_and(|extension| {
        ["pdf", "docx", "epub"]
            .iter()
            .any(|kind| extension.eq_ignore_ascii_case(kind))
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutputMode {
    #[default]
    Both,
    Mono,
    Dual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum JobStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
}

impl JobStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Running => "正在翻译",
            Self::Succeeded => "已完成",
            Self::Failed => "失败",
            Self::Cancelled => "已取消",
            Self::Interrupted => "上次运行中断",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Job {
    pub id: u64,
    pub input: String,
    pub output_dir: String,
    pub status: JobStatus,
    pub files: Vec<String>,
    pub message: String,
    #[serde(default)]
    pub settings: Option<Settings>,
}

pub(crate) fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) fn validate_pages(pages: &str) -> Result<()> {
    if pages.trim().is_empty() {
        return Ok(());
    }
    for part in pages.split(',') {
        let bounds = part.trim().split('-').collect::<Vec<_>>();
        if bounds.len() > 2 {
            bail!("页码格式应为 1-5,8,12-20");
        }
        let first: u32 = if bounds.len() == 2 && bounds[0].trim().is_empty() {
            1
        } else {
            bounds[0]
                .trim()
                .parse()
                .context("页码必须是大于 0 的整数")?
        };
        if first == 0 {
            bail!("页码从 1 开始");
        }
        if bounds.len() == 2 {
            if bounds[1].trim().is_empty() {
                continue;
            }
            let last: u32 = bounds[1]
                .trim()
                .parse()
                .context("页码必须是大于 0 的整数")?;
            if last < first {
                bail!("页码范围的结束页不能小于开始页");
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_service(settings: &Settings) -> Result<()> {
    let url = url::Url::parse(settings.base_url.trim()).context("API 地址不是有效 URL")?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("API 地址必须以 http:// 或 https:// 开头");
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("API 地址不应包含密码、查询参数或片段");
    }
    if url
        .path()
        .trim_end_matches('/')
        .ends_with("/chat/completions")
    {
        bail!("请填写 Base URL，不要包含 /chat/completions");
    }
    if !["", "enabled", "disabled"].contains(&settings.thinking.as_str()) {
        bail!("无效的 thinking 参数");
    }
    if !PathBuf::from(&settings.python).is_file() {
        bail!("翻译引擎尚未安装，请先运行 scripts/setup-engine.sh，或在设置中选择 Python");
    }
    Ok(())
}

fn validate_extra_body(raw: &str) -> Result<()> {
    if raw.len() > 16_384 {
        bail!("附加请求参数应为不超过 16 KB 的 JSON 对象");
    }
    if raw.trim().is_empty() {
        return Ok(());
    }
    let body: serde_json::Value =
        serde_json::from_str(raw).context("附加请求参数必须是有效 JSON，且数值必须有限")?;
    let body = body.as_object().context("附加请求参数必须是 JSON 对象")?;
    let reserved = [
        "model",
        "messages",
        "prompt",
        "stream",
        "stream_options",
        "n",
        "tools",
        "tool_choice",
        "functions",
        "function_call",
        "temperature",
        "response_format",
        "reasoning",
        "thinking",
        "api_key",
        "authorization",
        "headers",
        "extra_headers",
        "base_url",
    ];
    if reserved.iter().any(|key| body.contains_key(*key)) {
        bail!("附加请求参数不能覆盖模型、消息、输出格式、推理开关或认证字段");
    }
    Ok(())
}

pub(crate) fn validate_connection(settings: &Settings) -> Result<()> {
    validate_service(settings)?;
    validate_extra_body(&settings.extra_body)?;
    if !settings.temperature.is_finite() || !(0.0..=2.0).contains(&settings.temperature) {
        bail!("采样温度应为 0-2 的有限数值");
    }
    if settings
        .request_timeout_seconds
        .is_some_and(|value| !(15..=1800).contains(&value))
    {
        bail!("请求超时应为 15-1800 秒，或选择自动");
    }
    if settings.model.trim().is_empty() {
        bail!("请填写模型名称，或读取模型列表后选择");
    }
    Ok(())
}

pub(crate) fn validate_translation(settings: &Settings, input: &str) -> Result<()> {
    if input.is_empty() {
        bail!("请先选择一份 PDF 文档");
    }
    if !supported_document(input) {
        bail!("请选择 PDF、DOCX 或 EPUB 文档");
    }
    if !PathBuf::from(input).is_file() {
        bail!("所选文档不存在，或不是普通文件");
    }
    let pdf = PathBuf::from(input)
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"));
    validate_connection(settings)?;
    if pdf {
        validate_pages(&settings.pages)?;
        settings.pdf.validate()?;
        if settings.auto_glossary
            && let Some(term) = &settings.term
        {
            validate_connection(&term.apply_to(settings)).context("术语提取模型配置无效")?;
            if !(1..=32).contains(&term.workers) {
                bail!("术语提取并发应为 1-32");
            }
        }
    }
    if settings.custom_prompt.len() > 32_768 {
        bail!("补充提示词过长，请限制在 32 KB 内");
    }
    if settings.glossary_files.len() > 20 {
        bail!("最多导入 20 份 CSV 术语表");
    }
    for path in &settings.glossary_files {
        if !PathBuf::from(path).is_file() {
            bail!("术语表不存在：{path}");
        }
    }
    if !["auto", "on", "off"].contains(&settings.ocr_mode.as_str()) {
        bail!("无效的 OCR 模式");
    }
    if !(1..=20).contains(&settings.qps) || !(1..=32).contains(&settings.workers) {
        bail!("请求速率应为 1-20，并发应为 1-32");
    }
    if settings.output_dir.trim().is_empty() {
        bail!("请选择输出文件夹");
    }
    if settings.lang_in.trim().is_empty() || settings.lang_out.trim().is_empty() {
        bail!("请填写源语言和目标语言代码");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_ranges_allow_open_bounds_but_reject_invalid_pages() {
        for valid in [
            "",
            "1",
            "1-5,8,12-20",
            " 1-3, 5",
            "5-",
            "-10",
            "-",
            " 2 - 5 , 8-",
        ] {
            assert!(validate_pages(valid).is_ok(), "{valid}");
        }
        for invalid in ["0", "5-2", "-0", "0-", "--3", "1,,2", "1-2-3", "a"] {
            assert!(validate_pages(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn legacy_settings_keep_pdf_defaults_and_queued_settings_keep_new_options() {
        let settings: Settings =
            serde_json::from_str(r#"{"pages":"5-"}"#).expect("old settings load");
        assert_eq!(settings.pdf, PdfOptions::default());
        let pdf = PdfOptions {
            dual_layout: DualLayout::Alternating,
            translate_first: true,
            font: PdfFont::SansSerif,
            only_translated_pages: true,
            max_pages_per_part: 10,
            min_text_length: 10,
            enable_graphic_element_process: false,
            skip_formula_offset_calculation: true,
            formula_font_pattern: ".*Math.*".into(),
            formula_char_pattern: "[∑∫]".into(),
            split_short_lines: true,
            short_line_split_factor: 0.6,
            disable_rich_text: true,
            skip_clean: true,
            merge_alternating_line_numbers: false,
            remove_non_formula_lines: true,
            non_formula_line_iou_threshold: 0.95,
            figure_table_protection_threshold: 0.75,
        };
        let job = PendingJob {
            id: 1,
            input: "book.pdf".into(),
            settings: Settings {
                pdf: pdf.clone(),
                ..settings
            },
        };
        let restored: PendingJob =
            serde_json::from_str(&serde_json::to_string(&job).expect("job serializes"))
                .expect("job loads");
        assert_eq!(restored.settings.pdf, pdf);
        let legacy_pdf: Settings =
            serde_json::from_str(r#"{"pdf":{"font":"serif","max_pages_per_part":10}}"#)
                .expect("existing PDF settings load with new defaults");
        assert!(legacy_pdf.pdf.merge_alternating_line_numbers);
        assert_eq!(legacy_pdf.pdf.short_line_split_factor, 0.8);
        assert!(legacy_pdf.pdf.formula_font_pattern.is_empty());
        assert_eq!(legacy_pdf.pdf.min_text_length, 5);
        assert!(legacy_pdf.pdf.enable_graphic_element_process);
        assert!(!legacy_pdf.pdf.skip_formula_offset_calculation);
    }

    #[test]
    fn pdf_processing_rejects_non_finite_and_out_of_range_values() {
        for value in [f64::NAN, f64::INFINITY, -0.1, 0.0, 2.1] {
            let options = PdfOptions {
                short_line_split_factor: value,
                ..PdfOptions::default()
            };
            assert!(options.validate().is_err(), "invalid split factor {value}");
        }
        for value in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
            let options = PdfOptions {
                non_formula_line_iou_threshold: value,
                ..PdfOptions::default()
            };
            assert!(
                options.validate().is_err(),
                "invalid paragraph threshold {value}"
            );
            let options = PdfOptions {
                figure_table_protection_threshold: value,
                ..PdfOptions::default()
            };
            assert!(
                options.validate().is_err(),
                "invalid protection threshold {value}"
            );
        }
        assert!(PdfOptions::default().validate().is_ok());
        assert!(
            PdfOptions {
                min_text_length: 0,
                ..PdfOptions::default()
            }
            .validate()
            .is_ok()
        );
        assert!(
            PdfOptions {
                min_text_length: 1001,
                ..PdfOptions::default()
            }
            .validate()
            .is_err()
        );
        let options = PdfOptions {
            formula_font_pattern: "x".repeat(4097),
            ..PdfOptions::default()
        };
        assert!(options.validate().is_err());
    }

    #[test]
    fn model_discovery_does_not_require_an_existing_model_name() {
        let settings = Settings {
            python: std::env::current_exe()
                .expect("test executable exists")
                .to_string_lossy()
                .into_owned(),
            base_url: OLLAMA_URL.into(),
            model: String::new(),
            ..Settings::default()
        };
        assert!(validate_service(&settings).is_ok());
        assert!(validate_connection(&settings).is_err());
    }

    #[test]
    fn request_configuration_migrates_and_remains_independent_in_queued_jobs() {
        let legacy: Settings = serde_json::from_str(r#"{"term":{"model":"old-term"}}"#)
            .expect("legacy settings and term model load");
        assert_eq!(legacy.temperature, 0.0);
        assert_eq!(legacy.request_timeout_seconds, None);
        assert_eq!(
            legacy
                .term
                .expect("legacy term exists")
                .request_timeout_seconds,
            None
        );
        let mut main = Settings {
            temperature: 0.7,
            request_timeout_seconds: Some(120),
            ..Settings::default()
        };
        let mut term = TermSettings::from_main(&main);
        assert_eq!(
            term.temperature, 0.7,
            "new term config copies the main settings"
        );
        term.temperature = 0.2;
        term.request_timeout_seconds = Some(300);
        assert_eq!(term.apply_to(&main).temperature, 0.2);
        assert_eq!(term.apply_to(&main).request_timeout_seconds, Some(300));
        main.term = Some(term);
        let job = PendingJob {
            id: 1,
            input: "book.pdf".into(),
            settings: main.clone(),
        };
        let json = serde_json::to_string(&job).expect("job serializes");
        main.temperature = 1.5;
        main.request_timeout_seconds = Some(600);
        let restored: PendingJob = serde_json::from_str(&json).expect("job loads");
        assert_eq!(
            restored.settings.temperature, 0.7,
            "queued settings are a snapshot"
        );
        assert_eq!(restored.settings.request_timeout_seconds, Some(120));
        assert_eq!(
            restored.settings.term.expect("term preserved").temperature,
            0.2
        );
    }

    #[test]
    fn extra_body_validates_protocol_boundaries_and_preserves_task_snapshots() {
        for invalid in [
            "[]",
            "null",
            "{",
            r#"{"seed":NaN}"#,
            r#"{"top_p":1e999}"#,
            r#"{"model":"other"}"#,
            r#"{"stream":true}"#,
            r#"{"messages":[]}"#,
            r#"{"temperature":0.5}"#,
            r#"{"response_format":{}}"#,
            r#"{"api_key":"secret"}"#,
            r#"{"thinking":{}}"#,
            r#"{"tools":[]}"#,
        ] {
            assert!(
                validate_extra_body(invalid).is_err(),
                "invalid extra body {invalid}"
            );
        }
        assert!(validate_extra_body(&" ".repeat(16_385)).is_err());
        assert!(validate_extra_body("").is_ok());
        let mut settings = Settings {
            extra_body: r#"{"seed":42,"top_p":0.9}"#.into(),
            ..Settings::default()
        };
        assert!(validate_extra_body(&settings.extra_body).is_ok());
        let mut term = TermSettings::from_main(&settings);
        assert_eq!(term.extra_body, settings.extra_body);
        term.extra_body = r#"{"seed":7}"#.into();
        assert_eq!(term.apply_to(&settings).extra_body, r#"{"seed":7}"#);
        settings.term = Some(term);
        let job = PendingJob {
            id: 42,
            input: "sample.pdf".into(),
            settings: settings.clone(),
        };
        let serialized = serde_json::to_string(&job).expect("task serializes");
        settings.extra_body.clear();
        let restored: PendingJob = serde_json::from_str(&serialized).expect("task reloads");
        assert_eq!(restored.settings.extra_body, r#"{"seed":42,"top_p":0.9}"#);
        assert_eq!(
            restored
                .settings
                .term
                .expect("term config preserved")
                .extra_body,
            r#"{"seed":7}"#
        );
        let legacy: Settings = serde_json::from_str(r#"{"term":{}}"#).expect("old settings load");
        assert!(legacy.extra_body.is_empty());
        assert!(legacy.term.expect("old term loads").extra_body.is_empty());
    }

    #[test]
    fn invalid_temperature_and_timeout_are_rejected_before_starting_requests() {
        let mut settings = Settings {
            python: std::env::current_exe()
                .expect("test executable exists")
                .to_string_lossy()
                .into_owned(),
            ..Settings::default()
        };
        for temperature in [f64::NAN, f64::INFINITY, -0.1, 2.1] {
            settings.temperature = temperature;
            assert!(
                validate_connection(&settings).is_err(),
                "temperature {temperature}"
            );
        }
        settings.temperature = 0.7;
        for seconds in [0, 14, 1801] {
            settings.request_timeout_seconds = Some(seconds);
            assert!(validate_connection(&settings).is_err(), "timeout {seconds}");
        }
        settings.request_timeout_seconds = Some(300);
        assert!(validate_connection(&settings).is_ok());
    }
}
