//! The app-owned, token-based controls shared by all screens.
use nsh_base::{SelectElement, SelectEntry, SelectEvent, SelectItem, theme};
use nsh_core::RevealOptions;
use nsh_core::canvas::{LineCap, LineJoin};

use crate::provider::Provider;
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum ButtonKind {
    Primary,
    Secondary,
    Quiet,
}

pub(crate) fn button(
    label: impl IntoReactive<SharedString>,
    kind: ButtonKind,
    press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    nsh_base::button()
        .h(px(38.0))
        .px_4()
        .rounded(move || theme().radius)
        .items_center()
        .justify_center()
        .flex_row()
        .bg(move || match kind {
            ButtonKind::Primary => theme().primary,
            ButtonKind::Secondary => theme().secondary,
            ButtonKind::Quiet => theme().card,
        })
        .hover(|s| s.opacity(0.86))
        .active(|s| s.opacity(0.7))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(move || theme().ring))
        .disabled_style(|s| s.opacity(0.4))
        .on_press(press)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || match kind {
                    ButtonKind::Primary => theme().primary_foreground,
                    _ => theme().foreground,
                }),
        )
}

pub(crate) fn input(
    label: &'static str,
    placeholder: &'static str,
    value: impl Fn() -> String + 'static,
    change: impl Fn(&str) + 'static,
) -> nsh_base::Input {
    nsh_base::input()
        .label(label)
        .test_id(label)
        .value(value)
        .on_change(move |value: &str| change(value))
        .placeholder(placeholder)
        .auto_correct(false)
        .auto_capitalize(AutoCapitalize::None)
        .h(px(38.0))
        .px_3()
        .text_size(px(13.0))
        .text_color(move || theme().foreground)
        .bg(move || theme().card)
        .placeholder_color(|| color(theme().muted_foreground))
        .caret_color(|| color(theme().primary))
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().input)
        .focus(|s| {
            s.border_color(move || theme().ring)
                .outline(px(1.0))
                .outline_color(move || theme().ring)
        })
}

pub(crate) fn field(label: &'static str, control: impl IntoElement) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap_2()
        .child(caption(label))
        .child(control)
}

pub(crate) fn caption(label: impl IntoReactive<SharedString>) -> Text {
    text(label)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(move || theme().muted_foreground)
}

