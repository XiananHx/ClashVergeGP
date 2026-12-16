//! Cross-platform system tray icon and context menu.

use std::sync::Arc;

use anyhow::{Result, anyhow};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::core::settings::ProxyMode;

const ID_SHOW: &str = "tray-show";
const ID_MODE_RULE: &str = "tray-mode-rule";
const ID_MODE_GLOBAL: &str = "tray-mode-global";
const ID_MODE_DIRECT: &str = "tray-mode-direct";
const ID_SYSPROXY: &str = "tray-sysproxy";
const ID_TUN: &str = "tray-tun";
const ID_QUIT: &str = "tray-quit";

#[derive(Debug, Clone, Copy)]
pub enum TrayAction {
    ShowWindow,
    SetMode(ProxyMode),
    ToggleSystemProxy,
    ToggleTun,
    Quit,
}

pub struct TrayHandle {
    _tray: TrayIcon,
    item_rule: CheckMenuItem,
    item_global: CheckMenuItem,
    item_direct: CheckMenuItem,
    item_sysproxy: CheckMenuItem,
    item_tun: CheckMenuItem,
}

impl TrayHandle {
    pub fn new(
        mode: ProxyMode,
        sysproxy: bool,
        tun: bool,
    ) -> Result<(Self, async_channel::Receiver<TrayAction>)> {
        let (tx, rx) = async_channel::unbounded::<TrayAction>();

        let item_show = MenuItem::with_id(ID_SHOW, "显示主窗口", true, None);
        let item_rule = CheckMenuItem::with_id(
            ID_MODE_RULE,
            "规则模式",
            true,
            mode == ProxyMode::Rule,
            None,
        );
        let item_global = CheckMenuItem::with_id(
            ID_MODE_GLOBAL,
            "全局模式",
            true,
            mode == ProxyMode::Global,
            None,
        );
        let item_direct = CheckMenuItem::with_id(
            ID_MODE_DIRECT,
            "直连模式",
            true,
            mode == ProxyMode::Direct,
            None,
        );
        let item_sysproxy =
            CheckMenuItem::with_id(ID_SYSPROXY, "系统代理", true, sysproxy, None);
        let item_tun = CheckMenuItem::with_id(ID_TUN, "TUN 模式", true, tun, None);
        let item_quit = MenuItem::with_id(ID_QUIT, "退出", true, None);

        let menu = Menu::new();
        menu.append(&item_show)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_rule)?;
        menu.append(&item_global)?;
        menu.append(&item_direct)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_sysproxy)?;
        menu.append(&item_tun)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_quit)?;

        let tx_menu = tx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = match event.id.0.as_str() {
                ID_SHOW => Some(TrayAction::ShowWindow),
                ID_MODE_RULE => Some(TrayAction::SetMode(ProxyMode::Rule)),
                ID_MODE_GLOBAL => Some(TrayAction::SetMode(ProxyMode::Global)),
                ID_MODE_DIRECT => Some(TrayAction::SetMode(ProxyMode::Direct)),
                ID_SYSPROXY => Some(TrayAction::ToggleSystemProxy),
                ID_TUN => Some(TrayAction::ToggleTun),
                ID_QUIT => Some(TrayAction::Quit),
                _ => None,
            };
            if let Some(action) = action {
                let _ = tx_menu.try_send(action);
            }
        })));

        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = tx.try_send(TrayAction::ShowWindow);
            }
        }));

        let icon = build_icon()?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("Clash Verge GP")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(icon)
            .build()
            .map_err(|e| anyhow!("创建系统托盘失败: {e}"))?;

        Ok((
            Self {
                _tray: tray,
                item_rule,
                item_global,
                item_direct,
                item_sysproxy,
                item_tun,
            },
            rx,
        ))
    }

    pub fn sync(&self, mode: ProxyMode, sysproxy: bool, tun: bool) {
        self.item_rule.set_checked(mode == ProxyMode::Rule);
        self.item_global.set_checked(mode == ProxyMode::Global);
        self.item_direct.set_checked(mode == ProxyMode::Direct);
        self.item_sysproxy.set_checked(sysproxy);
        self.item_tun.set_checked(tun);
    }
}

/// Generate a crisp 32x32 RGBA rounded badge icon with a stylized "V".
fn build_icon() -> Result<Icon> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let cx = SIZE as f32 * 0.5;
            let cy = SIZE as f32 * 0.5;

            // Rounded square background
            let dx = (fx - cx).abs() - 10.0;
            let dy = (fy - cy).abs() - 10.0;
            let dist = (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - 4.5;
            if dist > 0.5 {
                continue;
            }
            let alpha = ((0.5 - dist).clamp(0.0, 1.0) * 255.0) as u8;

            // Stylized white "V" inside the badge
            let nx = (fx - cx) / 10.0; // -1..1
            let ny = (fy - cy) / 10.0; // -1..1
            let on_v = ny > -0.55
                && ny < 0.62
                && ((nx.abs() - (0.62 - ny) * 0.58).abs() < 0.19);

            let (r, g, b) = if on_v {
                (255u8, 255u8, 255u8)
            } else {
                // Blue-indigo gradient
                let t = (fy / SIZE as f32).clamp(0.0, 1.0);
                (
                    (37.0 + t * 22.0) as u8,
                    (99.0 + t * 35.0) as u8,
                    (235.0 - t * 20.0) as u8,
                )
            };

            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = alpha;
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| anyhow!("生成托盘图标失败: {e}"))
}
