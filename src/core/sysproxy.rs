//! System proxy integration (Windows registry / macOS networksetup /
//! GNOME & KDE settings), via the `sysproxy` crate.

use anyhow::{Result, anyhow};
use sysproxy::Sysproxy;

pub fn set_system_proxy(enable: bool, port: u16, bypass: &str) -> Result<()> {
    let proxy = Sysproxy {
        enable,
        host: "127.0.0.1".into(),
        port,
        bypass: bypass.to_string(),
    };
    proxy
        .set_system_proxy()
        .map_err(|e| anyhow!("设置系统代理失败: {e}"))
}

/// Whether the system proxy currently points to our port.
pub fn is_system_proxy_ours(port: u16) -> bool {
    Sysproxy::get_system_proxy()
        .map(|p| p.enable && p.port == port && (p.host == "127.0.0.1" || p.host == "localhost"))
        .unwrap_or(false)
}
