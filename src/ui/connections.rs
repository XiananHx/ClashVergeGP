//! Active connections page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::format_bytes;
use crate::state::AppState;
use crate::ui::style::page_header;

pub struct ConnectionsView {
    state: Entity<AppState>,
    filter_input: Entity<InputState>,
}

impl ConnectionsView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("按域名 / IP / 节点 / 进程过滤..."));
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        cx.observe(&filter_input, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            filter_input,
        }
    }
}

impl Render for ConnectionsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = self.state.read(cx);
        let running = s.core_running;
        let query = self.filter_input.read(cx).value().to_ascii_lowercase();

        let total_up = s.connections.upload_total;
        let total_down = s.connections.download_total;
        let all_conns = s.connections.connections.clone().unwrap_or_default();
        let total_count = all_conns.len();

        let filtered: Vec<_> = all_conns
            .into_iter()
            .filter(|c| {
                if query.is_empty() {
                    return true;
                }
                c.metadata.target().to_ascii_lowercase().contains(&query)
                    || c.metadata.process.to_ascii_lowercase().contains(&query)
                    || c.rule.to_ascii_lowercase().contains(&query)
                    || c.chains
                        .iter()
                        .any(|ch| ch.to_ascii_lowercase().contains(&query))
            })
            .take(200)
            .collect();

        let st_close_all = self.state.clone();

        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .child(page_header(
                &theme,
                "实时连接",
                format!(
                    "{total_count} 条活跃会话  ·  累计 ↑ {}  ↓ {}",
                    format_bytes(total_up),
                    format_bytes(total_down)
                ),
                Button::new("close-all-conns")
                    .danger()
                    .small()
                    .disabled(!running || total_count == 0)
                    .label("断开全部")
                    .on_click(move |_, window, cx| {
                        st_close_all.update(cx, |s, cx| s.close_all_connections(window, cx));
                    }),
            ))
            .child(Input::new(&self.filter_input).cleanable(true))
            .when(!running, |el| {
                el.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Mihomo 内核未运行"),
                        ),
                )
            })
            .when(running && filtered.is_empty(), |el| {
                el.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("暂无活跃连接"),
                        ),
                )
            })
            .when(running && !filtered.is_empty(), |el| {
                el.child(
                    div()
                        .id("connections-scroll")
                        .flex_1()
                        .overflow_y_scrollbar()
                        .child(
                            v_flex()
                                .gap_2()
                                .pb_4()
                                .children(filtered.into_iter().map(|conn| {
                                    let st_close = self.state.clone();
                                    let id = conn.id.clone();
                                    let target = conn.metadata.target();
                                    let chains = conn
                                        .chains
                                        .iter()
                                        .rev()
                                        .cloned()
                                        .collect::<Vec<_>>()
                                        .join(" → ");
                                    let rule = if conn.rule_payload.is_empty() {
                                        conn.rule.clone()
                                    } else {
                                        format!("{}({})", conn.rule, conn.rule_payload)
                                    };

                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .px_3()
                                        .py_2()
                                        .gap_3()
                                        .rounded(theme.radius)
                                        .border_1()
                                        .border_color(theme.border)
                                        .bg(theme.secondary.opacity(0.25))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .gap_1()
                                                .overflow_hidden()
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .items_center()
                                                        .child(
                                                            Tag::secondary()
                                                                .small()
                                                                .child(conn.metadata.network.to_ascii_uppercase()),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(theme.foreground)
                                                                .truncate()
                                                                .child(target),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_3()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(chains)
                                                        .when(!rule.is_empty(), |el| el.child(rule))
                                                        .when(!conn.metadata.process.is_empty(), |el| {
                                                            el.child(conn.metadata.process.clone())
                                                        }),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_3()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!(
                                                            "↑ {}  ↓ {}",
                                                            format_bytes(conn.upload),
                                                            format_bytes(conn.download)
                                                        )),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "close-conn-{}",
                                                        conn.id
                                                    )))
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(IconName::Close)
                                                    .on_click(move |_, window, cx| {
                                                        st_close.update(cx, |s, cx| {
                                                            s.close_connection(
                                                                id.clone(),
                                                                window,
                                                                cx,
                                                            )
                                                        });
                                                    }),
                                                ),
                                        )
                                })),
                        ),
                )
            })
    }
}
