//! Shared reactive application state for the GPUI views.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Theme, ThemeMode, WindowExt as _};
use gpui_kit::*;

use crate::core::api::{
    ClashApi, ConnectionsSnapshot, LogLine, Memory, ProxyInfo, ProxyProvider, RuleItem,
    RuleProvider, Traffic,
};
use crate::core::autostart;
use crate::core::merge;
use crate::core::mihomo::{self, CoreProcess};
use crate::core::profiles::{self, Profile, ProfileKind, Profiles};
use crate::core::settings::{ProxyMode, Settings, WebDavConfig};
use crate::core::sysproxy;
use crate::core::webdav;

const MAX_LOGS: usize = 500;
const MAX_TRAFFIC_SAMPLES: usize = 60;

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub payload: String,
}

pub struct AppState {
    pub settings: Settings,
    pub profiles: Profiles,
    pub core: CoreProcess,

    pub core_running: bool,
    pub core_busy: bool,
    pub core_busy_text: String,
    pub core_version: Option<String>,

    pub proxies: HashMap<String, ProxyInfo>,
    pub group_names: Vec<String>,
    pub selected_group: Option<String>,
    pub testing_delay: bool,
    pub testing_group: Option<String>,
    pub testing_nodes: HashSet<String>,

    pub traffic: Traffic,
    pub traffic_history: VecDeque<Traffic>,
    pub memory_inuse: u64,
    pub connections: ConnectionsSnapshot,

    pub logs: VecDeque<LogEntry>,
    pub profile_busy: bool,

    pub rules: Vec<RuleItem>,
    pub rule_providers: Vec<RuleProvider>,
    pub proxy_providers: Vec<ProxyProvider>,
    pub updating_provider: Option<String>,
    pub auto_launch_enabled: bool,
    pub geo_busy: bool,
    pub backup_busy: bool,
    pub is_elevated: bool,
    pub hotkey_revision: u64,

    stream_stop: Option<Arc<AtomicBool>>,
}

