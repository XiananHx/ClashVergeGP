//! Proxies page: select proxy groups, search/sort/filter nodes, switch between card & list views,
//! and run live progressive latency tests.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::settings::ProxyMode;
use crate::state::AppState;
use crate::ui::style::{page_header, segmented_pill};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProxySort {
    Default,
    Delay,
    Name,
}

impl ProxySort {
    const ALL: [(ProxySort, &'static str); 3] = [
        (ProxySort::Default, "默认"),
        (ProxySort::Delay, "按延迟"),
        (ProxySort::Name, "按名称"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewLayout {
    Cards,
    List,
}

pub struct ProxiesView {
    state: Entity<AppState>,
    search_input: Entity<InputState>,
    sort: ProxySort,
    layout: ViewLayout,
    hide_timeout: bool,
}

impl ProxiesView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索节点名称或协议..."));
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        cx.observe(&search_input, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            search_input,
            sort: ProxySort::Default,
            layout: ViewLayout::Cards,
            hide_timeout: false,
        }
    }
}

/// Extract the clean primary display title before noisy `|` airport metadata
/// (e.g. `🇯🇵日本高速05|BGP|CUCM` -> `🇯🇵日本高速05`).
fn clean_node_title(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .split('|')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

fn short_protocol(kind: &str) -> String {
    match kind.to_ascii_lowercase().as_str() {
        "shadowsocks" => "SS".into(),
        "shadowsocksr" => "SSR".into(),
        "vless" => "VLESS".into(),
        "vmess" => "VMess".into(),
        "trojan" => "Trojan".into(),
        "hysteria2" => "HY2".into(),
        "hysteria" => "HY".into(),
        "wireguard" => "WG".into(),
        "tuic" => "TUIC".into(),
        "direct" => "DIRECT".into(),
        "reject" => "REJECT".into(),
        _ => kind.to_string(),
    }
}

impl Render for ProxiesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = self.state.read(cx);

        let running = s.core_running;
        let mode = s.settings.mode;
        let testing_delay = s.testing_delay;
        let testing_nodes = s.testing_nodes.clone();
        let group_names = s.group_names.clone();
        let selected_group = s.selected_group.clone();
        let query = self.search_input.read(cx).value().to_ascii_lowercase();

        let active_group = selected_group
            .as_deref()
            .and_then(|g| s.proxies.get(g))
            .cloned();

        let all_members: Vec<(String, String, Option<u32>)> = active_group
            .as_ref()
            .and_then(|g| g.all.as_ref())
            .map(|names| {
                names
                    .iter()
                    .map(|name| {
                        if let Some(info) = s.proxies.get(name) {
                            (name.clone(), info.kind.clone(), info.last_delay())
                        } else {
                            (name.clone(), "Unknown".into(), None)
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        let total_members = all_members.len();
        let available_members = all_members
            .iter()
            .filter(|(_, _, d)| matches!(d, Some(ms) if *ms > 0))
            .count();

        let mut members: Vec<_> = all_members
            .into_iter()
            .filter(|(name, kind, delay)| {
                if self.hide_timeout && matches!(delay, Some(0)) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                name.to_ascii_lowercase().contains(&query)
                    || kind.to_ascii_lowercase().contains(&query)
            })
            .collect();

        match self.sort {
            ProxySort::Default => {}
            ProxySort::Delay => {
                members.sort_by_key(|(_, _, delay)| match delay {
                    Some(ms) if *ms > 0 => *ms,
                    Some(_) => u32::MAX - 1,
                    None => u32::MAX,
                });
            }
            ProxySort::Name => {
                members.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
            }
        }

        let shown_count = members.len();
        let current_now = active_group.as_ref().and_then(|g| g.now.clone());
        let state_refresh = self.state.clone();

        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            // Header bar
            .child(page_header(
                &theme,
                "代理节点",
                format!(
                    "共 {} 个代理组  ·  当前模式：{}",
                    group_names.len(),
                    mode.label()
                ),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(segmented_pill(&theme).children(ProxyMode::ALL.iter().map(|&m| {
                        let st = self.state.clone();
                        let active = m == mode;
                        let btn = Button::new(SharedString::from(format!(
                            "proxy-mode-{}",
                            m.as_str()
                        )))
                        .small()
                        .label(m.label())
                        .on_click(move |_, window, cx| {
                            st.update(cx, |s, cx| s.set_mode(m, window, cx));
                        });
                        if active { btn.primary() } else { btn.ghost() }
                    })))
                    .child(
                        Button::new("proxies-refresh")
                            .small()
                            .outline()
                            .icon(IconName::RefreshCw)
                            .label("刷新")
                            .disabled(!running)
                            .on_click(move |_, _, cx| {
                                state_refresh.update(cx, |s, cx| s.refresh_proxies(cx));
                            }),
                    ),
            ))
            .when(!running, |el| {
                el.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Mihomo 内核未运行"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("请先在「概览」页启动内核"),
                        ),
                )
            })
            .when(running && group_names.is_empty(), |el| {
                el.child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("当前配置没有代理组"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("请先在「订阅配置」页导入并选择一个 Clash 订阅"),
                        ),
                )
            })
            .when(running && !group_names.is_empty(), |el| {
                // Group selector pills
                let group_bar = h_flex().flex_wrap().gap_2().children(group_names.iter().map(|g| {
                    let st = self.state.clone();
                    let is_sel = selected_group.as_deref() == Some(g.as_str());
                    let g_name = g.clone();
                    let btn = Button::new(SharedString::from(format!("group-tab-{g}")))
                        .small()
                        .label(g.clone())
                        .on_click(move |_, _, cx| {
                            st.update(cx, |s, cx| {
                                s.selected_group = Some(g_name.clone());
                                cx.notify();
                            });
                        });
                    if is_sel { btn.primary() } else { btn.outline() }
                }));

                // Active group summary banner
                let group_header = active_group.as_ref().map(|g| {
                    let st_delay = self.state.clone();
                    let g_name = g.name.clone();
                    let now_label = g
                        .now
                        .as_deref()
                        .map(clean_node_title)
                        .unwrap_or_else(|| "-".into());
                    let kind_label = g.kind.clone();
                    let avail_text = if available_members > 0 {
                        format!("{available_members} / {total_members} 可用")
                    } else {
                        format!("{shown_count} 个节点")
                    };
                    h_flex()
                        .justify_between()
                        .items_center()
                        .px_4()
                        .py_3()
                        .rounded(px(12.))
                        .bg(theme.secondary.opacity(0.32))
                        .border_1()
                        .border_color(theme.border.opacity(0.85))
                        .child(
                            h_flex()
                                .gap_3()
                                .items_center()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.foreground)
                                        .child(g.name.clone()),
                                )
                                .child(Tag::secondary().small().child(kind_label))
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .items_center()
                                        .text_xs()
                                        .child(
                                            div()
                                                .text_color(theme.muted_foreground)
                                                .child("当前:"),
                                        )
                                        .child(
                                            div()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.primary)
                                                .truncate()
                                                .child(now_label),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("·  {avail_text}")),
                                ),
                        )
                        .child(
                            Button::new("test-group-delay")
                                .primary()
                                .small()
                                .icon(IconName::RefreshCw)
                                .loading(testing_delay)
                                .label(if testing_delay { "测速中..." } else { "测延迟" })
                                .on_click(move |_, window, cx| {
                                    st_delay.update(cx, |s, cx| {
                                        s.test_group_delay(g_name.clone(), window, cx)
                                    });
                                }),
                        )
                });

                // Search + sort + hide timeout + view layout toolbar
                let hide_active = self.hide_timeout;
                let cur_layout = self.layout;
                let toolbar = h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.search_input).cleanable(true)))
                    .child(
                        segmented_pill(&theme).children(ProxySort::ALL.iter().enumerate().map(
                            |(i, &(sort, label))| {
                                let active = self.sort == sort;
                                let btn = Button::new(SharedString::from(format!("proxy-sort-{i}")))
                                    .small()
                                    .label(label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.sort = sort;
                                        cx.notify();
                                    }));
                                if active { btn.primary() } else { btn.ghost() }
                            },
                        )),
                    )
                    .child({
                        let btn = Button::new("proxy-hide-timeout")
                            .small()
                            .label("隐藏超时")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.hide_timeout = !this.hide_timeout;
                                cx.notify();
                            }));
                        if hide_active { btn.primary() } else { btn.outline() }
                    })
                    .child(
                        segmented_pill(&theme)
                            .child({
                                let btn = Button::new("layout-cards")
                                    .small()
                                    .label("卡片")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.layout = ViewLayout::Cards;
                                        cx.notify();
                                    }));
                                if cur_layout == ViewLayout::Cards {
                                    btn.primary()
                                } else {
                                    btn.ghost()
                                }
                            })
                            .child({
                                let btn = Button::new("layout-list")
                                    .small()
                                    .label("列表")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.layout = ViewLayout::List;
                                        cx.notify();
                                    }));
                                if cur_layout == ViewLayout::List {
                                    btn.primary()
                                } else {
                                    btn.ghost()
                                }
                            }),
                    );

                let group_for_click = selected_group.clone().unwrap_or_default();
                let nodes_container = div()
                    .id("proxies-nodes-scroll")
                    .flex_1()
                    .overflow_y_scrollbar()
                    .child(match self.layout {
                        ViewLayout::Cards => h_flex()
                            .flex_wrap()
                            .gap_3()
                            .pb_6()
                            .children(members.into_iter().enumerate().map(
                                |(idx, (name, kind, delay))| {
                                    render_node_card(
                                        &theme,
                                        &self.state,
                                        &group_for_click,
                                        idx,
                                        name,
                                        kind,
                                        delay,
                                        current_now.as_deref(),
                                        &testing_nodes,
                                    )
                                },
                            ))
                            .into_any_element(),
                        ViewLayout::List => v_flex()
                            .gap_2()
                            .pb_6()
                            .children(members.into_iter().enumerate().map(
                                |(idx, (name, kind, delay))| {
                                    render_node_row(
                                        &theme,
                                        &self.state,
                                        &group_for_click,
                                        idx,
                                        name,
                                        kind,
                                        delay,
                                        current_now.as_deref(),
                                        &testing_nodes,
                                    )
                                },
                            ))
                            .into_any_element(),
                    });

                el.child(group_bar)
                    .when_some(group_header, |el, header| el.child(header))
                    .child(toolbar)
                    .child(nodes_container)
            })
    }
}

