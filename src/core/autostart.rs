//! Cross-platform launch-at-login integration via `auto-launch`.

use anyhow::{Result, anyhow};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};

const APP_NAME: &str = "ClashVergeGP";

fn build() -> Result<AutoLaunch> {
    let exe = std::env::current_exe().map_err(|e| anyhow!("无法获取当前程序路径: {e}"))?;
    let exe_str = exe
        .to_str()
        .ok_or_else(|| anyhow!("程序路径包含非 UTF-8 字符"))?;
    let mut builder = AutoLaunchBuilder::new();
    builder.set_app_name(APP_NAME).set_app_path(exe_str);
    builder
        .build()
        .map_err(|e| anyhow!("初始化开机自启失败: {e}"))
}

pub fn is_enabled() -> bool {
    build()
        .and_then(|al| al.is_enabled().map_err(|e| anyhow!("{e}")))
        .unwrap_or(false)
}

pub fn set_enabled(enable: bool) -> Result<()> {
    let al = build()?;
    if enable {
        al.enable().map_err(|e| anyhow!("开启开机自启失败: {e}"))
    } else {
        al.disable().map_err(|e| anyhow!("关闭开机自启失败: {e}"))
    }
}
