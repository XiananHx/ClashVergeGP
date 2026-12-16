//! Top-level window layout and navigation.

mod connections;
mod home;
mod logs;
mod profiles;
mod proxies;
mod rules;
mod settings;
mod style;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::*;

use crate::core::format_speed;
use crate::state::AppState;

use connections::ConnectionsView;
use logs::LogsView;
use profiles::ProfilesView;
use proxies::ProxiesView;
use rules::RulesView;
use settings::SettingsView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Proxies,
    Profiles,
    Rules,
    Connections,
    Logs,
    Settings,
}

impl Page {
    const ALL: [Page; 7] = [
        Page::Home,
        Page::Proxies,
        Page::Profiles,
        Page::Rules,
        Page::Connections,
        Page::Logs,
        Page::Settings,
    ];

    fn id(&self) -> &'static str {
        match self {
            Page::Home => "nav-home",
            Page::Proxies => "nav-proxies",
            Page::Profiles => "nav-profiles",
            Page::Rules => "nav-rules",
            Page::Connections => "nav-connections",
            Page::Logs => "nav-logs",
            Page::Settings => "nav-settings",
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Page::Home => "概览",
            Page::Proxies => "代理节点",
            Page::Profiles => "订阅配置",
            Page::Rules => "分流规则",
            Page::Connections => "实时连接",
            Page::Logs => "运行日志",
            Page::Settings => "系统设置",
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Page::Home => IconName::LayoutDashboard,
            Page::Proxies => IconName::Globe,
            Page::Profiles => IconName::FileText,
            Page::Rules => IconName::Map,
            Page::Connections => IconName::Network,
            Page::Logs => IconName::SquareTerminal,
            Page::Settings => IconName::Settings,
        }
    }
}

pub struct MainView {
    state: Entity<AppState>,
    page: Page,
    proxies_view: Entity<ProxiesView>,
    profiles_view: Entity<ProfilesView>,
    rules_view: Entity<RulesView>,
    connections_view: Entity<ConnectionsView>,
    logs_view: Entity<LogsView>,
    settings_view: Entity<SettingsView>,
}