pub(crate) fn heading(label: &'static str) -> Text {
    text(label)
        .text_size(px(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .role(AccessibilityRole::Header)
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn panel() -> View {
    view()
        .p(px(24.0))
        .gap_4()
        .rounded(move || px(theme().number("radius-panel").unwrap_or(14.0)))
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
}

/// Shared positioning for every select: measure before mounting so the
/// framework's collision handling never flips a tall list above its trigger.
fn downward_select(label: &'static str, content: impl IntoElement) -> SelectElement {
    const GAP: f32 = 5.0;
    const MARGIN: f32 = 8.0;
    const MAX_HEIGHT: f32 = 320.0;
    const MIN_ROOM: f32 = 180.0;
    // Reserve search-field and popup padding as well as the scrollable rows.
    const LIST_CHROME: f32 = 40.0;
    let anchor = element_ref();
    let open = signal(false);
    let bottom = signal(0.0_f32);
    let generation = stored(0_u64);
    let available = move || {
        // One point of slack keeps fractional layout rounding from triggering a flip.
        (window().height.0 - safe_area().bottom.0 - bottom.get() - GAP - MARGIN - 1.0)
            .clamp(0.0, MAX_HEIGHT)
    };
    nsh_base::select()
        .accessibility_label(label)
        .test_id(label)
        .cover(false)
        .placement(Placement::Bottom)
        .offset(px(GAP))
        .margin(px(MARGIN))
        .open(move || Some(open.get()))
        .on_open_change(move |event: &SelectEvent| {
            let SelectEvent::OpenChange(next, _) = event else {
                return;
            };
            let current = generation.get().wrapping_add(1);
            generation.replace(current);
            if !next {
                open.set(false);
                return;
            }
            spawn(async move {
                let Some(mut measured) = anchor.measure().await else {
                    return;
                };
                let room = window().height.0
                    - safe_area().bottom.0
                    - measured.page.y.0
                    - measured.frame.size.height.0
                    - GAP
                    - MARGIN;
                if room < MIN_ROOM {
                    // Make room below a low field, including fields in the settings scroll view.
                    anchor.reveal(RevealOptions::default().animated(false));
                    // Native scroll offsets reach the engine with the next display frame.
                    next_frame().await;
                    let Some(revealed) = anchor.measure().await else {
                        return;
                    };
                    measured = revealed;
                }
                if generation.get() == current {
                    bottom.set(measured.page.y.0 + measured.frame.size.height.0);
                    open.set(true);
                }
            });
        })
        .popup_style(move |s| {
            s.bg(move || theme().popover)
                .border_1()
                .border_color(move || theme().border)
                .rounded_lg()
                .p_1()
                .max_h(move || px(available()))
                .shadow_md()
        })
        .list_style(move |s| {
            s.min_h(px(0.0))
                .max_h(move || px((available() - LIST_CHROME).max(0.0)))
        })
        .item_class("rounded-md focus:bg-accent selected:font-medium disabled:opacity-50")
        .render_item(|item: &SelectEntry| {
            view()
                .px_3()
                .py_2()
                .child(text(item.title.clone()).text_size(px(13.0)))
        })
        .trigger(
            view()
                .element_ref(&anchor)
                .h(px(38.0))
                .px_3()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .child(view().flex_1().min_w(px(0.0)).child(content))
                .child(
                    text("⌄")
                        .text_size(px(14.0))
                        .text_color(move || theme().muted_foreground),
                ),
        )
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn select(
    label: &'static str,
    items: Vec<(&'static str, &'static str)>,
    value: impl Fn() -> String + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let titles = items.clone();
    downward_select(
        label,
        text(move || {
            let selected = value();
            titles
                .iter()
                .find(|(id, _)| *id == selected)
                .map(|(_, title)| (*title).to_owned())
                .unwrap_or(selected)
        })
        .text_size(px(13.0)),
    )
    .items(
        items
            .into_iter()
            .map(|(value, title)| SelectItem::new(value, title))
            .collect::<Vec<_>>(),
    )
    .value(move || Some(SharedString::from(value())))
    .on_change(move |next: &Option<SharedString>| {
        if let Some(next) = next {
            change(next.as_str());
        }
    })
}

fn provider_icon(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenAi => include_str!("../assets/providers/openai.uri"),
        Provider::DeepSeek => include_str!("../assets/providers/deepseek.uri"),
        Provider::DashScope => include_str!("../assets/providers/dashscope.uri"),
        Provider::SiliconFlow => include_str!("../assets/providers/siliconflow.uri"),
        Provider::OpenRouter => include_str!("../assets/providers/openrouter.uri"),
        Provider::Gemini => include_str!("../assets/providers/gemini.uri"),
        Provider::Ollama => include_str!("../assets/providers/ollama.uri"),
        Provider::LocalQwen => include_str!("../assets/providers/qwen.uri"),
        Provider::Custom => include_str!("../assets/providers/custom.uri"),
    }
}

fn provider_content(provider: impl Fn() -> Provider + Copy + 'static) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            image(move || provider_icon(provider()))
                .size(px(20.0))
                .object_fit(ResizeMode::Contain),
        )
        .child(text(move || provider().label()).text_size(px(13.0)))
}

pub(crate) fn provider_select(
    label: &'static str,
    value: impl Fn() -> String + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    downward_select(label, provider_content(move || Provider::from_id(&value())))
        .items(
            Provider::ALL
                .into_iter()
                .map(|p| SelectItem::new(p.id(), p.label()))
                .collect::<Vec<_>>(),
        )
        .value(move || Some(SharedString::from(value())))
        .on_change(move |next: &Option<SharedString>| {
            if let Some(next) = next {
                change(next.as_str());
            }
        })
        .render_item(|item: &SelectEntry| {
            let provider = Provider::from_id(&item.value);
            provider_content(move || provider).px_3().py_2()
        })
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn model_select(
    models: impl Fn() -> Vec<String> + 'static,
    value: impl Fn() -> String + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    downward_select(
        "已发现的模型",
        text(move || {
            let selected = value();
            if selected.trim().is_empty() {
                "选择模型".to_owned()
            } else {
                selected
            }
        })
        .text_size(px(13.0)),
    )
    .test_id("discovered-models")
    .items(move || {
        models()
            .into_iter()
            .map(|model| SelectItem::new(model.clone(), model))
            .collect::<Vec<_>>()
    })
    .value(move || Some(SharedString::from(value())))
    .on_change(move |next: &Option<SharedString>| {
        if let Some(next) = next {
            change(next.as_str());
        }
    })
    .searchable(true)
}

pub(crate) fn checkbox(
    label: &'static str,
    value: impl Fn() -> bool + Copy + 'static,
    change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    nsh_base::checkbox()
        .checked(value)
        .on_change(move |checked: &bool| change(*checked))
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap_2()
        .focus_visible(|s| s.outline(px(2.0)).outline_color(move || theme().ring))
        .indicator_style(|s| {
            s.size(px(18.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(move || theme().input)
                .items_center()
                .justify_center()
                .checked(|s| {
                    s.bg(move || theme().primary)
                        .border_color(move || theme().primary)
                })
        })
        .indicator(
            canvas(move || {
                Painter::new()
                    .stroke_color(color(theme().primary_foreground))
                    .line_width(2.0)
                    .line_cap(LineCap::Round)
                    .line_join(LineJoin::Round)
                    .begin_path()
                    .move_to(2.5, 7.0)
                    .line_to(5.5, 10.0)
                    .line_to(11.5, 3.5)
                    .stroke()
            })
            .size(px(14.0))
            .pointer_events(PointerEvents::None)
            .opacity(move || if value() { 1.0_f32 } else { 0.0_f32 }),
        )
        .child(text(label).text_size(px(13.0)))
}

#[cfg(all(
    test,
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod tests {
    use super::*;
    use nsh_core::platform::{Idiom, Os};
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    #[component]
    fn ProviderFixture() -> impl IntoElement {
        let selected = signal("siliconflow".to_owned());
        view().p(px(24.0)).child(provider_select(
            "provider",
            move || selected.get(),
            move |id| selected.set(id.into()),
        ))
    }

    #[component]
    fn LowModelsFixture() -> impl IntoElement {
        view()
            .p(px(24.0))
            .child(view().h(px(400.0)))
            .child(model_select(
                || (0..40).map(|i| format!("model-{i}")).collect(),
                || "model-30".into(),
                |_| {},
            ))
    }

    fn macos(app: &mut Headless) -> Result<(), String> {
        app.set_environment("macOS desktop", |environment| {
            environment.os = Os::MacOs;
            environment.idiom = Idiom::Desktop;
        })
    }

    fn assert_below(app: &Headless, trigger: &str, height: f32) -> Result<(), String> {
        let trigger = app.screen().layout(trigger)?.ok_or("missing trigger")?;
        let list = app.screen().layout("role:listbox")?.ok_or("missing list")?;
        assert!(
            list.bounds.origin.y >= trigger.bounds.bottom(),
            "list {list:?}, trigger {trigger:?}"
        );
        assert!(
            list.bounds.bottom() <= px(height),
            "list extends past the window: {list:?}"
        );
        assert!(
            list.bounds.size.height > px(30.0),
            "list must remain usable: {list:?}"
        );
        Ok(())
    }

    #[test]
    fn provider_list_opens_below_on_macos_and_selection_updates() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<ProviderFixture>()))
            .map_err(|error| error.to_string())?;
        macos(&mut app)?;
        app.set_viewport(Size::new(px(600.0), px(640.0)))?;
        app.press("id:provider")?;
        app.wait_for("role:listbox")?;
        assert_below(&app, "id:provider", 640.0)?;
        app.press("role:option[OpenAI]")?;
        app.wait_for("role:combobox[provider]")?;
        assert_eq!(app.screen().count("role:listbox")?, 0);
        assert!(app.screen().shows("OpenAI"));
        Ok(())
    }

    #[test]
    fn long_model_list_stays_below_when_room_is_limited() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<LowModelsFixture>()))
            .map_err(|error| error.to_string())?;
        macos(&mut app)?;
        app.set_viewport(Size::new(px(600.0), px(640.0)))?;
        app.press("id:discovered-models")?;
        app.wait_for("role:listbox")?;
        assert_below(&app, "id:discovered-models", 640.0)?;
        Ok(())
    }
}