/// Minimalist 2-row node card: clean title + selected check on top, protocol & latency on bottom.
#[allow(clippy::too_many_arguments)]
fn render_node_card(
    theme: &Theme,
    state: &Entity<AppState>,
    group: &str,
    idx: usize,
    name: String,
    kind: String,
    delay: Option<u32>,
    current_now: Option<&str>,
    testing_nodes: &std::collections::HashSet<String>,
) -> impl IntoElement {
    let is_current = current_now == Some(name.as_str());
    let is_pinging = testing_nodes.contains(&name);
    let title = clean_node_title(&name);
    let proto = short_protocol(&kind);

    let st_sel = state.clone();
    let st_ping = state.clone();
    let g_for_node = group.to_string();
    let name_for_sel = name.clone();
    let name_for_ping = name.clone();

    v_flex()
        .id(SharedString::from(format!("node-card-{idx}-{name}")))
        .w(px(236.))
        .px(px(14.))
        .py(px(12.))
        .gap(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(if is_current {
            theme.primary
        } else {
            theme.border.opacity(0.75)
        })
        .bg(if is_current {
            theme.primary.opacity(0.08)
        } else {
            theme.secondary.opacity(0.22)
        })
        .hover(|el| {
            el.bg(if is_current {
                theme.primary.opacity(0.12)
            } else {
                theme.secondary.opacity(0.45)
            })
        })
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            st_sel.update(cx, |s, cx| {
                s.select_proxy(g_for_node.clone(), name_for_sel.clone(), window, cx)
            });
        })
        // Row 1: Node name + subtle checkmark when selected
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .font_weight(if is_current {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if is_current {
                            theme.primary
                        } else {
                            theme.foreground
                        })
                        .truncate()
                        .child(title),
                )
                .when(is_current, |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .size(px(14.))
                            .text_color(theme.primary),
                    )
                }),
        )
        // Row 2: Minimal protocol text + clean latency indicator
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(proto),
                )
                .child(render_latency_indicator(
                    theme,
                    idx,
                    delay,
                    is_pinging,
                    st_ping,
                    name_for_ping,
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_node_row(
    theme: &Theme,
    state: &Entity<AppState>,
    group: &str,
    idx: usize,
    name: String,
    kind: String,
    delay: Option<u32>,
    current_now: Option<&str>,
    testing_nodes: &std::collections::HashSet<String>,
) -> impl IntoElement {
    let is_current = current_now == Some(name.as_str());
    let is_pinging = testing_nodes.contains(&name);
    let title = clean_node_title(&name);
    let proto = short_protocol(&kind);

    let st_sel = state.clone();
    let st_ping = state.clone();
    let g_for_node = group.to_string();
    let name_for_sel = name.clone();
    let name_for_ping = name.clone();

    h_flex()
        .id(SharedString::from(format!("node-row-{idx}-{name}")))
        .w_full()
        .px_4()
        .py(px(10.))
        .gap_3()
        .items_center()
        .justify_between()
        .rounded(px(9.))
        .border_1()
        .border_color(if is_current {
            theme.primary
        } else {
            theme.border.opacity(0.7)
        })
        .bg(if is_current {
            theme.primary.opacity(0.08)
        } else {
            theme.secondary.opacity(0.20)
        })
        .hover(|el| {
            el.bg(if is_current {
                theme.primary.opacity(0.12)
            } else {
                theme.secondary.opacity(0.45)
            })
        })
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            st_sel.update(cx, |s, cx| {
                s.select_proxy(g_for_node.clone(), name_for_sel.clone(), window, cx)
            });
        })
        .child(
            h_flex()
                .flex_1()
                .gap_2()
                .items_center()
                .overflow_hidden()
                .when(is_current, |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .size(px(14.))
                            .text_color(theme.primary),
                    )
                })
                .child(
                    div()
                        .text_sm()
                        .font_weight(if is_current {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if is_current {
                            theme.primary
                        } else {
                            theme.foreground
                        })
                        .truncate()
                        .child(title),
                ),
        )
        .child(
            h_flex()
                .gap_4()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(proto),
                )
                .child(render_latency_indicator(
                    theme,
                    idx,
                    delay,
                    is_pinging,
                    st_ping,
                    name_for_ping,
                )),
        )
}

