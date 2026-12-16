//! Subscription / profile management, profile editor, and global YAML Merge editor page.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::format_bytes;
use crate::core::merge;
use crate::core::paths;
use crate::core::profiles::ProfileKind;
use crate::state::AppState;
use crate::ui::style::{page_header, segmented_pill, surface_card};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProfilesTab {
    List,
    Merge,
}

const AUTO_UPDATE_OPTIONS: [(u32, &str); 4] = [
    (0, "关闭"),
    (6, "6小时"),
    (12, "12小时"),
    (24, "24小时"),
];

pub struct ProfilesView {
    state: Entity<AppState>,
    tab: ProfilesTab,
    url_input: Entity<InputState>,
    name_input: Entity<InputState>,
    merge_editor: Entity<TextareaState>,
    // Active profile being edited
    editing_id: Option<String>,
    editing_is_remote: bool,
    edit_name: Entity<InputState>,
    edit_url: Entity<InputState>,
    edit_yaml: Entity<TextareaState>,
}

impl ProfilesView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let url_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入订阅链接 (https://...)"));
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("备注名（可选）"));
        let merge_text = merge::load_merge_text();
        let merge_editor =
            cx.new(|cx| TextareaState::new(window, cx).rows(16).default_value(merge_text));

        let edit_name = cx.new(|cx| InputState::new(window, cx).placeholder("配置名称"));
        let edit_url =
            cx.new(|cx| InputState::new(window, cx).placeholder("订阅链接 (https://...)"));
        let edit_yaml = cx.new(|cx| TextareaState::new(window, cx).rows(16));

        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            tab: ProfilesTab::List,
            url_input,
            name_input,
            merge_editor,
            editing_id: None,
            editing_is_remote: false,
            edit_name,
            edit_url,
            edit_yaml,
        }
    }

    fn begin_edit(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let profile = self.state.read(cx).profiles.get(&id).cloned();
        let Some(profile) = profile else {
            return;
        };
        let yaml = std::fs::read_to_string(profile.path()).unwrap_or_default();
        self.editing_id = Some(profile.id.clone());
        self.editing_is_remote = profile.kind == ProfileKind::Remote;
        self.edit_name
            .update(cx, |s, cx| s.set_value(profile.name.clone(), window, cx));
        self.edit_url.update(cx, |s, cx| {
            s.set_value(profile.url.clone().unwrap_or_default(), window, cx)
        });
        self.edit_yaml
            .update(cx, |s, cx| s.set_value(yaml, window, cx));
        cx.notify();
    }

    fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.editing_id = None;
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing_id.clone() else {
            return;
        };
        let name = self.edit_name.read(cx).value().to_string();
        let url = if self.editing_is_remote {
            Some(self.edit_url.read(cx).value().to_string())
        } else {
            None
        };
        let yaml = self.edit_yaml.read(cx).value().to_string();

        let ok = self
            .state
            .update(cx, |s, cx| s.edit_profile(id, name, url, yaml, window, cx));
        if ok {
            self.editing_id = None;
            cx.notify();
        }
    }

    fn import_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.url_input.read(cx).value().to_string();
        let name = self.name_input.read(cx).value().to_string();
        if url.trim().is_empty() {
            return;
        }
        let name = if name.trim().is_empty() {
            None
        } else {
            Some(name)
        };
        self.url_input.update(cx, |s, cx| s.set_value("", window, cx));
        self.name_input.update(cx, |s, cx| s.set_value("", window, cx));
        self.state.update(cx, |s, cx| {
            s.import_remote_profile(url, name, window, cx);
        });
    }

    fn import_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 Clash YAML 配置文件".into()),
        });
        let state = self.state.clone();
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = cx.update(|window, cx| {
                        state.update(cx, |s, cx| s.import_local_profile(path, window, cx));
                    });
                }
            }
        })
        .detach();
    }

    fn save_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.merge_editor.read(cx).value().to_string();
        self.state
            .update(cx, |s, cx| s.save_merge(text, window, cx));
    }

    fn reset_merge_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.merge_editor
            .update(cx, |s, cx| s.set_value(merge::DEFAULT_MERGE_TEMPLATE, window, cx));
    }
}