impl AppState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut settings = Settings::load();
        let profiles = Profiles::load();
        let core_version = mihomo::core_version(&settings.core_binary()).ok();
        let auto_launch_enabled = autostart::is_enabled();
        let is_elevated = mihomo::can_use_tun(&settings.core_binary());
        let mut settings_dirty = false;
        if settings.mode != ProxyMode::Rule {
            settings.mode = ProxyMode::Rule;
            settings_dirty = true;
        }
        if settings.delay_test_url == "https://www.gstatic.com/generate_204" {
            settings.delay_test_url = "http://cp.cloudflare.com/generate_204".into();
            settings_dirty = true;
        }
        // On Windows, `mixed`/`system` TUN stacks are commonly blocked by Windows Firewall
        // and MTU 9000 causes PMTUD blackholes on Wi-Fi; migrate old defaults to gvisor + 1500.
        if cfg!(windows) && settings.tun_stack == "mixed" && settings.tun_mtu == 9000 {
            settings.tun_stack = "gvisor".into();
            settings.tun_mtu = 1500;
            settings.tun_strict_route = false;
            settings_dirty = true;
        }
        if !is_elevated && settings.tun_enable {
            settings.tun_enable = false;
            settings_dirty = true;
        }
        if settings_dirty {
            let _ = settings.save();
        }

        let state = Self {
            settings,
            profiles,
            core: CoreProcess::default(),
            core_running: false,
            core_busy: false,
            core_busy_text: String::new(),
            core_version,
            proxies: HashMap::new(),
            group_names: Vec::new(),
            selected_group: None,
            testing_delay: false,
            testing_group: None,
            testing_nodes: HashSet::new(),
            traffic: Traffic::default(),
            traffic_history: VecDeque::with_capacity(MAX_TRAFFIC_SAMPLES),
            memory_inuse: 0,
            connections: ConnectionsSnapshot::default(),
            logs: VecDeque::with_capacity(MAX_LOGS),
            profile_busy: false,
            rules: Vec::new(),
            rule_providers: Vec::new(),
            proxy_providers: Vec::new(),
            updating_provider: None,
            auto_launch_enabled,
            geo_busy: false,
            backup_busy: false,
            is_elevated,
            hotkey_revision: 0,
            stream_stop: None,
        };

        // Periodically poll connections when the core is running.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let api = this
                    .read_with(cx, |s, _| {
                        if s.core_running {
                            Some(ClashApi::new(&s.settings))
                        } else {
                            None
                        }
                    })
                    .ok()
                    .flatten();
                let Some(api) = api else {
                    continue;
                };
                let snap = cx
                    .background_spawn(async move { api.connections().ok() })
                    .await;
                if let Some(snap) = snap {
                    let _ = this.update(cx, |s, cx| {
                        s.connections = snap;
                        cx.notify();
                    });
                }
            }
        })
        .detach();

        // Periodically check for remote subscriptions due for auto-update.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(300)).await;
                let (due, proxy_port): (Vec<Profile>, Option<u16>) = this
                    .read_with(cx, |s, _| {
                        let hours = s.settings.auto_update_interval_hours;
                        let port = s.core_running.then_some(s.settings.mixed_port);
                        if hours == 0 || s.profile_busy {
                            return (Vec::new(), port);
                        }
                        let threshold = (hours as i64) * 3600;
                        let now = profiles::now_ts();
                        let list = s
                            .profiles
                            .items
                            .iter()
                            .filter(|p| {
                                p.kind == ProfileKind::Remote && now - p.updated_at >= threshold
                            })
                            .cloned()
                            .collect();
                        (list, port)
                    })
                    .unwrap_or_default();

                for profile in due {
                    let updated = cx
                        .background_spawn(async move {
                            profiles::update_remote(&profile, proxy_port).ok()
                        })
                        .await;
                    if let Some(updated) = updated {
                        let _ = this.update(cx, |s, cx| {
                            s.profiles.upsert(updated);
                            let _ = s.profiles.save();
                            cx.notify();
                        });
                    }
                }
            }
        })
        .detach();

        state
    }

    pub fn current_profile(&self) -> Option<&Profile> {
        self.settings
            .current_profile
            .as_deref()
            .and_then(|id| self.profiles.get(id))
    }

    pub fn core_binary_exists(&self) -> bool {
        self.settings.core_binary().exists()
    }

    pub fn api(&self) -> ClashApi {
        ClashApi::new(&self.settings)
    }

    fn stop_streams(&mut self) {
        if let Some(flag) = self.stream_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn start_streams(&mut self, cx: &mut Context<Self>) {
        self.stop_streams();
        let stop = Arc::new(AtomicBool::new(false));
        self.stream_stop = Some(stop.clone());

        let api = self.api();
        let log_level = self.settings.log_level.clone();

        // Traffic stream
        {
            let (tx, rx) = async_channel::bounded::<Traffic>(32);
            let api = api.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                let _ = api.stream::<Traffic, _>("/traffic", |item| {
                    if stop.load(Ordering::Relaxed) {
                        return false;
                    }
                    let _ = tx.try_send(item);
                    true
                });
            });
            cx.spawn(async move |this, cx| {
                while let Ok(t) = rx.recv().await {
                    let res = this.update(cx, |s, cx| {
                        s.traffic = t;
                        if s.traffic_history.len() >= MAX_TRAFFIC_SAMPLES {
                            s.traffic_history.pop_front();
                        }
                        s.traffic_history.push_back(t);
                        cx.notify();
                    });
                    if res.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        // Memory stream
        {
            let (tx, rx) = async_channel::bounded::<Memory>(8);
            let api = api.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                let _ = api.stream::<Memory, _>("/memory", |item| {
                    if stop.load(Ordering::Relaxed) {
                        return false;
                    }
                    let _ = tx.try_send(item);
                    true
                });
            });
            cx.spawn(async move |this, cx| {
                while let Ok(m) = rx.recv().await {
                    let res = this.update(cx, |s, cx| {
                        s.memory_inuse = m.inuse;
                        cx.notify();
                    });
                    if res.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        // Logs stream
        {
            let (tx, rx) = async_channel::bounded::<LogLine>(128);
            let stop = stop.clone();
            std::thread::spawn(move || {
                let path = format!("/logs?level={log_level}");
                let _ = api.stream::<LogLine, _>(&path, |item| {
                    if stop.load(Ordering::Relaxed) {
                        return false;
                    }
                    let _ = tx.try_send(item);
                    true
                });
            });
            cx.spawn(async move |this, cx| {
                while let Ok(line) = rx.recv().await {
                    let entry = LogEntry {
                        time: chrono::Local::now().format("%H:%M:%S").to_string(),
                        level: line.level,
                        payload: line.payload,
                    };
                    let res = this.update(cx, |s, cx| {
                        if s.logs.len() >= MAX_LOGS {
                            s.logs.pop_front();
                        }
                        s.logs.push_back(entry);
                        cx.notify();
                    });
                    if res.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    pub fn start_core(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.core_busy {
            return;
        }
        self.core_busy = true;
        self.core_busy_text = "正在启动内核...".into();
        cx.notify();

        let core = self.core.clone();
        let mut settings = self.settings.clone();
        let profile = self.current_profile().cloned();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    // Stop our own previous core first so our own ports aren't treated as conflicts.
                    core.stop();

                    let orig_mixed = settings.mixed_port;
                    let orig_ctrl = settings.controller_port;
                    let new_mixed = mihomo::find_available_port(orig_mixed, None);
                    let new_ctrl = mihomo::find_available_port(orig_ctrl, Some(new_mixed));
                    let mut port_notices = Vec::new();
                    if new_mixed != orig_mixed {
                        settings.mixed_port = new_mixed;
                        port_notices.push(format!("混合端口 {orig_mixed} 被占用，已自动切换至 {new_mixed}"));
                    }
                    if new_ctrl != orig_ctrl {
                        settings.controller_port = new_ctrl;
                        port_notices.push(format!("控制端口 {orig_ctrl} 被占用，已自动切换至 {new_ctrl}"));
                    }

                    let warnings = core.start(&settings, profile.as_ref())?;
                    let version = mihomo::core_version(&settings.core_binary()).ok();
                    let api = ClashApi::new(&settings);
                    let mut proxies = api.proxies().unwrap_or_default();
                    // Restore user's previously selected nodes per group so switching
                    // proxy/TUN on & off never loses node selection.
                    restore_selected_proxies(&api, &settings.selected_proxies, &mut proxies);
                    if settings.mode == ProxyMode::Global {
                        ensure_global_not_direct(&api, &mut proxies);
                    }
                    if settings.system_proxy {
                        let _ = sysproxy::set_system_proxy(
                            true,
                            settings.mixed_port,
                            &settings.proxy_bypass,
                        );
                    }
                    Ok::<_, anyhow::Error>((
                        version,
                        proxies,
                        warnings,
                        settings.mixed_port,
                        settings.controller_port,
                        port_notices,
                    ))
                })
                .await;

            let _ = this.update_in(cx, |s, window, cx| {
                s.core_busy = false;
                s.core_busy_text.clear();
                match result {
                    Ok((version, proxies, warnings, mixed_port, ctrl_port, port_notices)) => {
                        if s.settings.mixed_port != mixed_port
                            || s.settings.controller_port != ctrl_port
                        {
                            s.settings.mixed_port = mixed_port;
                            s.settings.controller_port = ctrl_port;
                            let _ = s.settings.save();
                        }
                        for notice in port_notices {
                            window.push_notification(Notification::warning(notice), cx);
                        }
                        s.core_running = true;
                        if version.is_some() {
                            s.core_version = version;
                        }
                        s.apply_proxies(proxies);
                        s.start_streams(cx);
                        s.refresh_rules(cx);
                        let mut tun_err: Option<String> = None;
                        for w in warnings {
                            if w.contains("TUN") || w.contains("tun") {
                                tun_err = Some(w.clone());
                            }
                            if s.logs.len() >= MAX_LOGS {
                                s.logs.pop_front();
                            }
                            s.logs.push_back(LogEntry {
                                time: chrono::Local::now().format("%H:%M:%S").to_string(),
                                level: "error".into(),
                                payload: w,
                            });
                        }
                        if let Some(err) = tun_err {
                            s.settings.tun_enable = false;
                            let _ = s.settings.save();
                            window.push_notification(
                                Notification::error(format!("TUN 启动失败: {err}")),
                                cx,
                            );
                        } else {
                            window.push_notification(Notification::success("Mihomo 内核已启动"), cx);
                        }
                    }
                    Err(err) => {
                        s.core_running = false;
                        // Never leave a dead OS system proxy behind if the core failed to start.
                        if s.settings.system_proxy
                            || sysproxy::is_system_proxy_ours(s.settings.mixed_port)
                        {
                            let _ = sysproxy::set_system_proxy(
                                false,
                                s.settings.mixed_port,
                                &s.settings.proxy_bypass,
                            );
                            s.settings.system_proxy = false;
                            let _ = s.settings.save();
                        }
                        window.push_notification(
                            Notification::error(format!("启动失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_core(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.core_busy {
            return;
        }
        self.stop_streams();
        let core = self.core.clone();
        let port = self.settings.mixed_port;
        let bypass = self.settings.proxy_bypass.clone();
        let disable_sysproxy = self.settings.system_proxy;

        self.core_running = false;
        if disable_sysproxy {
            self.settings.system_proxy = false;
            let _ = self.settings.save();
        }
        self.traffic = Traffic::default();
        self.memory_inuse = 0;
        self.connections = ConnectionsSnapshot::default();
        cx.notify();

        cx.spawn_in(window, async move |_, cx| {
            cx.background_spawn(async move {
                core.stop();
                if disable_sysproxy {
                    let _ = sysproxy::set_system_proxy(false, port, &bypass);
                }
            })
            .await;
            let _ = cx.update(|window, cx| {
                window.push_notification(Notification::info("Mihomo 内核已停止"), cx);
            });
        })
        .detach();
    }

    pub fn download_core(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.core_busy {
            return;
        }
        self.core_busy = true;
        self.core_busy_text = "正在下载 Mihomo 内核...".into();
        let was_running = self.core_running;
        let disable_sysproxy = self.settings.system_proxy;
        let port = self.settings.mixed_port;
        let bypass = self.settings.proxy_bypass.clone();
        if was_running {
            self.stop_streams();
            self.core_running = false;
            if disable_sysproxy {
                let _ = sysproxy::set_system_proxy(false, port, &bypass);
            }
        }
        cx.notify();

        let core = self.core.clone();
        let mirror = self.settings.github_mirror.clone();
        // Always write managed downloads into the writable user data directory
        // (never overwrite a read-only bundled sidecar in Program Files / .app).
        let target = self
            .settings
            .core_path
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(crate::core::paths::default_core_binary);

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if was_running {
                        core.stop();
                    }
                    mihomo::download_core(&mirror, &target)
                })
                .await;

            let _ = this.update_in(cx, |s, window, cx| {
                s.core_busy = false;
                s.core_busy_text.clear();
                match result {
                    Ok(version) => {
                        s.core_version = Some(version.clone());
                        window.push_notification(
                            Notification::success(format!("内核 {version} 下载完成")),
                            cx,
                        );
                        if was_running || s.settings.auto_start_core {
                            s.start_core(window, cx);
                        }
                    }
                    Err(err) => {
                        if disable_sysproxy {
                            s.settings.system_proxy = false;
                            let _ = s.settings.save();
                        }
                        window.push_notification(
                            Notification::error(format!("下载失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_proxies(&mut self, proxies: HashMap<String, ProxyInfo>) {
        let mut groups: Vec<String> = Vec::new();
        // If GLOBAL exists, its `all` field preserves the config's group order.
        if let Some(global) = proxies.get("GLOBAL") {
            if let Some(all) = &global.all {
                for name in all {
                    if let Some(p) = proxies.get(name) {
                        if p.is_group() && !p.hidden && name != "GLOBAL" {
                            groups.push(name.clone());
                        }
                    }
                }
            }
        }
        for (name, p) in &proxies {
            if p.is_group() && !p.hidden && name != "GLOBAL" && !groups.contains(name) {
                groups.push(name.clone());
            }
        }
        if proxies.contains_key("GLOBAL") {
            groups.push("GLOBAL".into());
        }

        self.proxies = proxies;
        self.group_names = groups;
        if self
            .selected_group
            .as_deref()
            .map(|g| !self.group_names.iter().any(|x| x == g))
            .unwrap_or(true)
        {
            self.selected_group = self.group_names.first().cloned();
        }
    }

    pub fn refresh_proxies(&mut self, cx: &mut Context<Self>) {
        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { api.proxies() }).await;
            if let Ok(proxies) = result {
                let _ = this.update(cx, |s, cx| {
                    s.apply_proxies(proxies);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn select_proxy(&mut self, group: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            let g = group.clone();
            let n = name.clone();
            let res = cx
                .background_spawn(async move { api.select_proxy(&g, &n) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                match res {
                    Ok(()) => {
                        if let Some(info) = s.proxies.get_mut(&group) {
                            info.now = Some(name.clone());
                        }
                        s.settings.selected_proxies.insert(group, name);
                        let _ = s.settings.save();
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("切换节点失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn test_group_delay(&mut self, group: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.core_running || self.testing_delay {
            return;
        }
        let members: Vec<String> = self
            .proxies
            .get(&group)
            .and_then(|g| g.all.clone())
            .unwrap_or_default();
        if members.is_empty() {
            return;
        }

        self.testing_delay = true;
        self.testing_group = Some(group.clone());
        self.testing_nodes.clear();

        // Immediately clear previous latency data for all members in this group.
        for name in &members {
            if let Some(p) = self.proxies.get_mut(name) {
                p.history.clear();
            }
            self.testing_nodes.insert(name.clone());
        }
        cx.notify();

        let api = self.api();
        let url = self.settings.delay_test_url.clone();
        let timeout = self.settings.delay_timeout_ms;
        let total = members.len();

        // Use controlled concurrency (8 workers) instead of blasting all 50+ nodes at once,
        // preventing airport rate-limiting / false timeouts and streaming results live.
        let (tx, rx) = async_channel::unbounded::<(String, u32)>();
        let queue = Arc::new(std::sync::Mutex::new(VecDeque::from(members)));
        let worker_count = total.min(8);

        for _ in 0..worker_count {
            let queue = queue.clone();
            let api = api.clone();
            let url = url.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().unwrap().pop_front();
                    let Some(name) = next else { break };
                    let ms = api.proxy_delay(&name, &url, timeout).unwrap_or(0);
                    let _ = tx.try_send((name, ms));
                }
            });
        }
        drop(tx);

        cx.spawn_in(window, async move |this, cx| {
            let mut ok_count = 0usize;
            while let Ok((name, ms)) = rx.recv().await {
                if ms > 0 {
                    ok_count += 1;
                }
                let _ = this.update(cx, |s, cx| {
                    s.testing_nodes.remove(&name);
                    if let Some(p) = s.proxies.get_mut(&name) {
                        p.history.push(crate::core::api::DelayHistory { delay: ms });
                    }
                    cx.notify();
                });
            }
            let _ = this.update_in(cx, |s, window, cx| {
                s.testing_delay = false;
                s.testing_group = None;
                s.testing_nodes.clear();
                window.push_notification(
                    Notification::success(format!("{group} 测速完成：{ok_count} / {total} 可用")),
                    cx,
                );
                cx.notify();
            });
        })
        .detach();
    }

    pub fn test_single_delay(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.core_running || self.testing_nodes.contains(&name) {
            return;
        }
        if let Some(p) = self.proxies.get_mut(&name) {
            p.history.clear();
        }
        self.testing_nodes.insert(name.clone());
        cx.notify();

        let api = self.api();
        let url = self.settings.delay_test_url.clone();
        let timeout = self.settings.delay_timeout_ms;

        cx.spawn_in(window, async move |this, cx| {
            let target = name.clone();
            let res = cx
                .background_spawn(async move { api.proxy_delay(&target, &url, timeout) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.testing_nodes.remove(&name);
                match res {
                    Ok(delay) => {
                        if let Some(p) = s.proxies.get_mut(&name) {
                            p.history.push(crate::core::api::DelayHistory { delay });
                        }
                    }
                    Err(_) => {
                        if let Some(p) = s.proxies.get_mut(&name) {
                            p.history.push(crate::core::api::DelayHistory { delay: 0 });
                        }
                        window.push_notification(
                            Notification::warning(format!("{name} 测速超时")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_mode(&mut self, mode: ProxyMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.mode == mode {
            return;
        }
        self.settings.mode = mode;
        let _ = self.settings.save();
        cx.notify();

        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move {
                    api.set_mode(mode.as_str())?;
                    if mode == ProxyMode::Global {
                        let mut proxies = api.proxies().unwrap_or_default();
                        if ensure_global_not_direct(&api, &mut proxies) {
                            return Ok::<_, anyhow::Error>(Some(proxies));
                        }
                    }
                    Ok(None)
                })
                .await;
            match res {
                Ok(Some(proxies)) => {
                    let _ = this.update(cx, |s, cx| {
                        s.apply_proxies(proxies);
                        cx.notify();
                    });
                }
                Ok(None) => {}
                Err(err) => {
                    let _ = cx.update(|window, cx| {
                        window.push_notification(
                            Notification::error(format!("切换模式失败: {err:#}")),
                            cx,
                        );
                    });
                }
            }
        })
        .detach();
    }

    pub fn toggle_system_proxy(&mut self, enable: bool, window: &mut Window, cx: &mut Context<Self>) {
        let port = self.settings.mixed_port;
        let bypass = self.settings.proxy_bypass.clone();
        match sysproxy::set_system_proxy(enable, port, &bypass) {
            Ok(()) => {
                self.settings.system_proxy = enable;
                let _ = self.settings.save();
                let msg = if enable {
                    format!("已开启系统代理 (127.0.0.1:{port})")
                } else {
                    "已关闭系统代理".into()
                };
                window.push_notification(Notification::success(msg), cx);
            }
            Err(err) => {
                window.push_notification(Notification::error(format!("{err:#}")), cx);
            }
        }
        cx.notify();
    }

    pub fn import_remote_profile(
        &mut self,
        url: String,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.profile_busy {
            return;
        }
        self.profile_busy = true;
        cx.notify();

        let proxy_port = self.core_running.then_some(self.settings.mixed_port);
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { profiles::import_remote(&url, name, proxy_port) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.profile_busy = false;
                match res {
                    Ok(profile) => {
                        let id = profile.id.clone();
                        let name = profile.name.clone();
                        let first = s.settings.current_profile.is_none();
                        s.profiles.upsert(profile);
                        let _ = s.profiles.save();
                        window.push_notification(
                            Notification::success(format!("已导入订阅: {name}")),
                            cx,
                        );
                        if first {
                            s.select_profile(id, window, cx);
                        }
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("导入失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn import_local_profile(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.profile_busy {
            return;
        }
        self.profile_busy = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { profiles::import_local(&path) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.profile_busy = false;
                match res {
                    Ok(profile) => {
                        let id = profile.id.clone();
                        let name = profile.name.clone();
                        let first = s.settings.current_profile.is_none();
                        s.profiles.upsert(profile);
                        let _ = s.profiles.save();
                        window.push_notification(
                            Notification::success(format!("已导入本地配置: {name}")),
                            cx,
                        );
                        if first {
                            s.select_profile(id, window, cx);
                        }
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("导入失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn update_profile(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.profiles.get(&id).cloned() else {
            return;
        };
        if self.profile_busy {
            return;
        }
        self.profile_busy = true;
        cx.notify();

        let proxy_port = self.core_running.then_some(self.settings.mixed_port);
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { profiles::update_remote(&profile, proxy_port) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.profile_busy = false;
                match res {
                    Ok(updated) => {
                        let is_current = s.settings.current_profile.as_deref() == Some(&updated.id);
                        let name = updated.name.clone();
                        s.profiles.upsert(updated);
                        let _ = s.profiles.save();
                        window.push_notification(
                            Notification::success(format!("已更新订阅: {name}")),
                            cx,
                        );
                        if is_current && s.core_running {
                            s.start_core(window, cx);
                        }
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("更新失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_profile(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.current_profile = Some(id);
        let _ = self.settings.save();
        cx.notify();
        if self.core_running {
            self.start_core(window, cx);
        }
    }

    pub fn edit_profile(
        &mut self,
        id: String,
        name: String,
        url: Option<String>,
        yaml_content: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if name.trim().is_empty() {
            window.push_notification(Notification::error("配置名称不能为空"), cx);
            return false;
        }
        if let Some(ref u) = url {
            let u = u.trim();
            if !u.is_empty() && !(u.starts_with("http://") || u.starts_with("https://")) {
                window.push_notification(
                    Notification::error("订阅链接必须以 http:// 或 https:// 开头"),
                    cx,
                );
                return false;
            }
        }
        if let Err(err) = profiles::validate_profile_text(&yaml_content) {
            window.push_notification(Notification::error(format!("YAML 校验失败: {err:#}")), cx);
            return false;
        }

        let Some(mut profile) = self.profiles.get(&id).cloned() else {
            return false;
        };
        if let Err(err) = std::fs::write(profile.path(), &yaml_content) {
            window.push_notification(Notification::error(format!("保存配置文件失败: {err}")), cx);
            return false;
        }

        profile.name = name.trim().to_string();
        if let Some(u) = url {
            let u = u.trim();
            profile.url = if u.is_empty() { None } else { Some(u.to_string()) };
        }
        profile.updated_at = profiles::now_ts();

        let is_current = self.settings.current_profile.as_deref() == Some(profile.id.as_str());
        self.profiles.upsert(profile);
        let _ = self.profiles.save();
        window.push_notification(Notification::success("订阅信息已保存"), cx);

        if is_current && self.core_running {
            self.start_core(window, cx);
        }
        cx.notify();
        true
    }

    pub fn delete_profile(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.profiles.remove(&id).is_some() {
            let _ = self.profiles.save();
            if self.settings.current_profile.as_deref() == Some(&id) {
                self.settings.current_profile = self.profiles.items.first().map(|p| p.id.clone());
                let _ = self.settings.save();
                if self.core_running {
                    self.start_core(window, cx);
                }
            }
            window.push_notification(Notification::info("已删除配置"), cx);
            cx.notify();
        }
    }

    pub fn close_connection(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            let _ = cx
                .background_spawn(async move {
                    let _ = api.close_connection(&id);
                    api.connections().ok()
                })
                .await
                .map(|snap| {
                    let _ = this.update(cx, |s, cx| {
                        s.connections = snap;
                        cx.notify();
                    });
                });
        })
        .detach();
    }

    pub fn close_all_connections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            let snap = cx
                .background_spawn(async move {
                    let _ = api.close_all_connections();
                    api.connections().ok()
                })
                .await;
            if let Some(snap) = snap {
                let _ = this.update_in(cx, |s, window, cx| {
                    s.connections = snap;
                    window.push_notification(Notification::info("已断开全部连接"), cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn clear_logs(&mut self, cx: &mut Context<Self>) {
        self.logs.clear();
        cx.notify();
    }

    pub fn toggle_dark_mode(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.dark_mode = dark;
        let _ = self.settings.save();
        let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
        Theme::change(mode, Some(window), cx);
        cx.notify();
    }

    pub fn save_settings(&mut self, next: Settings, window: &mut Window, cx: &mut Context<Self>) {
        let port_changed = self.settings.mixed_port != next.mixed_port
            || self.settings.controller_port != next.controller_port
            || self.settings.allow_lan != next.allow_lan
            || self.settings.ipv6 != next.ipv6
            || self.settings.log_level != next.log_level
            || self.settings.secret != next.secret
            || self.settings.tun_enable != next.tun_enable
            || self.settings.tun_stack != next.tun_stack
            || self.settings.tun_mtu != next.tun_mtu
            || self.settings.tun_strict_route != next.tun_strict_route;

        let hotkeys_changed = self.settings.hotkeys.toggle_window != next.hotkeys.toggle_window
            || self.settings.hotkeys.toggle_sysproxy != next.hotkeys.toggle_sysproxy
            || self.settings.hotkeys.toggle_tun != next.hotkeys.toggle_tun
            || self.settings.hotkeys.cycle_mode != next.hotkeys.cycle_mode;

        self.settings = next;
        if hotkeys_changed {
            self.hotkey_revision = self.hotkey_revision.wrapping_add(1);
        }
        match self.settings.save() {
            Ok(()) => {
                if self.settings.system_proxy {
                    let _ = sysproxy::set_system_proxy(
                        true,
                        self.settings.mixed_port,
                        &self.settings.proxy_bypass,
                    );
                }
                window.push_notification(Notification::success("设置已保存"), cx);
                if port_changed && self.core_running {
                    self.start_core(window, cx);
                }
            }
            Err(err) => {
                window.push_notification(Notification::error(format!("保存失败: {err:#}")), cx);
            }
        }
        cx.notify();
    }

    pub fn refresh_rules(&mut self, cx: &mut Context<Self>) {
        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_spawn(async move {
                    let rules = api.rules().unwrap_or_default();
                    let rp = api.rule_providers().unwrap_or_default();
                    let pp = api.proxy_providers().unwrap_or_default();
                    (rules, rp, pp)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.rules = res.0;
                s.rule_providers = res.1;
                s.proxy_providers = res.2;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn update_rule_provider(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.core_running || self.updating_provider.is_some() {
            return;
        }
        self.updating_provider = Some(name.clone());
        cx.notify();

        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            let target = name.clone();
            let res = cx
                .background_spawn(async move { api.update_rule_provider(&target) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.updating_provider = None;
                match res {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success(format!("规则集 {name} 已更新")),
                            cx,
                        );
                        s.refresh_rules(cx);
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("更新规则集失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn update_proxy_provider(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.core_running || self.updating_provider.is_some() {
            return;
        }
        self.updating_provider = Some(name.clone());
        cx.notify();

        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            let target = name.clone();
            let res = cx
                .background_spawn(async move { api.update_proxy_provider(&target) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.updating_provider = None;
                match res {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success(format!("代理集合 {name} 已更新")),
                            cx,
                        );
                        s.refresh_rules(cx);
                        s.refresh_proxies(cx);
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("更新代理集合失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_auto_launch(&mut self, enable: bool, window: &mut Window, cx: &mut Context<Self>) {
        match autostart::set_enabled(enable) {
            Ok(()) => {
                self.auto_launch_enabled = enable;
                let msg = if enable { "已开启开机自启" } else { "已关闭开机自启" };
                window.push_notification(Notification::success(msg), cx);
            }
            Err(err) => {
                window.push_notification(Notification::error(format!("{err:#}")), cx);
            }
        }
        cx.notify();
    }

    pub fn set_mode_from_tray(&mut self, mode: ProxyMode, cx: &mut Context<Self>) {
        if self.settings.mode == mode {
            return;
        }
        self.settings.mode = mode;
        let _ = self.settings.save();
        cx.notify();

        if !self.core_running {
            return;
        }
        let api = self.api();
        cx.spawn(async move |this, cx| {
            let updated = cx
                .background_spawn(async move {
                    api.set_mode(mode.as_str()).ok()?;
                    if mode == ProxyMode::Global {
                        let mut proxies = api.proxies().ok()?;
                        if ensure_global_not_direct(&api, &mut proxies) {
                            return Some(proxies);
                        }
                    }
                    None
                })
                .await;
            if let Some(proxies) = updated {
                let _ = this.update(cx, |s, cx| {
                    s.apply_proxies(proxies);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn toggle_system_proxy_from_tray(&mut self, cx: &mut Context<Self>) {
        let enable = !self.settings.system_proxy;
        if sysproxy::set_system_proxy(enable, self.settings.mixed_port, &self.settings.proxy_bypass)
            .is_ok()
        {
            self.settings.system_proxy = enable;
            let _ = self.settings.save();
            cx.notify();
        }
    }

    pub fn update_geo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.geo_busy {
            return;
        }
        self.geo_busy = true;
        cx.notify();

        let running = self.core_running;
        let api = self.api();
        let mirror = self.settings.github_mirror.clone();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move {
                    if running {
                        api.update_geo()
                    } else {
                        mihomo::download_geo_databases(&mirror)
                    }
                })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.geo_busy = false;
                match res {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success("Geo 数据库更新完成"),
                            cx,
                        );
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("Geo 更新失败: {err:#}")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_merge(&mut self, enable: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.enable_merge = enable;
        let _ = self.settings.save();
        let msg = if enable { "已启用全局 YAML 覆写" } else { "已关闭全局 YAML 覆写" };
        window.push_notification(Notification::info(msg), cx);
        if self.core_running {
            self.start_core(window, cx);
        }
        cx.notify();
    }

    pub fn save_merge(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        match merge::save_merge_text(&text) {
            Ok(()) => {
                window.push_notification(Notification::success("全局覆写配置已保存"), cx);
                if self.settings.enable_merge && self.core_running {
                    self.start_core(window, cx);
                }
            }
            Err(err) => {
                window.push_notification(Notification::error(format!("{err:#}")), cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_tun(&mut self, enable: bool, window: &mut Window, cx: &mut Context<Self>) {
        if enable && !self.is_elevated {
            #[cfg(windows)]
            {
                // Persist `tun_enable = true` and trigger UAC elevation on Windows so
                // the elevated instance immediately starts Mihomo with the Wintun adapter.
                let was_running = self.core_running;
                self.settings.tun_enable = true;
                let _ = self.settings.save();
                self.stop_streams();
                self.core_running = false;
                cx.notify();

                let core = self.core.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_spawn(async move {
                            core.stop();
                            mihomo::relaunch_as_admin()
                        })
                        .await;
                    match res {
                        Ok(()) => {
                            let _ = cx.update(|_, cx| cx.quit());
                        }
                        Err(err) => {
                            let _ = this.update_in(cx, |s, window, cx| {
                                s.settings.tun_enable = false;
                                let _ = s.settings.save();
                                window.push_notification(
                                    Notification::warning(format!("未开启 TUN：{err:#}")),
                                    cx,
                                );
                                if was_running {
                                    s.start_core(window, cx);
                                }
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
                return;
            }

            #[cfg(not(windows))]
            {
                // On macOS / Linux, grant setuid / cap_net_admin directly to the mihomo
                // binary via the native system password dialog — no app restart needed!
                let binary = self.settings.core_binary();
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_spawn(async move { mihomo::grant_tun_privilege(&binary) })
                        .await;
                    let _ = this.update_in(cx, |s, window, cx| {
                        match res {
                            Ok(()) => {
                                s.is_elevated = true;
                                s.settings.tun_enable = true;
                                let _ = s.settings.save();
                                window.push_notification(
                                    Notification::success("内核已授权，正在开启 TUN 模式"),
                                    cx,
                                );
                                s.start_core(window, cx);
                            }
                            Err(err) => {
                                window.push_notification(
                                    Notification::warning(format!("未开启 TUN：{err:#}")),
                                    cx,
                                );
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
                return;
            }
        }
        self.settings.tun_enable = enable;
        let _ = self.settings.save();
        if !enable && self.core_running {
            // Gracefully hot-disable TUN via REST API so Mihomo removes the Wintun
            // adapter and restores Windows routes cleanly without killing the process.
            let api = self.api();
            let core = self.core.clone();
            cx.spawn_in(window, async move |_, cx| {
                let res = cx
                    .background_spawn(async move {
                        let r = api.set_tun_enabled(false);
                        core.set_tun_active(false);
                        r
                    })
                    .await;
                let _ = cx.update(|window, cx| match res {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success("已关闭 TUN 模式并恢复本地网络"),
                            cx,
                        );
                    }
                    Err(err) => {
                        window.push_notification(
                            Notification::error(format!("关闭 TUN 失败: {err:#}")),
                            cx,
                        );
                    }
                });
            })
            .detach();
            cx.notify();
            return;
        }
        let msg = if enable { "已开启 TUN 模式" } else { "已关闭 TUN 模式" };
        window.push_notification(Notification::info(msg), cx);
        if self.core_running {
            self.start_core(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_tun_from_tray(&mut self, cx: &mut Context<Self>) {
        let enable = !self.settings.tun_enable;
        self.settings.tun_enable = enable;
        let _ = self.settings.save();
        cx.notify();

        if !self.core_running {
            return;
        }
        if !enable {
            let api = self.api();
            let core = self.core.clone();
            cx.spawn(async move |_, cx| {
                let _ = cx
                    .background_spawn(async move {
                        let _ = api.set_tun_enabled(false);
                        core.set_tun_active(false);
                    })
                    .await;
            })
            .detach();
            return;
        }
        let core = self.core.clone();
        let settings = self.settings.clone();
        let profile = self.current_profile().cloned();
        cx.spawn(async move |_, cx| {
            let _ = cx
                .background_spawn(async move { core.start(&settings, profile.as_ref()) })
                .await;
        })
        .detach();
    }

    pub fn cycle_mode_from_tray(&mut self, cx: &mut Context<Self>) {
        let next = match self.settings.mode {
            ProxyMode::Rule => ProxyMode::Global,
            ProxyMode::Global => ProxyMode::Direct,
            ProxyMode::Direct => ProxyMode::Rule,
        };
        self.set_mode_from_tray(next, cx);
    }

    pub fn test_webdav(&mut self, cfg: WebDavConfig, window: &mut Window, cx: &mut Context<Self>) {
        if self.backup_busy {
            return;
        }
        self.backup_busy = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { webdav::test_webdav(&cfg) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.backup_busy = false;
                match res {
                    Ok(()) => {
                        window.push_notification(Notification::success("WebDAV 连接成功"), cx);
                    }
                    Err(err) => {
                        window.push_notification(Notification::error(format!("{err:#}")), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn upload_webdav(&mut self, cfg: WebDavConfig, window: &mut Window, cx: &mut Context<Self>) {
        if self.backup_busy {
            return;
        }
        self.backup_busy = true;
        self.settings.webdav = cfg.clone();
        let _ = self.settings.save();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { webdav::upload_webdav(&cfg) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.backup_busy = false;
                match res {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success("已备份配置到 WebDAV"),
                            cx,
                        );
                    }
                    Err(err) => {
                        window.push_notification(Notification::error(format!("{err:#}")), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn download_webdav(
        &mut self,
        cfg: WebDavConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.backup_busy {
            return;
        }
        self.backup_busy = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { webdav::download_webdav(&cfg) })
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                s.backup_busy = false;
                match res {
                    Ok(()) => {
                        s.settings = Settings::load();
                        s.profiles = Profiles::load();
                        s.hotkey_revision = s.hotkey_revision.wrapping_add(1);
                        window.push_notification(
                            Notification::success("已从 WebDAV 恢复配置与订阅"),
                            cx,
                        );
                        if s.core_running {
                            s.start_core(window, cx);
                        }
                    }
                    Err(err) => {
                        window.push_notification(Notification::error(format!("{err:#}")), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn export_local_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filename = format!(
            "clash-verge-gp-backup-{}.zip",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let target = crate::core::paths::app_home().join(&filename);
        match webdav::export_local_backup(&target) {
            Ok(()) => {
                cx.reveal_path(&target);
                window.push_notification(
                    Notification::success(format!("已导出备份: {filename}")),
                    cx,
                );
            }
            Err(err) => {
                window.push_notification(Notification::error(format!("{err:#}")), cx);
            }
        }
    }

    pub fn import_local_backup(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match webdav::import_local_backup(&path) {
            Ok(()) => {
                self.settings = Settings::load();
                self.profiles = Profiles::load();
                self.hotkey_revision = self.hotkey_revision.wrapping_add(1);
                window.push_notification(Notification::success("已从本地备份恢复配置"), cx);
                if self.core_running {
                    self.start_core(window, cx);
                }
                cx.notify();
            }
            Err(err) => {
                window.push_notification(Notification::error(format!("{err:#}")), cx);
            }
        }
    }

    /// Synchronous cleanup called when the application is quitting.
    pub fn shutdown(&mut self) {
        self.stop_streams();
        self.core.stop();
        if self.settings.system_proxy || sysproxy::is_system_proxy_ours(self.settings.mixed_port) {
            let _ = sysproxy::set_system_proxy(
                false,
                self.settings.mixed_port,
                &self.settings.proxy_bypass,
            );
        }
    }
}

/// Replay saved group -> node selections against the freshly started Mihomo core.
fn restore_selected_proxies(
    api: &ClashApi,
    saved: &HashMap<String, String>,
    proxies: &mut HashMap<String, ProxyInfo>,
) {
    for (group, target) in saved {
        let valid = proxies
            .get(group)
            .and_then(|g| g.all.as_ref())
            .is_some_and(|all| all.iter().any(|m| m == target));
        if valid && api.select_proxy(group, target).is_ok() {
            if let Some(g) = proxies.get_mut(group) {
                g.now = Some(target.clone());
            }
        }
    }
}

/// In Mihomo, the `GLOBAL` selector defaults to `DIRECT`, which makes Global mode
/// bypass all proxies until the user manually picks a node inside `GLOBAL`.
/// When switching to (or starting in) Global mode, automatically point `GLOBAL` to
/// the first real proxy group (or proxy node) if it is still `DIRECT`/`REJECT`.
fn ensure_global_not_direct(api: &ClashApi, proxies: &mut HashMap<String, ProxyInfo>) -> bool {
    let Some(global) = proxies.get("GLOBAL") else {
        return false;
    };
    let is_direct = matches!(
        global.now.as_deref(),
        None | Some("DIRECT") | Some("REJECT") | Some("REJECT-DROP")
    );
    if !is_direct {
        return false;
    }
    let Some(all) = global.all.as_ref() else {
        return false;
    };

    // Prefer the first non-built-in proxy group (e.g. main Selector), falling back to the first proxy node.
    let target = all
        .iter()
        .find(|name| {
            !matches!(name.as_str(), "DIRECT" | "REJECT" | "REJECT-DROP" | "PASS" | "COMPATIBLE")
                && proxies.get(name.as_str()).is_some_and(|p| p.is_group())
        })
        .or_else(|| {
            all.iter().find(|name| {
                !matches!(name.as_str(), "DIRECT" | "REJECT" | "REJECT-DROP" | "PASS" | "COMPATIBLE")
            })
        })
        .cloned();

    if let Some(target) = target {
        if api.select_proxy("GLOBAL", &target).is_ok() {
            if let Some(g) = proxies.get_mut("GLOBAL") {
                g.now = Some(target);
            }
            return true;
        }
    }
    false
}
