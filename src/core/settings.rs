//! Persistent application settings.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    Rule,
    Global,
    Direct,
}

impl ProxyMode {
    pub const ALL: [ProxyMode; 3] = [ProxyMode::Rule, ProxyMode::Global, ProxyMode::Direct];

    pub fn as_str(&self) -> &'static str {
        match self {
            ProxyMode::Rule => "rule",
            ProxyMode::Global => "global",
            ProxyMode::Direct => "direct",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ProxyMode::Rule => "规则",
            ProxyMode::Global => "全局",
            ProxyMode::Direct => "直连",
        }
    }

    #[allow(dead_code)]
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "rule" => Some(Self::Rule),
            "global" => Some(Self::Global),
            "direct" => Some(Self::Direct),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WebDavConfig {
    pub url: String,
    pub username: String,
    pub password: String,
    pub backup_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub toggle_window: String,
    pub toggle_sysproxy: String,
    pub toggle_tun: String,
    pub cycle_mode: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle_window: "Alt+Shift+V".into(),
            toggle_sysproxy: "Alt+Shift+P".into(),
            toggle_tun: "Alt+Shift+T".into(),
            cycle_mode: "Alt+Shift+M".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// HTTP + SOCKS mixed port exposed by the core.
    pub mixed_port: u16,
    /// Port of the RESTful external controller (bound to 127.0.0.1).
    pub controller_port: u16,
    /// Secret for the external controller.
    pub secret: String,
    pub allow_lan: bool,
    pub ipv6: bool,
    pub log_level: String,
    pub mode: ProxyMode,
    pub system_proxy: bool,
    /// Hosts that bypass the system proxy.
    pub proxy_bypass: String,
    /// Optional override for the core binary path.
    pub core_path: Option<PathBuf>,
    /// Optional prefix used when downloading from GitHub (e.g. a mirror).
    pub github_mirror: String,
    /// URL used for latency tests.
    pub delay_test_url: String,
    pub delay_timeout_ms: u32,
    /// Selected profile id.
    pub current_profile: Option<String>,
    /// Start the core automatically on app launch.
    pub auto_start_core: bool,
    pub close_to_tray: bool,
    /// Apply `<app_home>/merge.yaml` on top of the active profile.
    pub enable_merge: bool,
    /// Auto-update remote subscriptions interval in hours (0 = disabled).
    pub auto_update_interval_hours: u32,
    /// TUN virtual NIC mode.
    pub tun_enable: bool,
    pub tun_stack: String,
    pub tun_mtu: u32,
    pub tun_strict_route: bool,
    pub hotkeys: HotkeyConfig,
    pub webdav: WebDavConfig,
    /// Remembered node selection per proxy group (group -> proxy name).
    #[serde(default)]
    pub selected_proxies: HashMap<String, String>,
    pub dark_mode: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mixed_port: 7897,
            controller_port: 9097,
            secret: random_secret(),
            allow_lan: false,
            ipv6: false,
            log_level: "info".into(),
            mode: ProxyMode::Rule,
            system_proxy: false,
            proxy_bypass: default_bypass().into(),
            core_path: None,
            github_mirror: String::new(),
            delay_test_url: "http://cp.cloudflare.com/generate_204".into(),
            delay_timeout_ms: 5000,
            current_profile: None,
            auto_start_core: true,
            close_to_tray: true,
            enable_merge: false,
            auto_update_interval_hours: 0,
            tun_enable: false,
            tun_stack: if cfg!(windows) { "gvisor".into() } else { "mixed".into() },
            tun_mtu: 1500,
            tun_strict_route: false,
            hotkeys: HotkeyConfig::default(),
            webdav: WebDavConfig {
                backup_name: "clash-verge-gp-backup.zip".into(),
                ..Default::default()
            },
            selected_proxies: HashMap::new(),
            dark_mode: false,
        }
    }
}

fn default_bypass() -> &'static str {
    if cfg!(windows) {
        "localhost;127.*;192.168.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;<local>"
    } else {
        "127.0.0.1,192.168.0.0/16,10.0.0.0/8,172.16.0.0/12,localhost,*.local,::1"
    }
}

fn random_secret() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for _ in 0..2 {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

impl Settings {
    pub fn load() -> Self {
        let path = paths::settings_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                log::warn!("invalid settings file, using defaults: {err}");
                Self::default()
            }),
            Err(_) => {
                let settings = Self::default();
                if let Err(err) = settings.save() {
                    log::warn!("failed to write default settings: {err:#}");
                }
                settings
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = paths::settings_file();
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(&path, text)
            .with_context(|| format!("failed to write {}", path.display()))
    }

    pub fn core_binary(&self) -> PathBuf {
        if let Some(custom) = self.core_path.clone().filter(|p| !p.as_os_str().is_empty()) {
            return custom;
        }
        let managed = paths::default_core_binary();
        if managed.is_file() {
            return managed;
        }
        if let Some(bundled) = paths::bundled_core_binary() {
            return bundled;
        }
        managed
    }

    pub fn controller_addr(&self) -> String {
        format!("127.0.0.1:{}", self.controller_port)
    }
}
