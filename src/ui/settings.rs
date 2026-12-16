//! Settings page with category tabs: General & Core, Network & TUN, Hotkeys, Backup & Sync.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::mihomo;
use crate::core::paths;
use crate::core::settings::WebDavConfig;
use crate::core::{ShellKind, shell_proxy_command};
use crate::state::AppState;
use crate::ui::style::{icon_badge, inner_tile, page_header, segmented_pill, surface_card};

const TUN_STACKS: [&str; 3] = ["mixed", "system", "gvisor"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Network,
    Hotkeys,
    Backup,
}

impl SettingsTab {
    const ALL: [(SettingsTab, &'static str); 4] = [
        (SettingsTab::General, "常规与内核"),
        (SettingsTab::Network, "网络与 TUN"),
        (SettingsTab::Hotkeys, "全局快捷键"),
        (SettingsTab::Backup, "备份与同步"),
    ];
}

pub struct SettingsView {
    state: Entity<AppState>,
    tab: SettingsTab,
    mixed_port: Entity<InputState>,
    controller_port: Entity<InputState>,
    delay_url: Entity<InputState>,
    github_mirror: Entity<InputState>,
    proxy_bypass: Entity<InputState>,
    tun_mtu: Entity<InputState>,
    hk_window: Entity<InputState>,
    hk_sysproxy: Entity<InputState>,
    hk_tun: Entity<InputState>,
    hk_mode: Entity<InputState>,
    webdav_url: Entity<InputState>,
    webdav_user: Entity<InputState>,
    webdav_pass: Entity<InputState>,
    webdav_name: Entity<InputState>,
}

impl SettingsView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = state.read(cx).settings.clone();
        let mixed_port =
            cx.new(|cx| InputState::new(window, cx).default_value(s.mixed_port.to_string()));
        let controller_port =
            cx.new(|cx| InputState::new(window, cx).default_value(s.controller_port.to_string()));
        let delay_url = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.delay_test_url.clone())
                .placeholder("https://www.gstatic.com/generate_204")
        });
        let github_mirror = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.github_mirror.clone())
                .placeholder("可选，如 https://ghfast.top")
        });
        let proxy_bypass =
            cx.new(|cx| InputState::new(window, cx).default_value(s.proxy_bypass.clone()));

        let tun_mtu = cx.new(|cx| InputState::new(window, cx).default_value(s.tun_mtu.to_string()));

        let hk_window = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.hotkeys.toggle_window.clone())
                .placeholder("如 Alt+Shift+V（留空禁用）")
        });
        let hk_sysproxy = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.hotkeys.toggle_sysproxy.clone())
                .placeholder("如 Alt+Shift+P（留空禁用）")
        });
        let hk_tun = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.hotkeys.toggle_tun.clone())
                .placeholder("如 Alt+Shift+T（留空禁用）")
        });
        let hk_mode = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.hotkeys.cycle_mode.clone())
                .placeholder("如 Alt+Shift+M（留空禁用）")
        });

        let webdav_url = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.webdav.url.clone())
                .placeholder("https://dav.jianguoyun.com/dav/clash-verge-gp")
        });
        let webdav_user = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.webdav.username.clone())
                .placeholder("WebDAV 用户名")
        });
        let webdav_pass = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .default_value(s.webdav.password.clone())
                .placeholder("WebDAV 应用密码")
        });
        let webdav_name = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(s.webdav.backup_name.clone())
                .placeholder("clash-verge-gp-backup.zip")
        });

        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            tab: SettingsTab::General,
            mixed_port,
            controller_port,
            delay_url,
            github_mirror,
            proxy_bypass,
            tun_mtu,
            hk_window,
            hk_sysproxy,
            hk_tun,
            hk_mode,
            webdav_url,
            webdav_user,
            webdav_pass,
            webdav_name,
        }
    }

    fn current_webdav(&self, cx: &App) -> WebDavConfig {
        WebDavConfig {
            url: self.webdav_url.read(cx).value().trim().to_string(),
            username: self.webdav_user.read(cx).value().trim().to_string(),
            password: self.webdav_pass.read(cx).value().to_string(),
            backup_name: self.webdav_name.read(cx).value().trim().to_string(),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mixed_port: u16 = match self.mixed_port.read(cx).value().trim().parse() {
            Ok(p) if p > 0 => p,
            _ => {
                window.push_notification(Notification::error("混合端口必须是 1-65535 的整数"), cx);
                return;
            }
        };
        let controller_port: u16 = match self.controller_port.read(cx).value().trim().parse() {
            Ok(p) if p > 0 => p,
            _ => {
                window.push_notification(Notification::error("控制端口必须是 1-65535 的整数"), cx);
                return;
            }
        };
        let tun_mtu: u32 = match self.tun_mtu.read(cx).value().trim().parse() {
            Ok(m) if (576..=65535).contains(&m) => m,
            _ => {
                window.push_notification(Notification::error("TUN MTU 必须在 576-65535 之间"), cx);
                return;
            }
        };

        let mut next = self.state.read(cx).settings.clone();
        next.mixed_port = mixed_port;
        next.controller_port = controller_port;
        next.delay_test_url = self.delay_url.read(cx).value().trim().to_string();
        next.github_mirror = self.github_mirror.read(cx).value().trim().to_string();
        next.proxy_bypass = self.proxy_bypass.read(cx).value().trim().to_string();
        next.tun_mtu = tun_mtu;
        next.hotkeys.toggle_window = self.hk_window.read(cx).value().trim().to_string();
        next.hotkeys.toggle_sysproxy = self.hk_sysproxy.read(cx).value().trim().to_string();
        next.hotkeys.toggle_tun = self.hk_tun.read(cx).value().trim().to_string();
        next.hotkeys.cycle_mode = self.hk_mode.read(cx).value().trim().to_string();
        next.webdav = self.current_webdav(cx);

        self.state
            .update(cx, |s, cx| s.save_settings(next, window, cx));
    }

    fn import_local_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择备份 ZIP 文件".into()),
        });
        let state = self.state.clone();
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = cx.update(|window, cx| {
                        state.update(cx, |s, cx| s.import_local_backup(path, window, cx));
                    });
                }
            }
        })
        .detach();
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = self.state.read(cx);
        let core_path = s.settings.core_binary().display().to_string();
        let core_version = s
            .core_version
            .clone()
            .unwrap_or_else(|| "未检测到内核".into());
        let core_busy = s.core_busy;
        let geo_busy = s.geo_busy;
        let backup_busy = s.backup_busy;
        let is_elevated = s.is_elevated;
        let geo_status = mihomo::geo_files_status();
        let mixed_port_val = s.settings.mixed_port;
        let sys_proxy = s.settings.system_proxy;
        let allow_lan = s.settings.allow_lan;
        let ipv6 = s.settings.ipv6;
        let tun_enable = s.settings.tun_enable;
        let tun_stack = s.settings.tun_stack.clone();
        let tun_strict = s.settings.tun_strict_route;
        let auto_start_core = s.settings.auto_start_core;
        let close_to_tray = s.settings.close_to_tray;
        let auto_launch = s.auto_launch_enabled;
        let dark_mode = s.settings.dark_mode;

        let st_dl = self.state.clone();
        let st_geo = self.state.clone();
        let st_sys = self.state.clone();
        let st_lan = self.state.clone();
        let st_ipv6 = self.state.clone();
        let st_tun = self.state.clone();
        let st_tun_strict = self.state.clone();
        let st_auto = self.state.clone();
        let st_tray = self.state.clone();
        let st_autolaunch = self.state.clone();
        let st_theme = self.state.clone();
        let st_export = self.state.clone();

        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            // Header
            .child(page_header(
                &theme,
                "系统设置",
                "管理内核、网络接管、全局快捷键与云端备份",
                Button::new("save-settings")
                    .primary()
                    .small()
                    .icon(IconName::Check)
                    .label("保存设置")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save(window, cx);
                    })),
            ))
            // Category Tabs
            .child(
                h_flex().child(
                    segmented_pill(&theme).children(SettingsTab::ALL.iter().enumerate().map(
                        |(i, &(tab, label))| {
                            let active = self.tab == tab;
                            let btn = Button::new(SharedString::from(format!("settings-tab-{i}")))
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.tab = tab;
                                    cx.notify();
                                }));
                            if active { btn.primary() } else { btn.ghost() }
                        },
                    )),
                ),
            )
            // Scrollable Tab Body
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .gap_4()
                            .pb_6()
                            // Tab 1: General & Core
                            .when(self.tab == SettingsTab::General, |el| {
                                el.child(
                                    section(&theme, "Mihomo 内核与 Geo 数据库")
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
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(theme.foreground)
                                                                .child(format!(
                                                                    "当前内核版本: {core_version}"
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.muted_foreground)
                                                                .child(core_path),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .child(
                                                            Button::new("open-app-dir")
                                                                .small()
                                                                .outline()
                                                                .icon(IconName::FolderOpen)
                                                                .label("配置目录")
                                                                .on_click(|_, _, cx| {
                                                                    cx.reveal_path(
                                                                        &paths::app_home(),
                                                                    );
                                                                }),
                                                        )
                                                        .child(
                                                            Button::new("download-core-btn")
                                                                .primary()
                                                                .small()
                                                                .loading(core_busy)
                                                                .label("下载 / 更新内核")
                                                                .on_click(move |_, window, cx| {
                                                                    st_dl.update(cx, |s, cx| {
                                                                        s.download_core(window, cx)
                                                                    });
                                                                }),
                                                        ),
                                                ),
                                        )
                                        .child(form_row(
                                            &theme,
                                            "GitHub 下载镜像前缀",
                                            div().w(px(360.)).child(Input::new(&self.github_mirror)),
                                        ))
                                        .child(
                                            h_flex()
                                                .justify_between()
                                                .items_center()
                                                .pt_1()
                                                .child(
                                                    v_flex()
                                                        .gap(px(2.))
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .text_color(theme.foreground)
                                                                .child("Geo 数据库 (GeoIP / GeoSite / MMDB)"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.muted_foreground)
                                                                .child(geo_status),
                                                        ),
                                                )
                                                .child(
                                                    Button::new("update-geo-btn")
                                                        .small()
                                                        .outline()
                                                        .icon(IconName::RefreshCw)
                                                        .loading(geo_busy)
                                                        .label("更新 Geo 数据库")
                                                        .on_click(move |_, window, cx| {
                                                            st_geo.update(cx, |s, cx| {
                                                                s.update_geo(window, cx)
                                                            });
                                                        }),
                                                ),
                                        ),
                                )
                                .child(
                                    section(&theme, "常规行为与外观")
                                        .child(form_row(
                                            &theme,
                                            "开机自启",
                                            Switch::new("sw-auto-launch")
                                                .checked(auto_launch)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_autolaunch.update(cx, |s, cx| {
                                                        s.toggle_auto_launch(val, window, cx)
                                                    });
                                                }),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "关闭窗口时最小化到托盘",
                                            Switch::new("sw-close-to-tray")
                                                .checked(close_to_tray)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_tray.update(cx, |s, cx| {
                                                        let mut next = s.settings.clone();
                                                        next.close_to_tray = val;
                                                        s.save_settings(next, window, cx);
                                                    });
                                                }),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "启动时自动运行内核",
                                            Switch::new("sw-auto-start")
                                                .checked(auto_start_core)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_auto.update(cx, |s, cx| {
                                                        let mut next = s.settings.clone();
                                                        next.auto_start_core = val;
                                                        s.save_settings(next, window, cx);
                                                    });
                                                }),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "深色模式",
                                            Switch::new("sw-dark-mode")
                                                .checked(dark_mode)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_theme.update(cx, |s, cx| {
                                                        s.toggle_dark_mode(val, window, cx)
                                                    });
                                                }),
                                        )),
                                )
                            })
                            // Tab 2: Network & TUN
                            .when(self.tab == SettingsTab::Network, |el| {
                                el.child(
                                    // Side-by-side System Proxy + TUN toggle banner
                                    h_flex()
                                        .gap_4()
                                        .child(
                                            inner_tile(&theme, sys_proxy, theme.primary)
                                                .flex_1()
                                                .p_4()
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(
                                                            h_flex()
                                                                .gap_3()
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
                                                                    v_flex()
                                                                        .gap(px(2.))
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
                                                                                .child(format!("127.0.0.1:{mixed_port_val}")),
                                                                        ),
                                                                ),
                                                        )
                                                        .child(
                                                            Switch::new("settings-sysproxy")
                                                                .checked(sys_proxy)
                                                                .on_click(move |checked, window, cx| {
                                                                    let val = *checked;
                                                                    st_sys.update(cx, |s, cx| {
                                                                        s.toggle_system_proxy(val, window, cx)
                                                                    });
                                                                }),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            inner_tile(&theme, tun_enable, theme.green)
                                                .flex_1()
                                                .p_4()
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(
                                                            h_flex()
                                                                .gap_3()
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
                                                                    v_flex()
                                                                        .gap(px(2.))
                                                                        .child(
                                                                            h_flex()
                                                                                .gap_2()
                                                                                .items_center()
                                                                                .child(
                                                                                    div()
                                                                                        .text_sm()
                                                                                        .font_weight(FontWeight::SEMIBOLD)
                                                                                        .text_color(theme.foreground)
                                                                                        .child("虚拟网卡 (TUN)"),
                                                                                )
                                                                                .child(if is_elevated {
                                                                                    Tag::success().small().child("已提权")
                                                                                } else {
                                                                                    Tag::warning().small().child("需管理员")
                                                                                }),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .text_xs()
                                                                                .text_color(theme.muted_foreground)
                                                                                .child("接管所有不走系统代理的应用"),
                                                                        ),
                                                                ),
                                                        )
                                                        .child(
                                                            Switch::new("sw-tun-enable")
                                                                .checked(tun_enable)
                                                                .on_click(move |checked, window, cx| {
                                                                    let val = *checked;
                                                                    st_tun.update(cx, |s, cx| {
                                                                        s.toggle_tun(val, window, cx)
                                                                    });
                                                                }),
                                                        ),
                                                ),
                                        ),
                                )
                                .child(
                                    section(&theme, "端口与网络参数")
                                        .child(form_row(
                                            &theme,
                                            "混合端口 (HTTP + SOCKS5)",
                                            div().w(px(140.)).child(Input::new(&self.mixed_port)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "外部控制端口 (External Controller)",
                                            div().w(px(140.)).child(Input::new(&self.controller_port)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "允许局域网连接 (Allow LAN)",
                                            Switch::new("sw-allow-lan")
                                                .checked(allow_lan)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_lan.update(cx, |s, cx| {
                                                        let mut next = s.settings.clone();
                                                        next.allow_lan = val;
                                                        s.save_settings(next, window, cx);
                                                    });
                                                }),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "启用 IPv6",
                                            Switch::new("sw-ipv6")
                                                .checked(ipv6)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_ipv6.update(cx, |s, cx| {
                                                        let mut next = s.settings.clone();
                                                        next.ipv6 = val;
                                                        s.save_settings(next, window, cx);
                                                    });
                                                }),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "测延迟 URL",
                                            div().w(px(360.)).child(Input::new(&self.delay_url)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "系统代理绕过列表 (Bypass)",
                                            div().w(px(360.)).child(Input::new(&self.proxy_bypass)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "复制终端代理命令",
                                            h_flex().gap_2().children(
                                                [
                                                    ShellKind::PowerShell,
                                                    ShellKind::Bash,
                                                    ShellKind::Cmd,
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                .map(|(i, shell)| {
                                                    Button::new(SharedString::from(format!(
                                                        "copy-shell-{i}"
                                                    )))
                                                    .small()
                                                    .outline()
                                                    .icon(IconName::Copy)
                                                    .label(shell.label())
                                                    .on_click(move |_, window, cx| {
                                                        let cmd = shell_proxy_command(
                                                            mixed_port_val,
                                                            shell,
                                                        );
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(cmd),
                                                        );
                                                        window.push_notification(
                                                            Notification::success(format!(
                                                                "已复制 {} 代理命令",
                                                                shell.label()
                                                            )),
                                                            cx,
                                                        );
                                                    })
                                                }),
                                            ),
                                        )),
                                )
                                .child(
                                    section(&theme, "TUN 高级选项")
                                        .child(form_row(
                                            &theme,
                                            "协议栈 (Stack)",
                                            segmented_pill(&theme).children(
                                                TUN_STACKS.iter().map(|&stack| {
                                                    let st = self.state.clone();
                                                    let active = tun_stack.eq_ignore_ascii_case(stack);
                                                    let btn = Button::new(SharedString::from(
                                                        format!("tun-stack-{stack}"),
                                                    ))
                                                    .small()
                                                    .label(stack)
                                                    .on_click(move |_, window, cx| {
                                                        st.update(cx, |s, cx| {
                                                            let mut next = s.settings.clone();
                                                            next.tun_stack = stack.to_string();
                                                            s.save_settings(next, window, cx);
                                                        });
                                                    });
                                                    if active { btn.primary() } else { btn.ghost() }
                                                }),
                                            ),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "MTU",
                                            div().w(px(140.)).child(Input::new(&self.tun_mtu)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "严格路由 (Strict Route)",
                                            Switch::new("sw-tun-strict")
                                                .checked(tun_strict)
                                                .on_click(move |checked, window, cx| {
                                                    let val = *checked;
                                                    st_tun_strict.update(cx, |s, cx| {
                                                        let mut next = s.settings.clone();
                                                        next.tun_strict_route = val;
                                                        s.save_settings(next, window, cx);
                                                    });
                                                }),
                                        )),
                                )
                            })
                            // Tab 3: Hotkeys
                            .when(self.tab == SettingsTab::Hotkeys, |el| {
                                el.child(
                                    section(
                                        &theme,
                                        "全局快捷键（格式如 Alt+Shift+V，留空禁用，点击右上角保存生效）",
                                    )
                                    .child(form_row(
                                        &theme,
                                        "显示 / 隐藏主窗口",
                                        div().w(px(240.)).child(Input::new(&self.hk_window)),
                                    ))
                                    .child(form_row(
                                        &theme,
                                        "开关系统代理",
                                        div().w(px(240.)).child(Input::new(&self.hk_sysproxy)),
                                    ))
                                    .child(form_row(
                                        &theme,
                                        "开关虚拟网卡 (TUN)",
                                        div().w(px(240.)).child(Input::new(&self.hk_tun)),
                                    ))
                                    .child(form_row(
                                        &theme,
                                        "循环切换代理模式",
                                        div().w(px(240.)).child(Input::new(&self.hk_mode)),
                                    )),
                                )
                            })
                            // Tab 4: Backup & Sync
                            .when(self.tab == SettingsTab::Backup, |el| {
                                el.child(
                                    section(&theme, "WebDAV 云端同步")
                                        .child(form_row(
                                            &theme,
                                            "WebDAV 目录地址",
                                            div().w(px(360.)).child(Input::new(&self.webdav_url)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "用户名",
                                            div().w(px(240.)).child(Input::new(&self.webdav_user)),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "密码 / 应用专用密码",
                                            div()
                                                .w(px(240.))
                                                .child(Input::new(&self.webdav_pass).mask_toggle()),
                                        ))
                                        .child(form_row(
                                            &theme,
                                            "备份文件名",
                                            div().w(px(240.)).child(Input::new(&self.webdav_name)),
                                        ))
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .pt_1()
                                                .child(
                                                    Button::new("webdav-test")
                                                        .small()
                                                        .outline()
                                                        .loading(backup_busy)
                                                        .label("测试连接")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            let cfg = this.current_webdav(cx);
                                                            this.state.update(cx, |s, cx| {
                                                                s.test_webdav(cfg, window, cx)
                                                            });
                                                        })),
                                                )
                                                .child(
                                                    Button::new("webdav-upload")
                                                        .primary()
                                                        .small()
                                                        .loading(backup_busy)
                                                        .label("备份到 WebDAV")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            let cfg = this.current_webdav(cx);
                                                            this.state.update(cx, |s, cx| {
                                                                s.upload_webdav(cfg, window, cx)
                                                            });
                                                        })),
                                                )
                                                .child(
                                                    Button::new("webdav-download")
                                                        .small()
                                                        .outline()
                                                        .loading(backup_busy)
                                                        .label("从 WebDAV 恢复")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            let cfg = this.current_webdav(cx);
                                                            this.state.update(cx, |s, cx| {
                                                                s.download_webdav(cfg, window, cx)
                                                            });
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    section(&theme, "本地压缩包备份")
                                        .child(
                                            h_flex()
                                                .justify_between()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child("打包 settings.json、profiles.json、merge.yaml 与全部订阅文件"),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .child(
                                                            Button::new("local-export")
                                                                .small()
                                                                .outline()
                                                                .label("导出本地 ZIP")
                                                                .on_click(move |_, window, cx| {
                                                                    st_export.update(cx, |s, cx| {
                                                                        s.export_local_backup(
                                                                            window, cx,
                                                                        )
                                                                    });
                                                                }),
                                                        )
                                                        .child(
                                                            Button::new("local-import")
                                                                .small()
                                                                .outline()
                                                                .label("导入本地 ZIP")
                                                                .on_click(cx.listener(
                                                                    |this, _, window, cx| {
                                                                        this.import_local_backup(
                                                                            window, cx,
                                                                        );
                                                                    },
                                                                )),
                                                        ),
                                                ),
                                        ),
                                )
                            }),
                    ),
            )
    }
}

fn section(theme: &Theme, title: &'static str) -> Div {
    surface_card(theme).gap_3().child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(title),
    )
}

fn form_row(theme: &Theme, label: &'static str, control: impl IntoElement) -> Div {
    h_flex()
        .justify_between()
        .items_center()
        .py_1()
        .child(div().text_sm().text_color(theme.foreground).child(label))
        .child(control)
}