impl MainView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let proxies_view = cx.new(|cx| ProxiesView::new(state.clone(), window, cx));
        let profiles_view = cx.new(|cx| ProfilesView::new(state.clone(), window, cx));
        let rules_view = cx.new(|cx| RulesView::new(state.clone(), window, cx));
        let connections_view = cx.new(|cx| ConnectionsView::new(state.clone(), window, cx));
        let logs_view = cx.new(|cx| LogsView::new(state.clone(), cx));
        let settings_view = cx.new(|cx| SettingsView::new(state.clone(), window, cx));

        cx.observe(&state, |_, _, cx| cx.notify()).detach();

        // Apply saved theme and auto-start (or auto-fetch) core if configured.
        let (dark_mode, auto_start, core_exists) = {
            let s = state.read(cx);
            (
                s.settings.dark_mode,
                s.settings.auto_start_core,
                s.core_binary_exists(),
            )
        };
        if dark_mode {
            Theme::change(ThemeMode::Dark, Some(window), cx);
        }
        if auto_start {
            if core_exists {
                state.update(cx, |s, cx| s.start_core(window, cx));
            } else {
                // Zero-click fallback: if no bundled/managed core is present yet, fetch it automatically.
                state.update(cx, |s, cx| s.download_core(window, cx));
            }
        }

        Self {
            state,
            page: Page::Home,
            proxies_view,
            profiles_view,
            rules_view,
            connections_view,
            logs_view,
            settings_view,
        }
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (running, traffic, dark_mode, mode_label) = {
            let s = self.state.read(cx);
            (
                s.core_running,
                s.traffic,
                s.settings.dark_mode,
                s.settings.mode.label(),
            )
        };

        let st_theme = self.state.clone();

        let sidebar = v_flex()
            .w(px(224.))
            .h_full()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .p_4()
            .gap_4()
            // Brand header
            .child(
                h_flex()
                    .px_1()
                    .py_1()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .size(px(36.))
                            .rounded(px(10.))
                            .bg(theme.primary)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Globe)
                                    .size(px(19.))
                                    .text_color(theme.primary_foreground),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.sidebar_foreground)
                                    .child("Clash Verge GP"),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .child(div().size(px(7.)).rounded_full().bg(if running {
                                        theme.green
                                    } else {
                                        theme.muted_foreground.opacity(0.6)
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(if running { "运行中" } else { "已停止" }),
                                    ),
                            ),
                    ),
            )
            // Navigation
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(4.))
                    .children(Page::ALL.iter().map(|&p| {
                        let active = self.page == p;
                        h_flex()
                            .id(p.id())
                            .w_full()
                            .px_3()
                            .py(px(9.))
                            .gap_3()
                            .items_center()
                            .rounded(px(9.))
                            .cursor_pointer()
                            .bg(if active {
                                theme.primary.opacity(0.14)
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(|el| {
                                el.bg(if active {
                                    theme.primary.opacity(0.18)
                                } else {
                                    theme.sidebar_accent.opacity(0.65)
                                })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.page = p;
                                match p {
                                    Page::Proxies => {
                                        this.state.update(cx, |s, cx| s.refresh_proxies(cx));
                                    }
                                    Page::Rules => {
                                        this.state.update(cx, |s, cx| s.refresh_rules(cx));
                                    }
                                    _ => {}
                                }
                                cx.notify();
                            }))
                            .child(Icon::new(p.icon()).size(px(16.)).text_color(if active {
                                theme.primary
                            } else {
                                theme.muted_foreground
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active {
                                        theme.primary
                                    } else {
                                        theme.sidebar_foreground
                                    })
                                    .child(p.label()),
                            )
                    })),
            )
            // Bottom live traffic card + theme toggle
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .rounded(px(10.))
                    .bg(theme.background.opacity(0.65))
                    .border_1()
                    .border_color(theme.sidebar_border)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(Tag::secondary().small().child(format!("{mode_label}模式")))
                            .child(
                                Button::new("sidebar-theme-toggle")
                                    .ghost()
                                    .xsmall()
                                    .icon(if dark_mode {
                                        IconName::Sun
                                    } else {
                                        IconName::Moon
                                    })
                                    .on_click(move |_, window, cx| {
                                        st_theme.update(cx, |s, cx| {
                                            s.toggle_dark_mode(!dark_mode, window, cx)
                                        });
                                    }),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap(px(3.))
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(div().text_color(theme.green).child("↓ 下载"))
                                    .child(
                                        div()
                                            .text_color(theme.foreground)
                                            .child(format_speed(traffic.down)),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(div().text_color(theme.blue).child("↑ 上传"))
                                    .child(
                                        div()
                                            .text_color(theme.foreground)
                                            .child(format_speed(traffic.up)),
                                    ),
                            ),
                    ),
            );

        let content: AnyElement = match self.page {
            Page::Home => home::render_home(&self.state, window, cx).into_any_element(),
            Page::Proxies => self.proxies_view.clone().into_any_element(),
            Page::Profiles => self.profiles_view.clone().into_any_element(),
            Page::Rules => self.rules_view.clone().into_any_element(),
            Page::Connections => self.connections_view.clone().into_any_element(),
            Page::Logs => self.logs_view.clone().into_any_element(),
            Page::Settings => self.settings_view.clone().into_any_element(),
        };

        let title_bar = TitleBar::new().child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .pr_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().size(px(8.)).rounded_full().bg(if running {
                            theme.green
                        } else {
                            theme.muted_foreground.opacity(0.6)
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Clash Verge GP"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("{mode_label}模式")),
                ),
        );

        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(title_bar)
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(sidebar)
                    .child(div().flex_1().h_full().overflow_hidden().child(content)),
            )
    }
}
