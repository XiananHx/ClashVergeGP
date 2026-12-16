//! Overview / dashboard page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::settings::ProxyMode;
use crate::core::{ShellKind, format_bytes, format_speed, shell_proxy_command};
use crate::state::AppState;
use crate::ui::style::{icon_badge, inner_tile, page_header, segmented_pill, surface_card};

pub fn render_home(
    state: &Entity<AppState>,
    _window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let s = state.read(cx);

    let running = s.core_running;
    let busy = s.core_busy;
    let busy_text = s.core_busy_text.clone();
    let core_exists = s.core_binary_exists();
    let version = s
        .core_version
        .clone()
        .unwrap_or_else(|| if core_exists { "已就绪".into() } else { "未安装".into() });
    let mode = s.settings.mode;
    let sys_proxy = s.settings.system_proxy;
    let tun_enable = s.settings.tun_enable;
    let tun_stack = s.settings.tun_stack.clone();
    let is_elevated = s.is_elevated;
    let mixed_port = s.settings.mixed_port;
    let profile_name = s
        .current_profile()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "尚未选择订阅配置".into());
    let group_count = s.group_names.len();
    let traffic = s.traffic;
    let total_up = s.connections.upload_total;
    let total_down = s.connections.download_total;
    let active_conns = s
        .connections
        .connections
        .as_ref()
        .map(|v| v.len())
        .unwrap_or(0);
    let mem = s.memory_inuse;
    let history: Vec<(u64, u64)> = s.traffic_history.iter().map(|t| (t.up, t.down)).collect();

    let state_start = state.clone();
    let state_stop = state.clone();
    let state_dl = state.clone();
    let state_sys = state.clone();
    let state_tun = state.clone();

    let max_speed = history
        .iter()
        .map(|(u, d)| (*u).max(*d))
        .max()
        .unwrap_or(1)
        .max(1024);

    let mode_desc = match mode {
        ProxyMode::Rule => "按分流规则智能路由国内外流量",
        ProxyMode::Global => "所有流量统一通过 GLOBAL 代理组转发",
        ProxyMode::Direct => "所有流量直连，不经过任何代理节点",
    };

    div()
        .id("home-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .child(
            v_flex()
                .p_6()
                .gap_5()
                // Header
                .child(page_header(
                    &theme,
                    "概览",
                    format!("当前配置：{profile_name}  ·  {group_count} 个代理组"),
                    h_flex().gap_2().items_center().child(if running {
                        Tag::success().child(format!("内核运行中 · {version}"))
                    } else if busy {
                        Tag::warning().child(busy_text.clone())
                    } else {
                        Tag::secondary().child("内核已停止")
                    }),
                ))
                // Row 1: Unified Proxy & TUN Takeover Card + Core Control Card
                .child(
                    h_flex()
                        .gap_4()
                        .items_stretch()
                        // Left (wider): Network Takeover (System Proxy + TUN side-by-side) & Proxy Mode
                        .child(
                            surface_card(&theme)
                                .flex_1()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .child(
                                            v_flex()
                                                .gap(px(2.))
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(theme.foreground)
                                                        .child("网络接管与代理模式"),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(mode_desc),
                                                ),
                                        )
                                        .child(
                                            segmented_pill(&theme).children(
                                                ProxyMode::ALL.iter().map(|&m| {
                                                    let st = state.clone();
                                                    let active = m == mode;
                                                    let btn = Button::new(SharedString::from(
                                                        format!("home-mode-{}", m.as_str()),
                                                    ))
                                                    .small()
                                                    .label(m.label())
                                                    .on_click(move |_, window, cx| {
                                                        st.update(cx, |s, cx| {
                                                            s.set_mode(m, window, cx)
                                                        });
                                                    });
                                                    if active { btn.primary() } else { btn.ghost() }
                                                }),
                                            ),
                                        ),
                                )
                                // Two side-by-side toggle tiles: System Proxy + TUN
                                .child(
                                    h_flex()
                                        .gap_3()
                                        .child(
                                            inner_tile(&theme, sys_proxy, theme.primary)
                                                .flex_1()
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(icon_badge(
                                                            IconName::Globe,
                                                            if sys_proxy {
                                                                theme.primary
                                                            } else {
                                                                theme.muted_foreground
                                                            },
                                                        ))
                                                        .child(
                                                            Switch::new("home-sysproxy")
                                                                .checked(sys_proxy)
                                                                .on_click(move |checked, window, cx| {
                                                                    let enable = *checked;
                                                                    state_sys.update(cx, |s, cx| {
                                                                        s.toggle_system_proxy(
                                                                            enable, window, cx,
                                                                        )
                                                                    });
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    v_flex()
                                                        .gap(px(2.))
                                                        .pt_1()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.foreground)
                                                                .child("系统代理"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.muted_foreground)
                                                                .child(format!(
                                                                    "127.0.0.1:{mixed_port}"
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            inner_tile(&theme, tun_enable, theme.green)
                                                .flex_1()
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(icon_badge(
                                                            IconName::Network,
                                                            if tun_enable {
                                                                theme.green
                                                            } else {
                                                                theme.muted_foreground
                                                            },
                                                        ))
                                                        .child(
                                                            Switch::new("home-tun")
                                                                .checked(tun_enable)
                                                                .on_click(move |checked, window, cx| {
                                                                    let enable = *checked;
                                                                    state_tun.update(cx, |s, cx| {
                                                                        s.toggle_tun(
                                                                            enable, window, cx,
                                                                        )
                                                                    });
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    v_flex()
                                                        .gap(px(2.))
                                                        .pt_1()
                                                        .child(
                                                            h_flex()
                                                                .gap_2()
                                                                .items_center()
                                                                .child(
                                                                    div()
                                                                        .text_sm()
                                                                        .font_weight(
                                                                            FontWeight::SEMIBOLD,
                                                                        )
                                                                        .text_color(
                                                                            theme.foreground,
                                                                        )
                                                                        .child("虚拟网卡 (TUN)"),
                                                                )
                                                                .when(!is_elevated, |el| {
                                                                    el.child(
                                                                        Tag::warning()
                                                                            .small()
                                                                            .child("需提权"),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.muted_foreground)
                                                                .child(format!(
                                                                    "{tun_stack} 协议栈 · 全局接管"
                                                                )),
                                                        ),
                                                ),
                                        ),
                                ),
                        )
                        // Right: Core Engine & Quick Tools
                        .child(
                            surface_card(&theme)
                                .w(px(320.))
                                .justify_between()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .child(
                                            h_flex()
                                                .gap_3()
                                                .items_center()
                                                .child(icon_badge(
                                                    IconName::Cpu,
                                                    if running {
                                                        theme.green
                                                    } else {
                                                        theme.muted_foreground
                                                    },
                                                ))
                                                .child(
                                                    v_flex()
                                                        .gap(px(2.))
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.foreground)
                                                                .child("Mihomo 内核"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.muted_foreground)
                                                                .child(version),
                                                        ),
                                                ),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .when(!core_exists, |el| {
                                            el.child(
                                                Button::new("home-download-core")
                                                    .primary()
                                                    .small()
                                                    .w_full()
                                                    .loading(busy)
                                                    .label("下载内核")
                                                    .on_click(move |_, window, cx| {
                                                        state_dl.update(cx, |s, cx| {
                                                            s.download_core(window, cx)
                                                        });
                                                    }),
                                            )
                                        })
                                        .when(core_exists && !running, |el| {
                                            el.child(
                                                Button::new("home-start-core")
                                                    .primary()
                                                    .small()
                                                    .w_full()
                                                    .icon(IconName::Play)
                                                    .loading(busy)
                                                    .label("启动内核")
                                                    .on_click(move |_, window, cx| {
                                                        state_start.update(cx, |s, cx| {
                                                            s.start_core(window, cx)
                                                        });
                                                    }),
                                            )
                                        })
                                        .when(running, |el| {
                                            let state_restart = state.clone();
                                            el.child(
                                                Button::new("home-restart-core")
                                                    .small()
                                                    .flex_1()
                                                    .outline()
                                                    .icon(IconName::RotateCw)
                                                    .loading(busy)
                                                    .label("重启")
                                                    .on_click(move |_, window, cx| {
                                                        state_restart.update(cx, |s, cx| {
                                                            s.start_core(window, cx)
                                                        });
                                                    }),
                                            )
                                            .child(
                                                Button::new("home-stop-core")
                                                    .danger()
                                                    .small()
                                                    .flex_1()
                                                    .icon(IconName::Square)
                                                    .disabled(busy)
                                                    .label("停止")
                                                    .on_click(move |_, window, cx| {
                                                        state_stop.update(cx, |s, cx| {
                                                            s.stop_core(window, cx)
                                                        });
                                                    }),
                                            )
                                        }),
                                )
                                .child(
                                    Button::new("home-copy-env")
                                        .small()
                                        .ghost()
                                        .w_full()
                                        .icon(IconName::Copy)
                                        .label("复制终端代理环境变量")
                                        .on_click(move |_, window, cx| {
                                            let shell = ShellKind::default_for_os();
                                            let cmd = shell_proxy_command(mixed_port, shell);
                                            cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                                            window.push_notification(
                                                Notification::success(format!(
                                                    "已复制 {} 代理命令",
                                                    shell.label()
                                                )),
                                                cx,
                                            );
                                        }),
                                ),
                        ),
                )
                // Row 2: 4 KPI Cards
                .child(
                    h_flex()
                        .gap_4()
                        .child(stat_card(
                            &theme,
                            IconName::ArrowDown,
                            "下载速度",
                            format_speed(traffic.down),
                            format!("累计 {}", format_bytes(total_down)),
                            theme.green,
                        ))
                        .child(stat_card(
                            &theme,
                            IconName::ArrowUp,
                            "上传速度",
                            format_speed(traffic.up),
                            format!("累计 {}", format_bytes(total_up)),
                            theme.blue,
                        ))
                        .child(stat_card(
                            &theme,
                            IconName::Network,
                            "活跃连接",
                            active_conns.to_string(),
                            "当前活跃会话数".into(),
                            theme.primary,
                        ))
                        .child(stat_card(
                            &theme,
                            IconName::MemoryStick,
                            "内核内存",
                            format_bytes(mem),
                            "Mihomo 实时占用".into(),
                            theme.yellow,
                        )),
                )
                // Row 3: Realtime Traffic Bar Chart
                .child(
                    surface_card(&theme)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.foreground)
                                                .child("实时流量趋势"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(format!(
                                                    "最近 60 秒  ·  峰值 {}",
                                                    format_speed(max_speed)
                                                )),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap_4()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(
                                            h_flex()
                                                .gap(px(6.))
                                                .items_center()
                                                .child(
                                                    div()
                                                        .size(px(8.))
                                                        .rounded_full()
                                                        .bg(theme.green),
                                                )
                                                .child("下载"),
                                        )
                                        .child(
                                            h_flex()
                                                .gap(px(6.))
                                                .items_center()
                                                .child(
                                                    div()
                                                        .size(px(8.))
                                                        .rounded_full()
                                                        .bg(theme.blue),
                                                )
                                                .child("上传"),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .h(px(136.))
                                .w_full()
                                .items_end()
                                .gap(px(3.))
                                .pt_2()
                                .px_1()
                                .border_b_1()
                                .border_color(theme.border.opacity(0.6))
                                .children((0..60).map(|i| {
                                    let offset = 60usize.saturating_sub(history.len());
                                    let (up, down) = if i >= offset {
                                        history[i - offset]
                                    } else {
                                        (0, 0)
                                    };
                                    let down_h = ((down as f32 / max_speed as f32) * 116.0)
                                        .clamp(2.0, 116.0);
                                    let up_h =
                                        ((up as f32 / max_speed as f32) * 116.0).clamp(1.0, 116.0);
                                    h_flex()
                                        .flex_1()
                                        .h_full()
                                        .items_end()
                                        .gap(px(1.))
                                        .child(
                                            div()
                                                .flex_1()
                                                .h(px(down_h))
                                                .rounded_t(px(2.))
                                                .bg(if down > 0 {
                                                    theme.green.opacity(0.85)
                                                } else {
                                                    theme.muted.opacity(0.6)
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .h(px(up_h))
                                                .rounded_t(px(2.))
                                                .bg(if up > 0 {
                                                    theme.blue.opacity(0.85)
                                                } else {
                                                    theme.muted.opacity(0.4)
                                                }),
                                        )
                                })),
                        ),
                ),
        )
}

fn stat_card(
    theme: &Theme,
    icon: IconName,
    title: &'static str,
    value: String,
    subtitle: String,
    accent: Hsla,
) -> Div {
    surface_card(theme)
        .flex_1()
        .p_4()
        .gap_3()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(title),
                )
                .child(icon_badge(icon, accent)),
        )
        .child(
            v_flex()
                .gap(px(2.))
                .child(
                    div()
                        .text_xl()
                        .font_family(theme.mono_font_family.clone())
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child(value),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(subtitle),
                ),
        )
}