fn render_latency_indicator(
    theme: &Theme,
    idx: usize,
    delay: Option<u32>,
    is_pinging: bool,
    state: Entity<AppState>,
    name: String,
) -> impl IntoElement {
    let (label, color) = if is_pinging {
        ("测速中".to_string(), theme.primary)
    } else {
        match delay {
            Some(0) => ("超时".to_string(), theme.danger),
            Some(ms) if ms < 180 => (format!("{ms} ms"), theme.green),
            Some(ms) if ms < 400 => (format!("{ms} ms"), theme.yellow),
            Some(ms) => (format!("{ms} ms"), theme.danger),
            None => ("-".to_string(), theme.muted_foreground),
        }
    };

    div()
        .id(SharedString::from(format!("node-ping-{idx}-{name}")))
        .px(px(6.))
        .py(px(2.))
        .rounded(px(5.))
        .hover(|el| el.bg(theme.muted.opacity(0.6)))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            state.update(cx, |s, cx| s.test_single_delay(name.clone(), window, cx));
        })
        .child(
            div()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(label),
        )
}

#[cfg(test)]
mod tests {
    use super::clean_node_title;

    #[std::prelude::v1::test]
    fn strip_noisy_metadata() {
        assert_eq!(clean_node_title("🇯🇵日本高速05|BGP|CUCM"), "🇯🇵日本高速05");
        assert_eq!(clean_node_title("HK香港高速05|BGP|CMCU"), "HK香港高速05");
        assert_eq!(clean_node_title("新加坡01"), "新加坡01");
    }
}
