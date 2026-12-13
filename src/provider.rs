//! OpenAI-compatible services share one translation path, including local servers.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
use std::collections::HashMap;

pub(crate) const OLLAMA_URL: &str = "http://127.0.0.1:11434/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Provider {
    OpenAi,
    DeepSeek,
    DashScope,
    SiliconFlow,
    OpenRouter,
    Gemini,
    Ollama,
    LocalQwen,
    Custom,
}

impl Provider {
    pub const ALL: [Self; 9] = [
        Self::OpenAi,
        Self::DeepSeek,
        Self::DashScope,
        Self::SiliconFlow,
        Self::OpenRouter,
        Self::Gemini,
        Self::Ollama,
        Self::LocalQwen,
        Self::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::DeepSeek => "deepseek",
            Self::DashScope => "dashscope",
            Self::SiliconFlow => "siliconflow",
            Self::OpenRouter => "openrouter",
            Self::Gemini => "gemini",
            Self::Ollama => "ollama",
            Self::LocalQwen => "qwen-local",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::DeepSeek => "DeepSeek",
            Self::DashScope => "阿里云百炼",
            Self::SiliconFlow => "硅基流动",
            Self::OpenRouter => "OpenRouter",
            Self::Gemini => "Gemini",
            Self::Ollama => "Ollama",
            Self::LocalQwen => "千问（本地）",
            Self::Custom => "自定义服务",
        }
    }

    pub fn base_url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::DeepSeek => "https://api.deepseek.com",
            Self::DashScope => "https://dashscope.aliyuncs.com/compatible-mode/v1",
            Self::SiliconFlow => "https://api.siliconflow.cn/v1",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Self::Ollama => OLLAMA_URL,
            Self::LocalQwen => "http://127.0.0.1:8088/v1",
            Self::Custom => "",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|provider| provider.id() == id)
            .unwrap_or(Self::Custom)
    }

    pub fn for_url(url: &str) -> Self {
        let url = endpoint(url);
        Self::ALL
            .into_iter()
            .find(|provider| {
                !provider.base_url().is_empty() && endpoint(provider.base_url()) == url
            })
            .unwrap_or(Self::Custom)
    }

    pub fn requires_key(self) -> bool {
        !matches!(self, Self::Ollama | Self::LocalQwen | Self::Custom)
    }

    pub fn is_local(self) -> bool {
        matches!(self, Self::Ollama | Self::LocalQwen)
    }

    pub fn default_model(self) -> &'static str {
        if self == Self::LocalQwen {
            "qwen4-35b-a3b-lamq"
        } else {
            ""
        }
    }

    pub fn default_extra_body(self) -> &'static str {
        if self == Self::LocalQwen {
            r#"{"reasoning_effort":"none","max_tokens":2048}"#
        } else {
            ""
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    pub fn hint(self) -> &'static str {
        match self {
            Self::Ollama => {
                "先启动 Ollama 并下载模型，再读取模型列表。通常无需 API Key；建议并发与请求速率设为 1。"
            }
            Self::LocalQwen => {
                "本地 Qwen4 LookAtMyQuant 模型，使用 lamq 服务，无需 API Key。先打开启动脚本，看到 loaded 后读取模型列表；建议 QPS / 并发为 1。翻译预设关闭思考，最多输出 2048 tokens，可在附加参数中调整。"
            }
            Self::DashScope => {
                "使用百炼按量付费 API Key。预设为北京公共地址；其他地域或专属空间请填写控制台的 Base URL。"
            }
            Self::Gemini => {
                "使用 Google AI Studio 的 Gemini API Key，通过官方 OpenAI 兼容接口调用。"
            }
            Self::Custom => {
                "填写 Base URL 和模型 ID；按服务要求填写 API Key。也可连接 LM Studio、vLLM 等本地兼容服务。"
            }
            _ => "填写此服务商的开发者 API Key 和模型 ID，按 API 用量计费。模型也可从列表选择。",
        }
    }
}

pub(crate) fn endpoint(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    url::Url::parse(trimmed).map_or_else(
        |_| trimmed.to_owned(),
        |url| url.to_string().trim_end_matches('/').to_owned(),
    )
}

/// Keys belong to an endpoint for this process only; never serialize this type.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
#[derive(Default)]
pub(crate) struct Credentials(HashMap<String, String>);

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
impl Credentials {
    pub fn remember(&mut self, url: &str, key: &str) {
        let url = endpoint(url);
        if key.is_empty() {
            self.0.remove(&url);
        } else {
            self.0.insert(url, key.into());
        }
    }

    pub fn for_url(&self, url: &str) -> String {
        self.0.get(&endpoint(url)).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_qwen_uses_its_own_endpoint_and_translation_defaults() {
        let qwen = Provider::LocalQwen;
        assert!(qwen.is_local());
        assert!(!qwen.requires_key());
        assert_ne!(qwen.base_url(), Provider::Ollama.base_url());
        assert_ne!(qwen.base_url(), Provider::DashScope.base_url());
        assert_eq!(qwen.default_model(), "qwen4-35b-a3b-lamq");
        let body: serde_json::Value = serde_json::from_str(qwen.default_extra_body()).unwrap();
        assert_eq!(body["reasoning_effort"], "none");
        assert_eq!(body["max_tokens"], 2048);
        assert!(Provider::DashScope.requires_key());
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn credentials_are_scoped_to_the_entire_endpoint_and_can_be_cleared() {
        let mut keys = Credentials::default();
        keys.remember("https://a.example/v1/", "first");
        keys.remember("https://a.example/other/v1", "second");
        assert_eq!(keys.for_url("https://a.example/v1"), "first");
        assert_eq!(keys.for_url("https://a.example/other/v1"), "second");
        assert!(keys.for_url("https://b.example/v1").is_empty());
        keys.remember("https://a.example/v1", "");
        assert!(keys.for_url("https://a.example/v1").is_empty());
    }

    #[test]
    fn existing_settings_identify_providers_without_migration_or_model_guesses() {
        for provider in Provider::ALL {
            assert_eq!(Provider::from_id(provider.id()), provider);
            assert_eq!(Provider::for_url(provider.base_url()), provider);
        }
        assert_eq!(
            Provider::for_url("http://localhost:9999/v1"),
            Provider::Custom
        );
        assert_eq!(
            Provider::for_url("http://127.0.0.1:11434/v1"),
            Provider::Ollama
        );
    }
}
