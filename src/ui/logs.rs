//! Live logs page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::state::AppState;
use crate::ui::style::{page_header, segmented_pill};

pub struct LogsView {
    state: Entity<AppState>,
    level_filter: &'static str,
}

impl LogsView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            level_filter: "all",
        }
    }
}

const LEVELS: [(&str, &str); 5] = [
    ("all", "全部"),
    ("info", "Info"),
    ("warning", "Warning"),
    ("error", "Error"),
    ("debug", "Debug"),
];

impl Render for LogsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = self.state.read(cx);
        let filter = self.level_filter;
        let entries: Vec<_> = s
            .logs
            .iter()
            .rev()
            .filter(|e| filter == "all" || e.level.eq_ignore_ascii_case(filter))
            .cloned()
            .collect();

        let st_clear = self.state.clone();

        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .child(page_header(
                &theme,
                "运行日志",
                format!("显示 {} 条实时内核日志", entries.len()),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(segmented_pill(&theme).children(LEVELS.iter().map(|&(key, label)| {
                        let active = key == filter;
                        let btn = Button::new(SharedString::from(format!("log-lvl-{key}")))
                            .small()
                            .label(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.level_filter = key;
                                cx.notify();
                            }));
                        if active { btn.primary() } else { btn.ghost() }
                    })))
                    .child(
                        Button::new("clear-logs")
                            .small()
                            .outline()
                            .icon(IconName::Delete)
                            .label("清空")
                            .on_click(move |_, _, cx| {
                                st_clear.update(cx, |s, cx| s.clear_logs(cx));
                            }),
                    ),
            ))
            .child(
                div()
                    .id("logs-scroll")
                    .flex_1()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.secondary.opacity(0.25))
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .p_3()
                            .gap_1()
                            .when(entries.is_empty(), |el| {
                                el.child(
                                    div()
                                        .py_8()
                                        .text_center()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child("暂无日志"),
                                )
                            })
                            .children(entries.into_iter().map(|entry| {
                                let tag = match entry.level.to_ascii_lowercase().as_str() {
                                    "error" => Tag::danger().small().child("ERR"),
                                    "warning" => Tag::warning().small().child("WARN"),
                                    "debug" => Tag::secondary().small().child("DBG"),
                                    _ => Tag::info().small().child("INFO"),
                                };
                                h_flex()
                                    .gap_2()
                                    .items_start()
                                    .py(px(2.))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(theme.muted_foreground)
                                            .child(entry.time),
                                    )
                                    .child(tag)
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(theme.foreground)
                                            .child(entry.payload),
                                    )
                            })),
                    ),
            )
    }
}