impl Render for ProfilesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = self.state.read(cx);
        let busy = s.profile_busy;
        let current_id = s.settings.current_profile.clone();
        let items = s.profiles.items.clone();
        let enable_merge = s.settings.enable_merge;
        let auto_update_hours = s.settings.auto_update_interval_hours;

        let st_merge_sw = self.state.clone();
        let is_editing = self.editing_id.is_some();

        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            // Header
            .child(page_header(
                &theme,
                if is_editing { "编辑订阅配置" } else { "订阅配置" },
                if is_editing {
                    "修改配置名称、订阅链接或直接编辑 YAML 内容".to_string()
                } else {
                    format!(
                        "共 {} 个配置文件  ·  全局覆写：{}",
                        items.len(),
                        if enable_merge { "已启用" } else { "未启用" }
                    )
                },
                h_flex()
                    .gap_2()
                    .items_center()
                    .when(is_editing, |el| {
                        el.child(
                            Button::new("edit-profile-cancel")
                                .small()
                                .outline()
                                .label("取消")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_edit(cx);
                                })),
                        )
                        .child(
                            Button::new("edit-profile-save")
                                .primary()
                                .small()
                                .icon(IconName::Check)
                                .label("保存并应用")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_edit(window, cx);
                                })),
                        )
                    })
                    .when(!is_editing, |el| {
                        el.child(
                            segmented_pill(&theme)
                                .child({
                                    let btn = Button::new("profiles-tab-list")
                                        .small()
                                        .label("订阅列表")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tab = ProfilesTab::List;
                                            cx.notify();
                                        }));
                                    if self.tab == ProfilesTab::List {
                                        btn.primary()
                                    } else {
                                        btn.ghost()
                                    }
                                })
                                .child({
                                    let label = if enable_merge {
                                        "全局覆写 · 已启用"
                                    } else {
                                        "全局覆写 (Merge)"
                                    };
                                    let btn = Button::new("profiles-tab-merge")
                                        .small()
                                        .label(label)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tab = ProfilesTab::Merge;
                                            cx.notify();
                                        }));
                                    if self.tab == ProfilesTab::Merge {
                                        btn.primary()
                                    } else {
                                        btn.ghost()
                                    }
                                }),
                        )
                        .when(self.tab == ProfilesTab::List, |el| {
                            el.child(
                                Button::new("import-local-btn")
                                    .small()
                                    .outline()
                                    .icon(IconName::FolderOpen)
                                    .disabled(busy)
                                    .label("导入本地文件")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.import_local(window, cx);
                                    })),
                            )
                        })
                    }),
            ))
            // Inline Profile Editor View
            .when(is_editing, |el| {
                let is_remote = self.editing_is_remote;
                el.child(
                    surface_card(&theme)
                        .gap_3()
                        .child(
                            h_flex()
                                .gap_3()
                                .items_center()
                                .child(
                                    div()
                                        .w(px(76.))
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child("配置名称"),
                                )
                                .child(div().flex_1().child(Input::new(&self.edit_name))),
                        )
                        .when(is_remote, |el| {
                            el.child(
                                h_flex()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        div()
                                            .w(px(76.))
                                            .text_sm()
                                            .text_color(theme.muted_foreground)
                                            .child("订阅链接"),
                                    )
                                    .child(div().flex_1().child(Input::new(&self.edit_url))),
                            )
                        }),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("YAML 配置内容（保存前将自动校验语法）"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .font_family(theme.mono_font_family.clone())
                                .child(Textarea::new(&self.edit_yaml).h(px(360.))),
                        ),
                )
            })
            // Tab 1: Profiles list
            .when(!is_editing && self.tab == ProfilesTab::List, |el| {
                el.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().child(Input::new(&self.url_input)))
                        .child(div().w(px(180.)).child(Input::new(&self.name_input)))
                        .child(
                            Button::new("import-remote-btn")
                                .primary()
                                .icon(IconName::Plus)
                                .loading(busy)
                                .label("导入订阅")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.import_url(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .px_3()
                        .py_2()
                        .rounded(theme.radius)
                        .bg(theme.secondary.opacity(0.25))
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("远程订阅定时自动更新"),
                        )
                        .child(h_flex().gap_1().children(
                            AUTO_UPDATE_OPTIONS.iter().map(|&(hours, label)| {
                                let st = self.state.clone();
                                let active = auto_update_hours == hours;
                                let btn = Button::new(SharedString::from(format!(
                                    "auto-upd-{hours}"
                                )))
                                .xsmall()
                                .label(label)
                                .on_click(move |_, window, cx| {
                                    st.update(cx, |s, cx| {
                                        let mut next = s.settings.clone();
                                        next.auto_update_interval_hours = hours;
                                        s.save_settings(next, window, cx);
                                    });
                                });
                                if active { btn.primary() } else { btn.ghost() }
                            }),
                        )),
                )
                .when(items.is_empty(), |el| {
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
                                    .child("还没有任何订阅配置"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child("在上方粘贴订阅链接或导入本地 YAML 文件"),
                            ),
                    )
                })
                .when(!items.is_empty(), |el| {
                    el.child(
                        div()
                            .id("profiles-list-scroll")
                            .flex_1()
                            .overflow_y_scrollbar()
                            .child(v_flex().gap_3().pb_4().children(items.into_iter().map(
                                |profile| {
                                    let is_active =
                                        current_id.as_deref() == Some(profile.id.as_str());
                                    let id_sel = profile.id.clone();
                                    let id_upd = profile.id.clone();
                                    let id_edit = profile.id.clone();
                                    let id_del = profile.id.clone();
                                    let file_path = profile.path();
                                    let st_sel = self.state.clone();
                                    let st_upd = self.state.clone();
                                    let st_del = self.state.clone();

                                    let updated_str = format_ts(profile.updated_at);
                                    let usage_text = profile.info.as_ref().and_then(|info| {
                                        if info.total > 0 {
                                            Some(format!(
                                                "已用 {} / {}",
                                                format_bytes(info.used()),
                                                format_bytes(info.total)
                                            ))
                                        } else {
                                            None
                                        }
                                    });

                                    v_flex()
                                        .p_4()
                                        .gap_2()
                                        .rounded(px(12.))
                                        .border_1()
                                        .border_color(if is_active {
                                            theme.primary
                                        } else {
                                            theme.border
                                        })
                                        .bg(if is_active {
                                            theme.primary.opacity(0.08)
                                        } else {
                                            theme.secondary.opacity(0.30)
                                        })
                                        .child(
                                            h_flex()
                                                .justify_between()
                                                .items_center()
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_base()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.foreground)
                                                                .child(profile.name.clone()),
                                                        )
                                                        .child(match profile.kind {
                                                            ProfileKind::Remote => {
                                                                Tag::info().small().child("远程")
                                                            }
                                                            ProfileKind::Local => {
                                                                Tag::secondary().small().child("本地")
                                                            }
                                                        })
                                                        .when(is_active, |el| {
                                                            el.child(
                                                                Tag::success()
                                                                    .small()
                                                                    .child("当前使用"),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .when(!is_active, |el| {
                                                            el.child(
                                                                Button::new(SharedString::from(
                                                                    format!(
                                                                        "profile-use-{}",
                                                                        profile.id
                                                                    ),
                                                                ))
                                                                .primary()
                                                                .small()
                                                                .label("使用")
                                                                .on_click(move |_, window, cx| {
                                                                    st_sel.update(cx, |s, cx| {
                                                                        s.select_profile(
                                                                            id_sel.clone(),
                                                                            window,
                                                                            cx,
                                                                        )
                                                                    });
                                                                }),
                                                            )
                                                        })
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!(
                                                                    "profile-edit-{}",
                                                                    profile.id
                                                                ),
                                                            ))
                                                            .small()
                                                            .outline()
                                                            .icon(IconName::Settings2)
                                                            .label("编辑")
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    this.begin_edit(
                                                                        id_edit.clone(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            )),
                                                        )
                                                        .when(
                                                            profile.kind == ProfileKind::Remote,
                                                            |el| {
                                                                el.child(
                                                                    Button::new(
                                                                        SharedString::from(format!(
                                                                            "profile-upd-{}",
                                                                            profile.id
                                                                        )),
                                                                    )
                                                                    .small()
                                                                    .outline()
                                                                    .icon(IconName::RefreshCw)
                                                                    .disabled(busy)
                                                                    .label("更新")
                                                                    .on_click(
                                                                        move |_, window, cx| {
                                                                            st_upd.update(
                                                                                cx,
                                                                                |s, cx| {
                                                                                    s.update_profile(
                                                                                        id_upd
                                                                                            .clone(),
                                                                                        window,
                                                                                        cx,
                                                                                    )
                                                                                },
                                                                            );
                                                                        },
                                                                    ),
                                                                )
                                                            },
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!(
                                                                    "profile-open-{}",
                                                                    profile.id
                                                                ),
                                                            ))
                                                            .ghost()
                                                            .small()
                                                            .icon(IconName::ExternalLink)
                                                            .tooltip("外部编辑器打开")
                                                            .on_click(move |_, _, cx| {
                                                                cx.open_with_system(&file_path);
                                                            }),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!(
                                                                    "profile-del-{}",
                                                                    profile.id
                                                                ),
                                                            ))
                                                            .danger()
                                                            .ghost()
                                                            .small()
                                                            .icon(IconName::Delete)
                                                            .on_click(move |_, window, cx| {
                                                                st_del.update(cx, |s, cx| {
                                                                    s.delete_profile(
                                                                        id_del.clone(),
                                                                        window,
                                                                        cx,
                                                                    )
                                                                });
                                                            }),
                                                        ),
                                                ),
                                        )
                                        .when_some(profile.url.clone(), |el, url| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .truncate()
                                                    .child(url),
                                            )
                                        })
                                        .child(
                                            h_flex()
                                                .gap_4()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(format!("更新于: {updated_str}"))
                                                .when_some(usage_text, |el, u| el.child(u)),
                                        )
                                },
                            ))),
                    )
                })
            })
            // Tab 2: Global YAML Merge editor
            .when(!is_editing && self.tab == ProfilesTab::Merge, |el| {
                el.child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .p_3()
                        .rounded(theme.radius)
                        .bg(theme.secondary.opacity(0.30))
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .gap_3()
                                .items_center()
                                .child(
                                    Switch::new("merge-enable-sw")
                                        .checked(enable_merge)
                                        .on_click(move |checked, window, cx| {
                                            let val = *checked;
                                            st_merge_sw.update(cx, |s, cx| {
                                                s.toggle_merge(val, window, cx)
                                            });
                                        }),
                                )
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.foreground)
                                                .child("启用全局 YAML 覆写 (merge.yaml)"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child("支持 prepend-rules / append-rules / dns 等字段深度合并"),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("merge-reset")
                                        .small()
                                        .ghost()
                                        .label("重置模板")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_merge_template(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("merge-open-ext")
                                        .small()
                                        .outline()
                                        .icon(IconName::ExternalLink)
                                        .label("外部编辑")
                                        .on_click(|_, _, cx| {
                                            let path = paths::merge_file();
                                            if !path.exists() {
                                                let _ = std::fs::write(
                                                    &path,
                                                    merge::DEFAULT_MERGE_TEMPLATE,
                                                );
                                            }
                                            cx.open_with_system(&path);
                                        }),
                                )
                                .child(
                                    Button::new("merge-save")
                                        .primary()
                                        .small()
                                        .icon(IconName::Check)
                                        .label("保存并应用")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_merge(window, cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .font_family(theme.mono_font_family.clone())
                        .child(Textarea::new(&self.merge_editor).h(px(420.))),
                )
            })
    }
}

fn format_ts(ts: i64) -> String {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}
