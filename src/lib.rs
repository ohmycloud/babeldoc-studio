//! Native BabelDOC workspace, built with NSH and a managed engine process.
mod remote;
pub use remote::RemoteApp;
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub use remote::RemoteApp as App;

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod model;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod persistence;
mod provider;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod screens;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod state;
mod ui;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod worker;

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
use nsh_base::theme;
use nsh_core::prelude::*;

/// The application's native UI registration.
#[native_module("babeldoc-studio/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The document translation workspace.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
#[component]
pub fn App() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("main")
        .title("BabelDOC Studio")
        .default_size(Size::new(px(1180.0), px(860.0)))
        .content(|| {
            let (saved, error) = match persistence::load() {
                Ok(saved) => (saved, None),
                Err(error) => (
                    persistence::Saved::default(),
                    Some(format!("读取设置失败：{error:#}")),
                ),
            };
            let state = state::Workspace::new(saved);
            if let Some(error) = error {
                state.message(error, true);
            }
            view()
                .flex_1()
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .child(screens::workspace(state))
        })
}

#[cfg(all(
    test,
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod tests {
    use super::*;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    #[component]
    fn TestApp() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            screens::workspace(state::Workspace::isolated(persistence::Saved::default()))
        })
    }

    #[test]
    fn remote_client_requires_a_document_before_uploading() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<RemoteApp>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("翻译服务地址")?;
        app.wait_for("服务令牌")?;
        app.press("开始翻译")?;
        app.wait_for("请先选择文档")?;
        Ok(())
    }

    #[test]
    fn term_guidance_opens_existing_model_configuration() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<TestApp>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("配置独立术语模型")?;
        app.press("配置独立术语模型")?;
        app.wait_for("使用独立术语提取模型")?;
        app.wait_for("术语 API 地址")
            .expect_err("opening settings must not enable a second model");
        Ok(())
    }

    #[test]
    fn starting_without_a_document_shows_a_clear_error() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<TestApp>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("开始翻译")?;
        app.press("开始翻译")?;
        app.wait_for("请先选择一份 PDF 文档，或 DOCX / EPUB 文档")?;
        Ok(())
    }

    #[test]
    fn settings_and_history_are_reachable_at_narrow_width() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<TestApp>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("设置")?;
        app.press("设置")?;
        app.wait_for("API 密钥")?;
        app.wait_for("采样温度")?;
        app.wait_for("请求超时")?;
        app.wait_for("附加请求参数（JSON）")?;
        assert_help_below_input(&app, "附加请求参数（JSON）", "extra-body-help")?;
        app.press("发送温度参数")?;
        app.press("发送温度参数")?;
        app.wait_for("采样温度")?;
        app.wait_for("使用独立术语提取模型")?;
        app.press("使用独立术语提取模型")?;
        app.wait_for("术语 API 密钥")?;
        app.wait_for("术语采样温度")?;
        app.wait_for("术语请求超时")?;
        app.wait_for("术语附加请求参数（JSON）")?;
        assert_help_below_input(&app, "术语附加请求参数（JSON）", "term-extra-body-help")?;
        app.wait_for("测试术语模型")?;
        app.press("记录")?;
        app.wait_for("还没有翻译记录")?;
        app.press("翻译")?;
        app.wait_for("开始翻译")?;
        app.wait_for("补充翻译提示词")?;
        app.press("展开排版选项")?;
        app.wait_for("双语阅读方式")?;
        app.wait_for("译文字体")?;
        app.wait_for("每段处理页数")?;
        app.press("收起排版选项")?;
        app.press("展开处理选项")?;
        app.wait_for("最短翻译文本长度")?;
        app.wait_for("跳过公式位置偏移计算")?;
        app.wait_for("处理图形元素")?;
        app.press("跳过公式位置偏移计算")?;
        app.press("处理图形元素")?;
        app.wait_for("公式字体规则")?;
        app.wait_for("公式字符规则")?;
        app.press("按短行拆分段落")?;
        app.wait_for("短行拆分系数")?;
        app.press("清理段落区域的非公式线条")?;
        app.wait_for("段落线条重叠阈值")?;
        app.wait_for("图表线条保护阈值")?;
        app.press("收起处理选项")?;
        Ok(())
    }

    fn assert_help_below_input(app: &Headless, input: &str, help: &str) -> Result<(), String> {
        let input = app
            .screen()
            .layout(&format!("id:{input}"))?
            .ok_or("missing input")?;
        let help = app
            .screen()
            .layout(&format!("id:{help}"))?
            .ok_or("missing help")?;
        assert!(
            help.bounds.origin.y >= input.bounds.bottom(),
            "help overlaps input: {help:?}, {input:?}"
        );
        Ok(())
    }

    #[component]
    fn QueueFixture() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let mut saved = persistence::Saved::default();
            saved.settings.python = std::env::current_exe()
                .expect("test executable exists")
                .to_string_lossy()
                .into_owned();
            let s = state::Workspace::isolated(saved);
            let sample = format!("{}/examples/welcome.pdf", model::PROJECT_ROOT);
            s.select_documents(vec![sample.clone(), sample]);
            s.enqueue();
            s.settings
                .update(|settings| settings.model = "edited-after-enqueue".into());
            s.page.set(3);
            screens::workspace(s)
        })
    }

    #[test]
    fn queue_deduplicates_a_selection_keeps_its_settings_and_can_remove_it() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<QueueFixture>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("等待 1 份 · 队列已暂停")?;
        app.wait_for("en → zh · gpt-4o-mini · 页码 全部")?;
        app.press("移出队列")?;
        app.wait_for("队列为空")?;
        Ok(())
    }

    #[component]
    fn FailedQueueFixture() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let mut saved = persistence::Saved::default();
            saved.settings.python = std::env::current_exe()
                .expect("test executable exists")
                .to_string_lossy()
                .into_owned();
            saved.queue = ["missing-first.pdf", "missing-second.pdf"]
                .into_iter()
                .enumerate()
                .map(|(index, name)| model::PendingJob {
                    id: index as u64 + 1,
                    input: format!("{}/{name}", model::PROJECT_ROOT),
                    settings: saved.settings.clone(),
                })
                .collect();
            let s = state::Workspace::isolated(saved);
            s.page.set(3);
            screens::workspace(s)
        })
    }

    #[test]
    fn failed_document_does_not_block_the_rest_of_the_queue() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<FailedQueueFixture>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("继续队列")?;
        app.press("继续队列")?;
        app.wait_for("队列为空")?;
        app.press("记录")?;
        app.wait_for("missing-first.pdf")?;
        app.wait_for("missing-second.pdf")?;
        Ok(())
    }
}
