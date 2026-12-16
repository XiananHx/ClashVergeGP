//! Rules, Rule Providers, and Proxy Providers page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::state::AppState;
use crate::ui::style::{page_header, segmented_pill};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RulesTab {
    Rules,
    RuleProviders,
    ProxyProviders,
}

pub struct RulesView {
    state: Entity<AppState>,
    tab: RulesTab,
    filter_input: Entity<InputState>,
}

impl RulesView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("按规则类型 / 匹配内容 / 目标代理过滤..."));
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        cx.observe(&filter_input, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            tab: RulesTab::Rules,
            filter_input,
        }
    }
}

impl Render for RulesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = self.state.read(cx);
        let running = s.core_running;
        let query = self.filter_input.read(cx).value().to_ascii_lowercase();

        let total_rules = s.rules.len();
        let rule_providers = s.rule_providers.clone();
        let proxy_providers = s.proxy_providers.clone();
        let updating_provider = s.updating_provider.clone();

        let filtered_rules: Vec<_> = if self.tab == RulesTab::Rules {
            s.rules
                .iter()
                .filter(|r| {
                    if query.is_empty() {
                        return true;
                    }
                    r.kind.to_ascii_lowercase().contains(&query)
                        || r.payload.to_ascii_lowercase().contains(&query)
                        || r.proxy.to_ascii_lowercase().contains(&query)
                })
                .take(300)
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        let st_refresh = self.state.clone();
        let tabs = [
            (RulesTab::Rules, format!("规则 ({total_rules})")),
            (
                RulesTab::RuleProviders,
                format!("规则集 ({})", rule_providers.len()),
            ),
            (
                RulesTab::ProxyProviders,
                format!("代理集合 ({})", proxy_providers.len()),
            ),
        ];

        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .child(page_header(
                &theme,
                "分流规则",
                format!(
                    "{total_rules} 条规则  ·  {} 规则集  ·  {} 代理集合",
                    rule_providers.len(),
                    proxy_providers.len()
                ),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(segmented_pill(&theme).children(tabs.into_iter().enumerate().map(
                        |(i, (t, label))| {
                            let active = self.tab == t;
                            let btn = Button::new(SharedString::from(format!("rules-tab-{i}")))
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.tab = t;
                                    cx.notify();
                                }));
                            if active { btn.primary() } else { btn.ghost() }
                        },
                    )))
                    .child(
                        Button::new("rules-refresh")
                            .small()
                            .outline()
                            .icon(IconName::RefreshCw)
                            .disabled(!running)
                            .label("刷新")
                            .on_click(move |_, _, cx| {
                                st_refresh.update(cx, |s, cx| s.refresh_rules(cx));
                            }),
                    ),
            ))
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
            .when(running && self.tab == RulesTab::Rules, |el| {
                el.child(Input::new(&self.filter_input).cleanable(true))
                    .child(
                        div()
                            .id("rules-list-scroll")
                            .flex_1()
                            .overflow_y_scrollbar()
                            .child(
                                v_flex()
                                    .gap_1()
                                    .pb_4()
                                    .when(filtered_rules.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .py_8()
                                                .text_center()
                                                .text_sm()
                                                .text_color(theme.muted_foreground)
                                                .child("没有匹配的规则"),
                                        )
                                    })
                                    .children(filtered_rules.into_iter().map(|rule| {
                                        let payload = if rule.payload.is_empty() {
                                            "-".to_string()
                                        } else {
                                            rule.payload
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
                                            .bg(theme.secondary.opacity(0.22))
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .gap_2()
                                                    .items_center()
                                                    .overflow_hidden()
                                                    .child(Tag::secondary().small().child(rule.kind))
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .text_color(theme.foreground)
                                                            .truncate()
                                                            .child(payload),
                                                    ),
                                            )
                                            .child(Tag::info().small().child(rule.proxy))
                                    })),
                            ),
                    )
            })
            .when(running && self.tab == RulesTab::RuleProviders, |el| {
                el.child(
                    div()
                        .id("rule-providers-scroll")
                        .flex_1()
                        .overflow_y_scrollbar()
                        .child(
                            v_flex()
                                .gap_2()
                                .pb_4()
                                .when(rule_providers.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .py_8()
                                            .text_center()
                                            .text_sm()
                                            .text_color(theme.muted_foreground)
                                            .child("当前配置没有 Rule Providers"),
                                    )
                                })
                                .children(rule_providers.into_iter().map(|p| {
                                    let st = self.state.clone();
                                    let name = p.name.clone();
                                    let is_updating = updating_provider.as_deref() == Some(p.name.as_str());
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .p_3()
                                        .rounded(theme.radius)
                                        .border_1()
                                        .border_color(theme.border)
                                        .bg(theme.secondary.opacity(0.25))
                                        .child(
                                            v_flex()
                                                .gap_1()
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.foreground)
                                                                .child(p.name.clone()),
                                                        )
                                                        .child(Tag::secondary().small().child(p.vehicle_type))
                                                        .child(Tag::info().small().child(p.behavior)),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!(
                                                            "{} 条规则  ·  更新于 {}",
                                                            p.rule_count,
                                                            short_time(&p.updated_at)
                                                        )),
                                                ),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "upd-rp-{}",
                                                p.name
                                            )))
                                            .small()
                                            .icon(IconName::RefreshCw)
                                            .loading(is_updating)
                                            .label("更新")
                                            .on_click(move |_, window, cx| {
                                                st.update(cx, |s, cx| {
                                                    s.update_rule_provider(name.clone(), window, cx)
                                                });
                                            }),
                                        )
                                })),
                        ),
                )
            })
            .when(running && self.tab == RulesTab::ProxyProviders, |el| {
                el.child(
                    div()
                        .id("proxy-providers-scroll")
                        .flex_1()
                        .overflow_y_scrollbar()
                        .child(
                            v_flex()
                                .gap_2()
                                .pb_4()
                                .when(proxy_providers.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .py_8()
                                            .text_center()
                                            .text_sm()
                                            .text_color(theme.muted_foreground)
                                            .child("当前配置没有 Proxy Providers"),
                                    )
                                })
                                .children(proxy_providers.into_iter().map(|p| {
                                    let st = self.state.clone();
                                    let name = p.name.clone();
                                    let is_updating = updating_provider.as_deref() == Some(p.name.as_str());
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .p_3()
                                        .rounded(theme.radius)
                                        .border_1()
                                        .border_color(theme.border)
                                        .bg(theme.secondary.opacity(0.25))
                                        .child(
                                            v_flex()
                                                .gap_1()
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.foreground)
                                                                .child(p.name.clone()),
                                                        )
                                                        .child(Tag::secondary().small().child(p.vehicle_type)),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!(
                                                            "{} 个节点  ·  更新于 {}",
                                                            p.proxies.len(),
                                                            short_time(&p.updated_at)
                                                        )),
                                                ),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "upd-pp-{}",
                                                p.name
                                            )))
                                            .small()
                                            .icon(IconName::RefreshCw)
                                            .loading(is_updating)
                                            .label("更新")
                                            .on_click(move |_, window, cx| {
                                                st.update(cx, |s, cx| {
                                                    s.update_proxy_provider(name.clone(), window, cx)
                                                });
                                            }),
                                        )
                                })),
                        ),
                )
            })
    }
}

fn short_time(raw: &str) -> String {
    if raw.is_empty() {
        return "-".into();
    }
    raw.split('.').next().unwrap_or(raw).replace('T', " ")
}
