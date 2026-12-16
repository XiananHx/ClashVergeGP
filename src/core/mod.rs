//! Platform independent logic. Nothing in here depends on GPUI, so it can be
//! unit tested and reused.

pub mod api;
pub mod autostart;
pub mod merge;
pub mod mihomo;
pub mod paths;
pub mod profiles;
pub mod settings;
pub mod sysproxy;
pub mod webdav;

/// Human readable byte size, e.g. `1.5 MB`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_speed(bytes: u64) -> String {
    format!("{}/s", format_bytes(bytes))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    PowerShell,
    Bash,
    Cmd,
}

impl ShellKind {
    pub fn default_for_os() -> Self {
        if cfg!(windows) {
            Self::PowerShell
        } else {
            Self::Bash
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::PowerShell => "PowerShell",
            Self::Bash => "Bash / Zsh",
            Self::Cmd => "CMD",
        }
    }
}

pub fn shell_proxy_command(port: u16, shell: ShellKind) -> String {
    match shell {
        ShellKind::PowerShell => format!(
            "$env:HTTP_PROXY=\"http://127.0.0.1:{port}\"; $env:HTTPS_PROXY=\"http://127.0.0.1:{port}\"; $env:ALL_PROXY=\"socks5://127.0.0.1:{port}\""
        ),
        ShellKind::Bash => format!(
            "export https_proxy=http://127.0.0.1:{port} http_proxy=http://127.0.0.1:{port} all_proxy=socks5://127.0.0.1:{port}"
        ),
        ShellKind::Cmd => format!(
            "set http_proxy=http://127.0.0.1:{port} & set https_proxy=http://127.0.0.1:{port}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024 * 3), "3.0 MB");
    }

    #[test]
    fn shell_cmds() {
        assert!(shell_proxy_command(7897, ShellKind::PowerShell).contains("$env:HTTP_PROXY"));
        assert!(shell_proxy_command(7897, ShellKind::Bash).contains("export https_proxy="));
        assert!(shell_proxy_command(7897, ShellKind::Cmd).contains("set http_proxy="));
    }
}
